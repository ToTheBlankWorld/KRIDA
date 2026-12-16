#requires -Version 5.1
<#
.SYNOPSIS
    Installs the KRIDA server as a Windows service on a venue server.

.DESCRIPTION
    Must run in an elevated PowerShell. Performs the deployment steps that the
    installer packages do not cover for the server:

    - copies krida-server.exe, krida-bootstrap.exe and the built dashboard from
      -PackageDir to -InstallDir;
    - creates the data directory (%ProgramData%\KRIDA-Server), log directory
      and venue PKI (via `krida-server init` when the PKI does not exist yet);
    - writes server.env with the runtime configuration and a restrictive ACL
      (Administrators/SYSTEM full, LocalService read) so the database password
      is not stored in machine-wide environment variables;
    - grants LocalService the minimum access it needs (read the server key,
      write the log directory);
    - registers and starts the KRIDAServer service (NT AUTHORITY\LocalService)
      and adds an inbound firewall rule for the HTTPS port limited to
      LocalSubnet.

    The script never writes a password to the transcript. Pass the database
    URL through $env:KRIDA_DATABASE_URL or -DatabaseUrl. Re-running the script
    upgrades the binaries and registration while keeping an existing PKI, so
    enrolled agents keep trusting the venue CA.

.PARAMETER PackageDir
    Directory containing krida-server.exe, krida-bootstrap.exe and a web\
    directory with the built dashboard (target\release and web\dist are laid
    out by -WebDir instead).

.PARAMETER WebDir
    Directory containing the built dashboard (index.html and assets). Defaults
    to web\dist under the repository when -PackageDir is target\release.

.PARAMETER TlsNames
    Comma-separated DNS names and IP addresses for a newly generated server
    certificate, for example 'krida.lan,krida-server.local,192.168.1.10'.
    Required when the PKI directory does not exist yet.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$PackageDir,
    [string]$WebDir,
    [string]$InstallDir = (Join-Path $env:ProgramFiles 'KRIDA Server'),
    [string]$DataDir = (Join-Path $env:ProgramData 'KRIDA-Server'),
    [string]$PkiDir,
    [string]$Bind = '0.0.0.0:8443',
    [string]$DatabaseUrl = $env:KRIDA_DATABASE_URL,
    [string]$TlsNames = $env:KRIDA_TLS_NAMES,
    [int]$HealthRetentionDays = 90,
    [int]$EventRetentionDays = 365,
    [int]$CredentialMaxAgeHours = 1440,
    [switch]$SkipFirewall,
    [switch]$SkipStart,
    [string]$ReportPath = (Join-Path $env:TEMP 'krida-server-install.log')
)

$ErrorActionPreference = 'Stop'
$script:failures = New-Object System.Collections.Generic.List[string]

