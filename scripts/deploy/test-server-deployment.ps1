#requires -Version 5.1
<#
.SYNOPSIS
    Verifies the KRIDA server deployment scripts end to end on Windows.

.DESCRIPTION
    Runs in an elevated PowerShell on a machine where the server is not yet
    installed. It runs install-server.ps1, checks the service account, failure
    actions, ACLs, TLS health endpoint, log, firewall rule and listening ports,
    re-runs install-server.ps1 to verify that an upgrade preserves the venue
    PKI and keeps serving, then runs uninstall-server.ps1 -RemoveData and
    checks that the service, listener, firewall rule and files are gone.

    The dev PostgreSQL container must be reachable at the DatabaseUrl. The
    database URL is passed through to install-server.ps1 and never printed.
#>
[CmdletBinding()]
param(
    [string]$PackageDir = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release'),
    [string]$WebDir = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'web\dist'),
    [string]$InstallDir = (Join-Path $env:ProgramFiles 'KRIDA Server'),
    [string]$DataDir = (Join-Path $env:ProgramData 'KRIDA-Server'),
    [string]$DatabaseUrl = $env:KRIDA_DATABASE_URL,
    [string]$Bind = '0.0.0.0:8443',
    [string]$TlsNames,
    [int]$ServerPort = 8443,
    [int]$DatabasePort = 5432,
    [string]$ReportPath = (Join-Path $env:TEMP 'krida-server-deployment-test.log')
)

$ErrorActionPreference = 'Stop'
$script:failures = New-Object System.Collections.Generic.List[string]
$serviceName = 'KRIDAServer'
$adminsSid = 'S-1-5-32-544'
$systemSid = 'S-1-5-18'
$localServiceSid = 'S-1-5-19'
$usersSid = 'S-1-5-32-545'
$everyoneSid = 'S-1-1-0'

function Write-Report {
    param([string]$Line)
    $stamp = (Get-Date).ToString('HH:mm:ss.fff')
    $text = "[$stamp] $Line"
    Write-Host $text
    Add-Content -LiteralPath $ReportPath -Value $text
}
function Step { param([string]$Name) Write-Report "--- $Name" }
function Pass { param([string]$Message) Write-Report "PASS $Message" }
function Fail {
    param([string]$Message)
    $script:failures.Add($Message) | Out-Null
    Write-Report "FAIL $Message"
}
function Test-True {
    param([bool]$Condition, [string]$Message, [string]$Detail)
    if ($Condition) { Pass $Message }
    elseif ($Detail) { Fail "$Message ($Detail)" }
    else { Fail $Message }
}
function Wait-Condition {
    param([scriptblock]$Test, [int]$TimeoutSeconds)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if (& $Test) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}
function Invoke-Native {
    param([string]$FilePath, [string[]]$Arguments)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $FilePath @Arguments 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}
