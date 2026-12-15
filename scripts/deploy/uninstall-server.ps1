#requires -Version 5.1
<#
.SYNOPSIS
    Removes the KRIDA server service, firewall rule and installed binaries.

.DESCRIPTION
    Must run in an elevated PowerShell. The data directory
    (%ProgramData%\KRIDA-Server: server.env, venue PKI, logs) is preserved by
    default because deleting the venue CA would prevent enrolled agents from
    connecting; pass -RemoveData only when the deployment is being retired or
    the CA is backed up elsewhere.

    This is the inverse of install-server.ps1 and is used by the deployment
    verification script so a test install does not leave services or firewall
    rules behind.

.EXAMPLE
    powershell -File scripts\deploy\uninstall-server.ps1
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:ProgramFiles 'KRIDA Server'),
    [string]$DataDir = (Join-Path $env:ProgramData 'KRIDA-Server'),
    [int]$Port = 8443,
    [switch]$RemoveData,
    [switch]$SkipFirewall,
    [string]$ReportPath = (Join-Path $env:TEMP 'krida-server-uninstall.log')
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
function Wait-ServiceAbsent {
    param([int]$TimeoutSeconds = 30)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if (-not (Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue)) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

Remove-Item -LiteralPath $ReportPath -ErrorAction SilentlyContinue
Write-Report 'KRIDA server removal'
$principal = New-Object Security.Principal.WindowsPrincipal(
    [Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Report 'FAIL this script must run in an elevated PowerShell'
    exit 1
}

try {
    $serverExe = Join-Path $InstallDir 'krida-server.exe'
    Step 'service removal'
    if (Get-Service -Name 'KRIDAServer' -ErrorAction SilentlyContinue) {
        if (Test-Path -LiteralPath $serverExe) {
            $stop = Invoke-Native -FilePath $serverExe -Arguments @('service', 'stop') -AllowFailure
            Write-Report ("  service stop -> exit {0}" -f $stop.ExitCode)
            $uninstall = Invoke-Native -FilePath $serverExe -Arguments @('service', 'uninstall') -AllowFailure
            Write-Report ("  service uninstall -> exit {0}" -f $uninstall.ExitCode)
        } else {
            & sc.exe stop KRIDAServer 2>&1 | Out-Null
            & sc.exe delete KRIDAServer 2>&1 | Out-Null
        }
        Assert-True (Wait-ServiceAbsent 30) 'KRIDAServer service is removed'
    } else {
        Write-Report '  no KRIDAServer service registered'
    }

    Step 'firewall rule removal'
    if (-not $SkipFirewall) {
        $existing = @(Get-NetFirewallRule -DisplayName 'KRIDA Server TCP *' -ErrorAction SilentlyContinue)
        if ($existing.Count -gt 0) {
            $existing | Remove-NetFirewallRule -ErrorAction Stop
        }
        $remaining = @(Get-NetFirewallRule -DisplayName 'KRIDA Server TCP *' -ErrorAction SilentlyContinue)
        Assert-True ($remaining.Count -eq 0) 'KRIDA Server firewall rules are removed'
    }

    Step 'installed binaries'
    if (Test-Path -LiteralPath $InstallDir) {
        Remove-Item -LiteralPath $InstallDir -Recurse -Force
    }
    Assert-True (-not (Test-Path -LiteralPath $InstallDir)) 'install directory is removed'

    Step 'data directory'
    if ($RemoveData) {
        if (Test-Path -LiteralPath $DataDir) {
            Remove-Item -LiteralPath $DataDir -Recurse -Force
        }
        Assert-True (-not (Test-Path -LiteralPath $DataDir)) 'data directory is removed (-RemoveData)'
    } elseif (Test-Path -LiteralPath $DataDir) {
        Write-Report "  data directory preserved at $DataDir"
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