function Write-Report {
    param([string]$Line)
    $stamp = (Get-Date).ToString('HH:mm:ss.fff')
    $text = "[$stamp] $Line"
    Write-Host $text
    Add-Content -LiteralPath $ReportPath -Value $text
}
function Step { param([string]$Name) Write-Report "--- $Name" }
function Fail {
    param([string]$Message)
    $script:failures.Add($Message) | Out-Null
    Write-Report "FAIL $Message"
}
function Assert-True {
    param([bool]$Condition, [string]$Message)
    if ($Condition) { Write-Report "PASS $Message" }
    else { Fail $Message }
}
function Invoke-Native {
    param([string]$FilePath, [string[]]$Arguments, [switch]$AllowFailure)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $FilePath @Arguments 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    if ($code -ne 0 -and -not $AllowFailure) {
        throw ("{0} failed (exit {1}): {2}" -f $FilePath, $code, $output.Trim())
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}

Remove-Item -LiteralPath $ReportPath -ErrorAction SilentlyContinue
Write-Report 'KRIDA server installation'
$principal = New-Object Security.Principal.WindowsPrincipal(
    [Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Report 'FAIL this script must run in an elevated PowerShell'
    exit 1
}

try {
    if (-not $DatabaseUrl) {
        throw 'KRIDA_DATABASE_URL is not set; pass -DatabaseUrl or set the environment variable'
    }
    if (-not (Test-Path -LiteralPath $PackageDir)) {
        throw "package directory not found: $PackageDir"
    }
    $serverSource = Join-Path $PackageDir 'krida-server.exe'
    $bootstrapSource = Join-Path $PackageDir 'krida-bootstrap.exe'
    if (-not (Test-Path -LiteralPath $serverSource)) { throw "missing $serverSource" }
    if (-not (Test-Path -LiteralPath $bootstrapSource)) { throw "missing $bootstrapSource" }
    if (-not $WebDir) {
        $repoGuess = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'web\dist'
        $WebDir = $repoGuess
    }
    if (-not (Test-Path -LiteralPath (Join-Path $WebDir 'index.html'))) {
        throw "built dashboard not found at $WebDir (index.html missing); run pnpm build in web/"
    }
    if (-not $PkiDir) { $PkiDir = Join-Path $DataDir 'pki' }
    if ($CredentialMaxAgeHours -lt 1 -or $CredentialMaxAgeHours -gt 8760) {
        throw "CredentialMaxAgeHours must be between 1 and 8760, got '$CredentialMaxAgeHours'"
    }
    $bindParts = $Bind -split ':'
    if ($bindParts.Count -lt 2) { throw "Bind must be address:port, got '$Bind'" }
    $bindAddress = $bindParts[0]
    $bindPort = $bindParts[-1]
    $bindPortNumber = 0
    if (-not [int]::TryParse($bindPort, [ref]$bindPortNumber) -or
        $bindPortNumber -lt 1 -or $bindPortNumber -gt 65535) {
        throw "Bind port must be between 1 and 65535, got '$bindPort'"
    }
    if ($bindAddress -in @('127.0.0.1', 'localhost', '::1')) {
        Write-Report '  loopback bind: no inbound firewall rule will be added'
    } elseif (-not $SkipFirewall) {
        if (-not (Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue)) {
            $busy = @(Get-NetTCPConnection -State Listen -LocalPort $bindPortNumber -ErrorAction SilentlyContinue)
            if ($busy.Count -gt 0) {
                throw "TCP $bindPortNumber is already in use by another process"
            }
        }
    }

    Step 'service stop (reinstall)'
    $serverExe = Join-Path $InstallDir 'krida-server.exe'
    if (Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue) {
        # Stop and deregister before overwriting the executable: Windows
        # refuses to replace a running binary.
        if (Test-Path -LiteralPath $serverExe) {
            $stop = Invoke-Native -FilePath $serverExe -Arguments @('service', 'stop') -AllowFailure
            Write-Report ("  service stop -> exit {0}" -f $stop.ExitCode)
            $uninstall = Invoke-Native -FilePath $serverExe -Arguments @('service', 'uninstall') -AllowFailure
            Write-Report ("  service uninstall -> exit {0}" -f $uninstall.ExitCode)
        }
        # Fallback for a broken or half-removed previous installation.
        if (Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue) {
            & sc.exe stop KRIDAServer 2>&1 | Out-Null
            & sc.exe delete KRIDAServer 2>&1 | Out-Null
        }
        $deadline = (Get-Date).AddSeconds(30)
        while ((Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $deadline)) {
            Start-Sleep -Milliseconds 500
        }
        if (Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue) {
            throw 'existing KRIDAServer service could not be removed before reinstall'
        }
    } else {
        Write-Report '  no existing service to stop'
    }

    Step 'directories and binaries'
    foreach ($dir in @($InstallDir, $DataDir, $PkiDir, (Join-Path $DataDir 'logs'))) {
        if (-not (Test-Path -LiteralPath $dir)) {
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
        }
    }
    Copy-Item -LiteralPath $serverSource -Destination (Join-Path $InstallDir 'krida-server.exe') -Force
    Copy-Item -LiteralPath $bootstrapSource -Destination (Join-Path $InstallDir 'krida-bootstrap.exe') -Force
    $webTarget = Join-Path $InstallDir 'web'
    if (Test-Path -LiteralPath $webTarget) { Remove-Item -LiteralPath $webTarget -Recurse -Force }
    Copy-Item -LiteralPath $WebDir -Destination $webTarget -Recurse -Force
    Assert-True (Test-Path -LiteralPath $serverExe) 'server binary installed'
    Assert-True (Test-Path -LiteralPath (Join-Path $webTarget 'index.html')) 'dashboard installed'

    Step 'venue PKI'
    $caPath = Join-Path $PkiDir 'venue-ca.pem'
    $serverCertPath = Join-Path $PkiDir 'server.pem'
    $serverKeyPath = Join-Path $PkiDir 'server.key'
    if (-not (Test-Path -LiteralPath $serverCertPath)) {
        if (-not $TlsNames) {
            throw 'TlsNames is required to generate the venue PKI (DNS names and IP addresses of this server)'
        }
        $previousTlsNames = $env:KRIDA_TLS_NAMES
        try {
            $env:KRIDA_TLS_NAMES = $TlsNames
            $initResult = Invoke-Native -FilePath $serverExe -Arguments @('init', $PkiDir)
        } finally {
            if ($null -eq $previousTlsNames) {
                Remove-Item Env:\KRIDA_TLS_NAMES -ErrorAction SilentlyContinue
            } else {
                $env:KRIDA_TLS_NAMES = $previousTlsNames
            }
        }
        $sanitized = $initResult.Output -replace '(?m)^.*key.*:.*$', '  (key path omitted)'
        foreach ($line in ($sanitized.Trim() -split "`r?`n")) { Write-Report "  | $line" }
        Assert-True (Test-Path -LiteralPath $caPath) 'venue CA certificate generated'
        Assert-True (Test-Path -LiteralPath $serverCertPath) 'server certificate generated'
        Assert-True (Test-Path -LiteralPath $serverKeyPath) 'server private key generated'
    } else {
        Write-Report "  reusing existing PKI in $PkiDir (CA not regenerated)"
    }

    Step 'directory ACLs'
    $icacls = Join-Path $env:SystemRoot 'System32\icacls.exe'
    # Data directory: administrators and SYSTEM full, LocalService read/execute.
    & $icacls $DataDir /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-19:(OI)(CI)RX' /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$icacls failed on $DataDir" }
    # PKI directory: same set; the private keys keep their own restricted ACLs.
    & $icacls $PkiDir /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-19:(OI)(CI)RX' /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$icacls failed on $PkiDir" }
    # Log directory: only administrators, SYSTEM and LocalService (modify).
    $logDir = Join-Path $DataDir 'logs'
    & $icacls $logDir /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-19:(OI)(CI)M' /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$icacls failed on $logDir" }
    # The service reads only the public server certificate and the server leaf
    # key; the CA key stays restricted to administrators and SYSTEM (the file
    # itself has inheritance disabled).
    & $icacls $serverCertPath /grant '*S-1-5-19:(R)' /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$icacls failed on $serverCertPath" }
    & $icacls $serverKeyPath /grant '*S-1-5-19:(R)' /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$icacls failed on $serverKeyPath" }
    Assert-True ($LASTEXITCODE -eq 0) 'LocalService granted read on the server key and write on logs'

    Step 'server.env'
    $envPath = Join-Path $DataDir 'server.env'
    $envLines = @(
        '# KRIDA server service configuration. ACL: Administrators/SYSTEM full, LocalService read.',
        "KRIDA_DATABASE_URL=$DatabaseUrl",
        "KRIDA_BIND=$Bind",
        "KRIDA_TLS_CERT=$serverCertPath",
        "KRIDA_TLS_KEY=$serverKeyPath",
        "KRIDA_WEB_DIR=$webTarget",
        "KRIDA_LOG_DIR=$logDir",
        'KRIDA_COOKIE_SECURE=true',
        "KRIDA_HEALTH_RETENTION_DAYS=$HealthRetentionDays",
        "KRIDA_EVENT_RETENTION_DAYS=$EventRetentionDays",
        "KRIDA_CREDENTIAL_MAX_AGE_HOURS=$CredentialMaxAgeHours"
    )
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($envPath, ($envLines -join "`r`n") + "`r`n", $utf8)
    & $icacls $envPath /inheritance:r /grant:r '*S-1-5-32-544:F' '*S-1-5-18:F' '*S-1-5-19:R' /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$icacls failed on $envPath" }
    Assert-True (Test-Path -LiteralPath $envPath) 'server.env written with a restricted ACL'

    Step 'firewall'
    if (-not $SkipFirewall -and $bindAddress -notin @('127.0.0.1', 'localhost', '::1')) {
        $ruleName = "KRIDA Server TCP $bindPort"
        # Remove rules from earlier installs even if the port changed.
        Get-NetFirewallRule -DisplayName 'KRIDA Server TCP *' -ErrorAction SilentlyContinue |
            Remove-NetFirewallRule -ErrorAction SilentlyContinue
        New-NetFirewallRule -DisplayName $ruleName `
            -Direction Inbound -Action Allow -Protocol TCP -LocalPort $bindPortNumber `
            -Program $serverExe -RemoteAddress LocalSubnet -Profile Any `
            -Description 'KRIDA dashboard and agent API; venue LAN only' | Out-Null
        Write-Report "  inbound TCP $bindPort allowed from LocalSubnet to $serverExe only"
    } else {
        Write-Report '  no inbound firewall rule added (loopback bind or -SkipFirewall)'
    }

    Step 'service registration'
    $install = Invoke-Native -FilePath $serverExe -Arguments @('service', 'install')
    Write-Report ("  service install -> exit {0}" -f $install.ExitCode)
    $service = Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue
    Assert-True ($null -ne $service) 'KRIDAServer service registered'
    if ($service) {
        Assert-True ($service.StartType -eq 'Automatic') 'KRIDAServer starts automatically'
    }
    $wmi = Get-CimInstance Win32_Service -Filter "Name='KRIDAServer'"
    if ($wmi) {
        Assert-True ($wmi.StartName -eq 'NT AUTHORITY\LocalService') 'KRIDAServer runs as LocalService'
        Assert-True ($wmi.PathName -like '*krida-server.exe*service run*') 'KRIDAServer launches service run'
    }

    Step 'service start'
    if (-not $SkipStart) {
        & $serverExe service start | Out-Null
        $deadline = (Get-Date).AddSeconds(45)
        $running = $false
        while ((Get-Date) -lt $deadline) {
            $svc = Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue
            if ($svc -and $svc.Status -eq 'Running') { $running = $true; break }
            Start-Sleep -Milliseconds 500
        }
        Assert-True $running 'KRIDAServer reaches Running'
        if (-not $running) {
            $startupLog = Join-Path $DataDir 'logs\startup-error.log'
            if (Test-Path -LiteralPath $startupLog) {
                foreach ($line in (Get-Content -LiteralPath $startupLog -Tail 10)) { Write-Report "  startup-error: $line" }
            }
            $serviceLogDir = Join-Path $DataDir 'logs'
            Get-ChildItem -LiteralPath $serviceLogDir -Filter 'krida-server.log*' -ErrorAction SilentlyContinue |
                Sort-Object LastWriteTime | Select-Object -Last 1 |
                ForEach-Object { Get-Content -LiteralPath $_.FullName -Tail 15 | ForEach-Object { Write-Report "  log: $_" } }
        }
    } else {
        Write-Report '  start skipped (-SkipStart)'
    }
} catch {
    Fail $_.Exception.Message
}

Write-Report ''
if ($script:failures.Count -gt 0) {
    Write-Report ("RESULT FAILED ({0} failure(s))" -f $script:failures.Count)
    foreach ($failure in $script:failures) { Write-Report "  - $failure" }
    exit 1
}
Write-Report 'RESULT PASSED'
exit 0