function Invoke-ScriptFile {
    param([string]$Path, [hashtable]$Parameters)
    $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $Path)
    foreach ($key in $Parameters.Keys) {
        $value = $Parameters[$key]
        if ($value -is [switch]) {
            if ($value.IsPresent) { $arguments += "-$key" }
        } else {
            $arguments += "-$key"
            $arguments += [string]$value
        }
    }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell.exe @arguments 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    foreach ($line in (($output -replace "`r", '') -split "`n")) {
        if ($line.Trim().Length -gt 0) { Write-Report "  | $line" }
    }
    return $code
}
function Get-AclEntries {
    param([string]$Path)
    $acl = Get-Acl -LiteralPath $Path
    foreach ($entry in $acl.Access) {
        $sid = $null
        try {
            $sid = $entry.IdentityReference.Translate(
                [System.Security.Principal.SecurityIdentifier]).Value
        } catch {
            $sid = [string]$entry.IdentityReference
        }
        [pscustomobject]@{
            Sid = $sid
            Type = [string]$entry.AccessControlType
            Rights = $entry.FileSystemRights
            Inherited = $entry.IsInherited
        }
    }
}
function Test-PrincipalAce {
    param(
        [string]$Path,
        [string]$Sid,
        [System.Security.AccessControl.FileSystemRights]$Required
    )
    $entries = @(Get-AclEntries $Path)
    foreach ($entry in $entries) {
        if ($entry.Type -ne 'Allow' -or $entry.Sid -ne $Sid) { continue }
        if (($entry.Rights -band $Required) -eq $Required) { return $true }
    }
    return $false
}
function Test-AnyAllowAce {
    param([string]$Path, [string[]]$Sids)
    $entries = @(Get-AclEntries $Path)
    foreach ($entry in $entries) {
        if ($entry.Type -eq 'Allow' -and ($Sids -contains $entry.Sid)) { return $true }
    }
    return $false
}
function Show-Acl {
    param([string]$Label, [string]$Path)
    $entries = @(Get-AclEntries $Path)
    $summary = ($entries | ForEach-Object {
        "{0}:{1}:{2}:{3}" -f $_.Sid, $_.Type, $_.Rights, $(if ($_.Inherited) { 'inherited' } else { 'explicit' })
    }) -join '; '
    Write-Report "  acl[$Label] = $summary"
}
function Get-FileSha {
    param([string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}
function Test-TlsHealth {
    param([string]$Url, [string]$CaCert)
    # The venue CA has no CRL or OCSP responder on the LAN, so Schannel would
    # reject the chain with "revocation status is unknown". Chain and hostname
    # verification against the pinned venue CA still run.
    $result = Invoke-Native -FilePath 'curl.exe' -Arguments @(
        '--silent', '--show-error', '--fail', '--ssl-no-revoke', '--cacert', $CaCert, $Url)
    if ($result.ExitCode -ne 0) {
        return [pscustomobject]@{ Ok = $false; Detail = "curl exit $($result.ExitCode): $($result.Output.Trim())" }
    }
    try {
        $json = $result.Output | ConvertFrom-Json
    } catch {
        return [pscustomobject]@{ Ok = $false; Detail = "invalid JSON: $($result.Output.Trim())" }
    }
    $ok = ($json.status -eq 'ok')
    return [pscustomobject]@{ Ok = $ok; Detail = ($result.Output.Trim() -replace "`r?`n", ' ') }
}

Remove-Item -LiteralPath $ReportPath -ErrorAction SilentlyContinue
$principal = New-Object Security.Principal.WindowsPrincipal(
    [Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Report 'FAIL this script must run in an elevated PowerShell'
    exit 1
}

Write-Report 'KRIDA server deployment verification'
Write-Report ("date = {0}" -f (Get-Date).ToString('o'))

$serverExe = Join-Path $InstallDir 'krida-server.exe'
$reinstallSucceeded = $false
try {
    Step 'preconditions'
    if (-not $DatabaseUrl) { throw 'DatabaseUrl is not set' }
    if (Get-Service -Name $serviceName -ErrorAction SilentlyContinue) {
        throw "$serviceName is already installed; run on a clean machine"
    }
    if (Test-Path -LiteralPath $InstallDir) { throw "install directory exists: $InstallDir" }
    if (Test-Path -LiteralPath $DataDir) { throw "data directory exists: $DataDir" }
    if (-not (Test-Path -LiteralPath (Join-Path $PackageDir 'krida-server.exe'))) {
        throw "missing $(Join-Path $PackageDir 'krida-server.exe')"
    }
    if (-not (Test-Path -LiteralPath (Join-Path $PackageDir 'krida-bootstrap.exe'))) {
        throw "missing $(Join-Path $PackageDir 'krida-bootstrap.exe')"
    }
    if (-not (Test-Path -LiteralPath (Join-Path $WebDir 'index.html'))) {
        throw "missing built dashboard at $WebDir"
    }
    $busy = @(Get-NetTCPConnection -State Listen -LocalPort $ServerPort -ErrorAction SilentlyContinue)
    if ($busy.Count -gt 0) { throw "TCP $ServerPort is already in use" }
    if (-not $TlsNames) {
        $ips = @(Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
            Where-Object { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' } |
            ForEach-Object { $_.IPAddress } | Select-Object -Unique)
        $TlsNames = (@('localhost', '127.0.0.1', $env:COMPUTERNAME) + $ips | Select-Object -Unique) -join ','
    }
    Write-Report "  package = $PackageDir"
    Write-Report "  tlsNames = $TlsNames"
    Write-Report "  bind = $Bind"

    Step 'install-server.ps1'
    $installScript = Join-Path $PSScriptRoot 'install-server.ps1'
    $installCode = Invoke-ScriptFile -Path $installScript -Parameters @{
        PackageDir = $PackageDir
        WebDir = $WebDir
        InstallDir = $InstallDir
        DataDir = $DataDir
        Bind = $Bind
        DatabaseUrl = $DatabaseUrl
        TlsNames = $TlsNames
        ReportPath = (Join-Path $env:TEMP 'krida-server-install-test-step.log')
    }
    Test-True ($installCode -eq 0) 'install-server.ps1 exits 0' "exit=$installCode"
    Test-True (Test-Path -LiteralPath $serverExe) 'krida-server.exe is installed'

    Step 'service registration and startup'
    $service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
    Test-True ($null -ne $service) 'KRIDAServer service is registered'
    if ($service) {
        Test-True ($service.StartType -eq 'Automatic') 'KRIDAServer starts automatically'
    }
    $running = Wait-Condition {
        $svc = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
        $svc -and $svc.Status -eq 'Running'
    } 30
    Test-True $running 'KRIDAServer reaches Running'
    $wmi = Get-CimInstance Win32_Service -Filter "Name='$serviceName'" -ErrorAction SilentlyContinue
    if ($wmi) {
        Test-True ($wmi.StartName -eq 'NT AUTHORITY\LocalService') 'KRIDAServer runs as LocalService' "StartName=$($wmi.StartName)"
        Test-True ($wmi.PathName -like '*krida-server.exe*service run*') 'KRIDAServer launches service run' "PathName=$($wmi.PathName)"
    }
    $failure = (& sc.exe qfailure $serviceName 2>&1 | Out-String)
    foreach ($line in ($failure.Trim() -split "`r?`n")) { Write-Report "  | $line" }
    Test-True ($failure -match 'RESTART') 'KRIDAServer has restart failure actions'
    Test-True ($failure -match '5000' -and $failure -match '30000' -and $failure -match '60000') 'server failure delays are 5 s / 30 s / 60 s'

    Step 'data directory ACLs'
    $pkiDir = Join-Path $DataDir 'pki'
    $logsDir = Join-Path $DataDir 'logs'
    $envFile = Join-Path $DataDir 'server.env'
    $caKey = Join-Path $pkiDir 'venue-ca.key'
    $serverKey = Join-Path $pkiDir 'server.key'
    $caCert = Join-Path $pkiDir 'venue-ca.pem'
    foreach ($target in @(
        @('data', $DataDir), @('pki', $pkiDir), @('logs', $logsDir),
        @('server.env', $envFile), @('venue-ca.key', $caKey), @('server.key', $serverKey))) {
        Show-Acl $target[0] $target[1]
    }
    $full = [System.Security.AccessControl.FileSystemRights]::FullControl
    $modify = [System.Security.AccessControl.FileSystemRights]::Modify
    $readAndExecute = [System.Security.AccessControl.FileSystemRights]::ReadAndExecute
    $readData = [System.Security.AccessControl.FileSystemRights]::ReadData
    Test-True (Test-PrincipalAce $DataDir $adminsSid $full) 'Administrators have full control of the data directory'
    Test-True (Test-PrincipalAce $DataDir $systemSid $full) 'SYSTEM has full control of the data directory'
    Test-True (Test-PrincipalAce $DataDir $localServiceSid $readAndExecute) 'LocalService can traverse the data directory'
    Test-True (-not (Test-AnyAllowAce $DataDir @($usersSid, $everyoneSid))) 'the data directory has no Users or Everyone ACE'
    Test-True (Test-PrincipalAce $logsDir $localServiceSid $modify) 'LocalService can write the log directory'
    Test-True (-not (Test-AnyAllowAce $logsDir @($usersSid, $everyoneSid))) 'the log directory has no Users or Everyone ACE'
    Test-True (Test-PrincipalAce $envFile $localServiceSid $readData) 'LocalService can read server.env'
    Test-True (Test-PrincipalAce $envFile $adminsSid $full) 'Administrators have full control of server.env'
    Test-True (-not (Test-AnyAllowAce $envFile @($usersSid, $everyoneSid))) 'server.env has no Users or Everyone ACE'
    Test-True (Test-PrincipalAce $caKey $adminsSid $full) 'Administrators have full control of the CA key'
    Test-True (-not (Test-AnyAllowAce $caKey @($localServiceSid, $usersSid, $everyoneSid))) 'the CA key is not readable by LocalService or local users'
    Test-True (Test-PrincipalAce $serverKey $adminsSid $full) 'Administrators have full control of the server key'
    Test-True (Test-PrincipalAce $serverKey $localServiceSid $readData) 'LocalService can read the server key'
    Test-True (-not (Test-AnyAllowAce $serverKey @($usersSid, $everyoneSid))) 'the server key has no Users or Everyone ACE'

    Step 'TLS health and negative requests'
    $names = @($TlsNames -split ',' | ForEach-Object { $_.Trim() })
    $healthHosts = @('localhost', '127.0.0.1') | Where-Object { $names -contains $_ }
    Test-True ($healthHosts.Count -ge 1) 'TlsNames includes localhost or 127.0.0.1 for the HTTPS probe'
    foreach ($hostName in $healthHosts) {
        $url = "https://${hostName}:$ServerPort/healthz"
        $deadline = (Get-Date).AddSeconds(20)
        $health = $null
        while ((Get-Date) -lt $deadline) {
            $health = Test-TlsHealth -Url $url -CaCert $caCert
            if ($health.Ok) { break }
            Start-Sleep -Milliseconds 500
        }
        Test-True $health.Ok "HTTPS health succeeds for $hostName with the venue CA" $health.Detail
        if ($health.Ok) { Write-Report "  body = $($health.Detail)" }
    }
    $untrusted = Invoke-Native -FilePath 'curl.exe' -Arguments @(
        '--silent', '--show-error', "--max-time", '5', "https://localhost:$ServerPort/healthz")
    Test-True ($untrusted.ExitCode -ne 0) 'HTTPS without the venue CA is refused' "exit=$($untrusted.ExitCode)"
    $plain = Invoke-Native -FilePath 'curl.exe' -Arguments @(
        '--silent', '--show-error', "--max-time", '5', "http://127.0.0.1:$ServerPort/healthz")
    Test-True ($plain.ExitCode -ne 0) 'plaintext HTTP on the HTTPS port fails' "exit=$($plain.ExitCode)"

    Step 'log file'
    $logWritten = Wait-Condition {
        $files = @(Get-ChildItem -LiteralPath $logsDir -Filter 'krida-server.log*' -ErrorAction SilentlyContinue)
        foreach ($file in $files) {
            if (Select-String -LiteralPath $file.FullName -Pattern 'listening with TLS' -Quiet) { return $true }
        }
        return $false
    } 15
    Test-True $logWritten 'the service wrote its startup line to the daily log'
    $logFile = Get-ChildItem -LiteralPath $logsDir -Filter 'krida-server.log*' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime | Select-Object -Last 1
    if ($logFile) { Write-Report "  log = $($logFile.FullName) ($($logFile.Length) bytes)" }

    Step 'port and firewall enumeration'
    $verifyScript = Join-Path $PSScriptRoot 'verify-ports.ps1'
    $verifyCode = Invoke-ScriptFile -Path $verifyScript -Parameters @{
        ServerPort = $ServerPort
        DatabasePort = $DatabasePort
        ServerExe = $serverExe
        ReportPath = (Join-Path $env:TEMP 'krida-port-verification-test-step.log')
    }
    Test-True ($verifyCode -eq 0) 'verify-ports.ps1 exits 0' "exit=$verifyCode"

    Step 'reinstall / upgrade preserves PKI and data'
    $hashesBefore = [ordered]@{}
    foreach ($file in @('venue-ca.pem', 'venue-ca.key', 'server.pem', 'server.key')) {
        $hashesBefore[$file] = Get-FileSha (Join-Path $pkiDir $file)
    }
    $oldPid = if ($wmi) { $wmi.ProcessId } else { 0 }
    $reinstallCode = Invoke-ScriptFile -Path $installScript -Parameters @{
        PackageDir = $PackageDir
        WebDir = $WebDir
        InstallDir = $InstallDir
        DataDir = $DataDir
        Bind = $Bind
        DatabaseUrl = $DatabaseUrl
        TlsNames = $TlsNames
        ReportPath = (Join-Path $env:TEMP 'krida-server-reinstall-test-step.log')
    }
    Test-True ($reinstallCode -eq 0) 'install-server.ps1 re-run exits 0' "exit=$reinstallCode"
    $reinstallSucceeded = $true
    $restarted = Wait-Condition {
        $svc = Get-CimInstance Win32_Service -Filter "Name='$serviceName'" -ErrorAction SilentlyContinue
        $svc -and $svc.State -eq 'Running' -and $svc.ProcessId -ne $oldPid
    } 30
    Test-True $restarted 'the reinstalled service runs under a new process'
    foreach ($file in @('venue-ca.pem', 'venue-ca.key', 'server.pem', 'server.key')) {
        $after = Get-FileSha (Join-Path $pkiDir $file)
        Test-True ($after -eq $hashesBefore[$file]) "$file is unchanged by reinstall" "before=$($hashesBefore[$file]) after=$after"
    }
    $healthAfter = Test-TlsHealth -Url "https://localhost:$ServerPort/healthz" -CaCert $caCert
    Test-True $healthAfter.Ok 'HTTPS health still succeeds after reinstall' $healthAfter.Detail

    Step 'uninstall-server.ps1 -RemoveData'
    $uninstallScript = Join-Path $PSScriptRoot 'uninstall-server.ps1'
    $uninstallCode = Invoke-ScriptFile -Path $uninstallScript -Parameters @{
        InstallDir = $InstallDir
        DataDir = $DataDir
        Port = $ServerPort
        RemoveData = [switch]$true
        ReportPath = (Join-Path $env:TEMP 'krida-server-uninstall-test-step.log')
    }
    Test-True ($uninstallCode -eq 0) 'uninstall-server.ps1 exits 0' "exit=$uninstallCode"
    Test-True ($null -eq (Get-Service -Name $serviceName -ErrorAction SilentlyContinue)) 'KRIDAServer service is removed'
    Test-True (-not (Test-Path -LiteralPath $InstallDir)) 'the install directory is removed'
    Test-True (-not (Test-Path -LiteralPath $DataDir)) 'the data directory is removed with -RemoveData'
    $rule = @(Get-NetFirewallRule -DisplayName "KRIDA Server TCP $ServerPort" -ErrorAction SilentlyContinue)
    Test-True ($rule.Count -eq 0) 'the KRIDA firewall rule is removed'
    $listeners = @(Get-NetTCPConnection -State Listen -LocalPort $ServerPort -ErrorAction SilentlyContinue)
    Test-True ($listeners.Count -eq 0) "TCP $ServerPort is no longer listening"
} catch {
    Fail $_.Exception.Message
} finally {
    if ($script:failures.Count -gt 0) {
        $cleanup = Join-Path $PSScriptRoot 'uninstall-server.ps1'
        if (Test-Path -LiteralPath $cleanup) {
            try {
                & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $cleanup `
                    -InstallDir $InstallDir -DataDir $DataDir -Port $ServerPort -RemoveData `
                    -ReportPath (Join-Path $env:TEMP 'krida-server-cleanup.log') *> $null
            } catch { }
        }
        $ruleName = "KRIDA Server TCP $ServerPort"
        Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue |
            Remove-NetFirewallRule -ErrorAction SilentlyContinue
    }
}

Write-Report ''
if ($script:failures.Count -gt 0) {
    Write-Report ("RESULT FAILED ({0} failure(s))" -f $script:failures.Count)
    foreach ($failure in $script:failures) { Write-Report "  - $failure" }
    exit 1
}
Write-Report 'RESULT PASSED'
exit 0
