#requires -Version 5.1
<#
.SYNOPSIS
    Verifies clean install, service start, upgrade and clean uninstall of the
    KRIDA agent MSI.

.DESCRIPTION
    Runs in an elevated PowerShell. Installs the MSI silently, checks the
    installed binary, service registration and account, failure actions, data
    directory ACL, seeded configuration, service health sample and log. When
    -UpgradeMsiPath is supplied, the product is upgraded to that package with
    an edited agent.toml and the configuration is asserted preserved. Finally
    the active package is uninstalled and the script checks that the service
    and installed binary are gone while the configuration is preserved.

    The script requires a clean machine state (no KRIDAAgent service and no
    existing %ProgramData%\KRIDA) unless -ForceClean is passed. It writes a
    timestamped transcript to -ReportPath and exits 1 on any failed assertion.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$MsiPath,
    [string]$UpgradeMsiPath,
    [string]$DataDir = (Join-Path $env:ProgramData 'KRIDA'),
    [string]$InstallDir = (Join-Path $env:ProgramFiles 'KRIDA Agent'),
    [string]$ReportPath = (Join-Path $env:TEMP 'krida-agent-msi-test.log'),
    [switch]$ForceClean,
    [int]$StartTimeoutSeconds = 60
)

$ErrorActionPreference = 'Stop'
$script:failures = New-Object System.Collections.Generic.List[string]
$serviceName = 'KRIDAAgent'
$localServiceSid = 'S-1-5-19'
$administratorsSid = 'S-1-5-32-544'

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
function Invoke-Msi {
    param([string]$Arguments, [string]$LogPath)
    $p = Start-Process -FilePath 'msiexec.exe' -ArgumentList $Arguments -Wait -PassThru -NoNewWindow
    Write-Report "  msiexec $Arguments -> exit $($p.ExitCode)"
    if (Test-Path -LiteralPath $LogPath) {
        $lines = Get-Content -LiteralPath $LogPath -Tail 12 -ErrorAction SilentlyContinue
        foreach ($line in $lines) { Write-Report "  | $line" }
    }
    return $p.ExitCode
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
function Invoke-Agent {
    param([string[]]$Arguments)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $Executable @Arguments 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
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
function Get-InstalledProductVersion {
    $products = @(Get-ChildItem 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall' -ErrorAction SilentlyContinue |
        ForEach-Object { Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue } |
        Where-Object { $_.DisplayName -eq 'KRIDA Agent' })
    if ($products.Count -eq 1) { return [string]$products[0].DisplayVersion }
    return $null
}
function Wait-ProductAbsent {
    param([int]$TimeoutSeconds = 20)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if ($null -eq (Get-InstalledProductVersion)) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

Remove-Item -LiteralPath $ReportPath -ErrorAction SilentlyContinue
$principal = New-Object Security.Principal.WindowsPrincipal(
    [Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Report 'FAIL this script must run in an elevated PowerShell'
    exit 1
}
if (-not (Test-Path -LiteralPath $MsiPath)) {
    Write-Report "FAIL MSI not found: $MsiPath"
    exit 1
}
if ($UpgradeMsiPath -and -not (Test-Path -LiteralPath $UpgradeMsiPath)) {
    Write-Report "FAIL upgrade MSI not found: $UpgradeMsiPath"
    exit 1
}
if (-not $ForceClean) {
    if (Get-Service -Name $serviceName -ErrorAction SilentlyContinue) {
        Write-Report 'FAIL KRIDAAgent is already installed; run on a clean machine or pass -ForceClean'
        exit 1
    }
    if (Test-Path -LiteralPath $DataDir) {
        Write-Report "FAIL $DataDir already exists; run on a clean machine or pass -ForceClean"
        exit 1
    }
}

Write-Report 'krida-agent MSI verification'
Write-Report ("date      = {0}" -f (Get-Date).ToString('o'))
Write-Report "msi       = $MsiPath"
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $MsiPath).Hash.ToLowerInvariant()
Write-Report "sha256    = $sha"
$sidecar = "$MsiPath.sha256"
if (Test-Path -LiteralPath $sidecar) {
    $expected = ((Get-Content -LiteralPath $sidecar -TotalCount 1) -split '\s+')[0].ToLowerInvariant()
    Test-True ($sha -eq $expected) 'the MSI matches its SHA-256 sidecar' "sidecar=$expected"
} else {
    Write-Report 'INFO no SHA-256 sidecar beside the MSI'
}

if ($ForceClean) {
    Step 'force clean'
    if (Get-Service -Name $serviceName -ErrorAction SilentlyContinue) {
        & sc.exe stop $serviceName | Out-Null
        Start-Sleep -Seconds 2
        & sc.exe delete $serviceName | Out-Null
    }
    if (Test-Path -LiteralPath $DataDir) {
        Remove-Item -LiteralPath $DataDir -Recurse -Force
    }
}

$Executable = Join-Path $InstallDir 'krida-agent.exe'
$config = Join-Path $DataDir 'agent.toml'
$installLog = Join-Path $env:TEMP "krida-agent-msi-install-$([guid]::NewGuid().ToString('N')).log"
$upgradeLog = Join-Path $env:TEMP "krida-agent-msi-upgrade-$([guid]::NewGuid().ToString('N')).log"
$uninstallLog = Join-Path $env:TEMP "krida-agent-msi-uninstall-$([guid]::NewGuid().ToString('N')).log"
$activeMsi = $MsiPath

try {
    Step 'clean install'
    $code = Invoke-Msi "/i `"$MsiPath`" /qn /norestart /l*v `"$installLog`"" $installLog
    Test-True ($code -eq 0) 'msiexec install exits 0' "exit=$code"
    Test-True (Test-Path -LiteralPath $Executable) 'krida-agent.exe is installed under Program Files'
    $service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
    Test-True ($null -ne $service) 'the KRIDAAgent service is registered'
    if ($service) {
        Test-True ($service.StartType -eq 'Automatic') 'the service starts automatically'
        Test-True ($service.Status -ne 'Disabled') 'the service is not disabled'
    }
    $wmi = Get-CimInstance Win32_Service -Filter "Name='$serviceName'"
    Test-True ($null -ne $wmi) 'the service is visible through WMI'
    if ($wmi) {
        Test-True ($wmi.StartName -eq 'NT AUTHORITY\LocalService') 'the service runs as LocalService' "StartName=$($wmi.StartName)"
        Test-True ($wmi.PathName -like '*KRIDA Agent\krida-agent.exe*') 'the service points at the installed binary' "PathName=$($wmi.PathName)"
        Write-Report "  description = $($wmi.Description)"
    }
    $failure = (& sc.exe qfailure $serviceName 2>&1 | Out-String)
    foreach ($line in ($failure.Trim() -split "`r?`n")) { Write-Report "  | $line" }
    Test-True ($failure -match 'RESTART') 'the service has restart failure actions'
    Test-True ($failure -match 'RESTART -- Delay = 5000 milliseconds') 'failure action delay is 5 s'
    Test-True ($failure -match 'RESET_PERIOD \(in seconds\)\s*:\s*86400') 'failure action reset period is 24 h'
    Write-Report ("  product version = {0}" -f (Get-InstalledProductVersion))

    Step 'seeded configuration and ACL'
    Test-True (Test-Path -LiteralPath $config) 'agent.toml was written to ProgramData\KRIDA'
    if (Test-Path -LiteralPath $config) {
        $text = Get-Content -LiteralPath $config -Raw
        Test-True ($text -match "data_dir\s*=\s*'C:/ProgramData/KRIDA'") 'agent.toml has the venue data directory'
    }
    $acl = (& icacls $DataDir 2>&1 | Out-String)
    foreach ($line in ($acl.Trim() -split "`r?`n")) { Write-Report "  | $line" }
    $modify = [System.Security.AccessControl.FileSystemRights]::Modify
    $full = [System.Security.AccessControl.FileSystemRights]::FullControl
    Test-True (Test-PrincipalAce $DataDir $localServiceSid $modify) 'LocalService has modify access to the data directory'
    Test-True (Test-PrincipalAce $DataDir $administratorsSid $full) 'Administrators have full control of the data directory'

    Step 'service running and sampling'
    $running = Wait-Condition { (Get-Service -Name $serviceName).Status -eq 'Running' } $StartTimeoutSeconds
    Test-True $running 'the service reaches Running after install'
    $health = Join-Path $DataDir 'health.json'
    $sampled = Wait-Condition { Test-Path -LiteralPath $health } 30
    Test-True $sampled 'the agent wrote health.json'
    $outbox = Join-Path $DataDir 'outbox.redb'
    Test-True (Test-Path -LiteralPath $outbox) 'the agent opened its outbox'
    $logFile = Get-ChildItem -LiteralPath (Join-Path $DataDir 'logs') -Filter '*.log' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime | Select-Object -Last 1
    Test-True ($null -ne $logFile) 'the agent wrote a log file'
    $probe = Invoke-Agent @('probe')
    foreach ($line in ($probe.Output.Trim() -split "`r?`n")) { Write-Report "  | $line" }
    Test-True ($probe.ExitCode -eq 0) 'probe exits 0 while the service is running' "exit=$($probe.ExitCode)"
    Test-True ($probe.Output -match 'health: sampled_at=') 'probe reports the health sample written by the installed service'

    if ($UpgradeMsiPath) {
        Step 'upgrade to the next package'
        $marker = '# stage13-upgrade-preserved'
        Add-Content -LiteralPath $config -Value $marker -Encoding Ascii
        $oldPid = (Get-CimInstance Win32_Service -Filter "Name='$serviceName'").ProcessId
        $upgradeCode = Invoke-Msi "/i `"$UpgradeMsiPath`" /qn /norestart /l*v `"$upgradeLog`"" $upgradeLog
        Test-True ($upgradeCode -eq 0) 'msiexec upgrade exits 0' "exit=$upgradeCode"
        $activeMsi = $UpgradeMsiPath
        $upgraded = Wait-Condition {
            $svc = Get-CimInstance Win32_Service -Filter "Name='$serviceName'" -ErrorAction SilentlyContinue
            $svc -and $svc.State -eq 'Running' -and $svc.ProcessId -ne $oldPid
        } $StartTimeoutSeconds
        Test-True $upgraded 'the upgraded service is running under a new process'
        $upgradedText = Get-Content -LiteralPath $config -Raw
        Test-True ($upgradedText -match [regex]::Escape($marker)) 'agent.toml edits survive the upgrade'
        $upgradeSidecar = "$UpgradeMsiPath.sha256"
        if (Test-Path -LiteralPath $upgradeSidecar) {
            $expectedUpgrade = ((Get-Content -LiteralPath $upgradeSidecar -TotalCount 1) -split '\s+')[0].ToLowerInvariant()
            $actualUpgrade = (Get-FileHash -Algorithm SHA256 -LiteralPath $UpgradeMsiPath).Hash.ToLowerInvariant()
            Test-True ($actualUpgrade -eq $expectedUpgrade) 'the upgrade MSI matches its SHA-256 sidecar'
        }
        $version = Get-InstalledProductVersion
        $versionMatch = [regex]::Match([System.IO.Path]::GetFileName($UpgradeMsiPath), 'KridaAgent-([0-9.]+)-x64\.msi$')
        if ($versionMatch.Success) {
            Test-True ($version -eq $versionMatch.Groups[1].Value) 'Add/Remove Programs reports the upgraded version' "version=$version"
        }
        Write-Report ("  product version = {0}" -f $version)
    }

    Step 'stop and clean uninstall'
    $stopCode = Invoke-Msi "/x `"$activeMsi`" /qn /norestart /l*v `"$uninstallLog`"" $uninstallLog
    Test-True ($stopCode -eq 0) 'msiexec uninstall exits 0' "exit=$stopCode"
    $gone = Wait-Condition { $null -eq (Get-Service -Name $serviceName -ErrorAction SilentlyContinue) } 30
    Test-True $gone 'the KRIDAAgent service is removed'
    Test-True (-not (Test-Path -LiteralPath $Executable)) 'krida-agent.exe is removed'
    Test-True (-not (Test-Path -LiteralPath $InstallDir)) 'the install directory is removed'
    Test-True (Test-Path -LiteralPath $config) 'agent.toml is preserved across uninstall'
    Test-True (Wait-ProductAbsent 20) 'the product is no longer listed in Add/Remove Programs'
} finally {
    Remove-Item -LiteralPath $installLog, $upgradeLog, $uninstallLog -ErrorAction SilentlyContinue
}

Write-Report ''
if ($script:failures.Count -gt 0) {
    Write-Report ("RESULT FAILED ({0} failure(s))" -f $script:failures.Count)
    foreach ($failure in $script:failures) { Write-Report "  - $failure" }
    exit 1
}
Write-Report 'RESULT PASSED'
exit 0
