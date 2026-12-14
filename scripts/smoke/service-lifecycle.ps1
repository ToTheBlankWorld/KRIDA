#requires -Version 5.1
<#
.SYNOPSIS
    Verifies the krida-agent Windows service lifecycle end to end.

.DESCRIPTION
    Installs the service, starts it, proves it is running and writing state,
    pauses and continues it, stops it cleanly, restarts it to prove the outbox
    survived, and uninstalls it. Every transition is polled rather than assumed,
    and the script fails loudly if any of them does not happen.

    This is the evidence for the Stage 03 claim "the agent runs as a Windows
    service". It must run in an elevated PowerShell: creating a service and
    granting an account access to ProgramData both require administrator rights.

.PARAMETER Executable
    Path to krida-agent.exe. Defaults to the release build in this repository.

.PARAMETER DataDir
    Data directory handed to the installer. Defaults to %ProgramData%\KRIDA,
    which is also what the service reads its configuration from.

.PARAMETER ReportPath
    Where to write the transcript. Defaults to %TEMP%\krida-service-lifecycle.log.

.EXAMPLE
    Start-Process powershell -Verb RunAs -Wait -ArgumentList '-ExecutionPolicy','Bypass','-File',"$PWD\scripts\smoke\service-lifecycle.ps1"
#>
[CmdletBinding()]
param(
    [string]$Executable,
    [string]$DataDir = (Join-Path $env:ProgramData 'KRIDA'),
    [string]$ReportPath = (Join-Path $env:TEMP 'krida-service-lifecycle.log'),
    [string]$ServiceName = 'KRIDAAgent',
    [switch]$KeepData
)

# $PSScriptRoot is not populated while parameter defaults are evaluated, so the
# repository-relative default is resolved after the script scope exists.
if (-not $Executable) {
    $Executable = Join-Path $PSScriptRoot '..\..\target\release\krida-agent.exe'
}

$ErrorActionPreference = 'Stop'
$script:failures = New-Object System.Collections.Generic.List[string]

function Write-Report {
    param([string]$Line)
    $stamp = (Get-Date).ToString('HH:mm:ss.fff')
    $text = "[$stamp] $Line"
    Write-Host $text
    Add-Content -Path $ReportPath -Value $text
}

function Step {
    param([string]$Name)
    Write-Report "--- $Name"
}

function Pass {
    param([string]$Message)
    Write-Report "PASS $Message"
}

function Fail {
    param([string]$Message)
    $script:failures.Add($Message) | Out-Null
    Write-Report "FAIL $Message"
}

function Test-True {
    param([bool]$Condition, [string]$Message, [string]$Detail)
    if ($Condition) {
        Pass $Message
    } else {
        if ($Detail) { Fail "$Message ($Detail)" } else { Fail $Message }
    }
}

function Invoke-Agent {
    param([string[]]$Arguments)
    # A native command that writes to stderr raises under Stop, and "the service
    # is not installed" is an expected answer in this script.
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $Executable @Arguments 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    Write-Report ("  krida-agent {0} -> exit={1}" -f ($Arguments -join ' '), $code)
    # A non-zero exit is the only clue to *why* when the assertion fails later
    # on, so the output goes into the transcript rather than being discarded.
    if ($code -ne 0 -and $output.Trim()) {
        foreach ($line in ($output.Trim() -split "`r?`n")) {
            Write-Report "  | $line"
        }
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}

function Wait-ServiceState {
    param([string]$Expected, [int]$TimeoutSeconds = 45)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $result = Invoke-Agent @('status')
        if ($result.ExitCode -eq 0 -and $result.Output -match $Expected) {
            return $true
        }
        Start-Sleep -Milliseconds 750
    }
    return $false
}

function Get-CurrentLog {
    Get-ChildItem -Path (Join-Path $DataDir 'logs') -Filter '*.log' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime | Select-Object -Last 1
}

Remove-Item -Path $ReportPath -ErrorAction SilentlyContinue
Write-Report 'krida-agent service lifecycle verification'
Write-Report ("executable = {0}" -f $Executable)
Write-Report ("data_dir   = {0}" -f $DataDir)

$principal = New-Object Security.Principal.WindowsPrincipal(
    [Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Report 'FAIL this script must run in an elevated PowerShell'
    exit 1
}
Write-Report 'elevated = true'

if (-not (Test-Path -LiteralPath $Executable)) {
    Write-Report "FAIL executable not found: $Executable"
    exit 1
}

# Start from a clean slate: an earlier interrupted run must not decide this one.
Step 'clean slate'
if (Get-Service -Name $ServiceName -ErrorAction SilentlyContinue) {
    Write-Report '  removing a previous registration'
    Invoke-Agent @('uninstall') | Out-Null
    Start-Sleep -Seconds 2
}
if (-not $KeepData -and (Test-Path -LiteralPath $DataDir)) {
    # The evidence is only worth reading if the new outbox starts empty; pass
    # -KeepData when the state on this machine matters.
    Write-Report "  clearing $DataDir"
    for ($attempt = 0; $attempt -lt 10; $attempt++) {
        try {
            Remove-Item -LiteralPath $DataDir -Recurse -Force -ErrorAction Stop
            break
        } catch {
            Start-Sleep -Seconds 1
        }
    }
}
Test-True (-not (Get-Service -Name $ServiceName -ErrorAction SilentlyContinue)) 'no registration before install'

Step 'install'
$install = Invoke-Agent @('install')
Test-True ($install.ExitCode -eq 0) 'install exits 0'
$service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
Test-True ($null -ne $service) 'the service is registered'
Test-True ($service.StartType -eq 'Automatic') 'the service starts automatically'
$wmi = Get-CimInstance Win32_Service -Filter "Name='$ServiceName'"
Test-True ($null -ne $wmi) 'the account and path are queryable through WMI'
Test-True ($wmi.StartName -eq 'NT AUTHORITY\LocalService') 'the service runs as LocalService'
Test-True ($wmi.PathName -like '*krida-agent.exe*') 'the registration points at the agent'
Write-Report ("  description = {0}" -f $wmi.Description)

Step 'data directory access'
$acl = & icacls $DataDir 2>&1 | Out-String
foreach ($line in ($acl.Trim() -split "`r?`n")) {
    Write-Report "  | $line"
}
Test-True ($acl -match 'S-1-5-19|LOCAL SERVICE') 'LocalService is granted access to the data directory'

Step 'start'
$start = Invoke-Agent @('start')
Test-True ($start.ExitCode -eq 0) 'start exits 0'
Test-True (Wait-ServiceState 'running') 'the service reaches the running state'

Step 'running state'
Start-Sleep -Seconds 12
Test-True (Test-Path -LiteralPath (Join-Path $DataDir 'health.json')) 'the agent wrote a health sample'
Test-True (Test-Path -LiteralPath (Join-Path $DataDir 'outbox.redb')) 'the agent opened its outbox'
$log = Get-CurrentLog
Test-True ($null -ne $log) 'the agent wrote a log file'
$probe = Invoke-Agent @('probe')
Test-True ($probe.Output -match 'outbox_unavailable') 'a probe against a running service reports the locked outbox instead of failing'
Test-True ($probe.Output -match 'health: sampled_at=') 'the probe reads the health sample written by the service'
foreach ($line in ($probe.Output.Trim() -split "`r?`n")) {
    Write-Report "  | $line"
}

Step 'pause and continue'
$pause = & sc.exe pause $ServiceName 2>&1 | Out-String
Write-Report ("  sc pause -> {0}" -f $pause.Trim())
Test-True (Wait-ServiceState 'paused') 'the service reaches the paused state'
Start-Sleep -Seconds 3
$pausedInLog = $false
if ($log) {
    $pausedInLog = [bool](Select-String -Path $log.FullName -Pattern 'agent paused' -Quiet)
}
Test-True $pausedInLog 'the agent logged the pause once the loop noticed it'
$continue = & sc.exe continue $ServiceName 2>&1 | Out-String
Write-Report ("  sc continue -> {0}" -f $continue.Trim())
Test-True (Wait-ServiceState 'running') 'the service resumes to the running state'
Start-Sleep -Seconds 3
$resumedInLog = $false
if ($log) {
    $resumedInLog = [bool](Select-String -Path $log.FullName -Pattern 'agent resumed' -Quiet)
}
Test-True $resumedInLog 'the agent logged the resume'

Step 'stop'
$stop = Invoke-Agent @('stop')
Test-True ($stop.ExitCode -eq 0) 'stop exits 0'
Test-True (Wait-ServiceState 'stopped') 'the service reaches the stopped state'
Test-True (Test-Path -LiteralPath (Join-Path $DataDir 'clean-shutdown')) 'a clean shutdown wrote the marker'
$probeStopped = Invoke-Agent @('probe')
$stoppedLog = [bool]($probeStopped.Output -match 'clean_shutdown_marker: true|clean_shutdown_marker: True')
Test-True $stoppedLog 'the probe reports the clean shutdown'

Step 'durability across a restart'
$depthBefore = if ($probeStopped.Output -match 'outbox_events: (\d+)') { [int]$Matches[1] } else { -1 }
Test-True ($depthBefore -gt 0) "the outbox still holds events after a clean stop ($depthBefore)"
foreach ($line in ($probeStopped.Output.Trim() -split "`r?`n")) {
    Write-Report "  | $line"
}
$startAgain = Invoke-Agent @('start')
Test-True ($startAgain.ExitCode -eq 0) 'the service starts again'
Test-True (Wait-ServiceState 'running') 'the restarted service is running'
Start-Sleep -Seconds 8
Invoke-Agent @('stop') | Out-Null
Test-True (Wait-ServiceState 'stopped') 'the restarted service stops'
$after = Invoke-Agent @('probe')
$depthAfter = if ($after.Output -match 'outbox_events: (\d+)') { [int]$Matches[1] } else { -1 }
Test-True ($depthAfter -ge $depthBefore) "the outbox was not truncated by the restart ($depthBefore -> $depthAfter)"

Step 'failure actions'
$failure = & sc.exe qfailure $ServiceName 2>&1 | Out-String
foreach ($line in ($failure.Trim() -split "`r?`n")) {
    Write-Report "  | $line"
}
Test-True ($failure -match 'RESTART') 'the service is configured to restart after a crash'

# Deliberately last before uninstall: the kill leaves the service dead unless
# the SCM restart policy works, so nothing after it may depend on a clean state.
Step 'crash recovery'
$forCrash = Invoke-Agent @('start')
Test-True ($forCrash.ExitCode -eq 0) 'the service starts for the crash test'
Test-True (Wait-ServiceState 'running') 'the service is running before it is killed'
Start-Sleep -Seconds 6
$servicePid = (Get-CimInstance Win32_Service -Filter "Name='$ServiceName'").ProcessId
Test-True ($servicePid -gt 0) "the running service has a process id ($servicePid)"
& taskkill.exe /PID $servicePid /F 2>&1 | Out-String | ForEach-Object { Write-Report ("  taskkill -> {0}" -f $_.Trim()) }
# The state can still read RUNNING for a moment after the kill, so waiting for
# "running" would pass instantly. A *different* process id is the only proof
# that the SCM actually restarted the service.
$restartDeadline = (Get-Date).AddSeconds(45)
$newPid = 0
while ((Get-Date) -lt $restartDeadline) {
    $currentPid = (Get-CimInstance Win32_Service -Filter "Name='$ServiceName'").ProcessId
    if ($currentPid -gt 0 -and $currentPid -ne $servicePid) {
        $newPid = $currentPid
        break
    }
    Start-Sleep -Milliseconds 500
}
Test-True ($newPid -gt 0) "the SCM restarted the service after it was killed (pid $servicePid -> $newPid)"
if ($log) {
    $crashNotice = [bool](Select-String -Path $log.FullName -Pattern 'no clean-shutdown marker' -Quiet)
    Test-True $crashNotice 'the restart detected the missing clean-shutdown marker'
}

Step 'uninstall'
$uninstall = Invoke-Agent @('uninstall')
Test-True ($uninstall.ExitCode -eq 0) 'uninstall exits 0'
# The SCM can take a moment to drop the object even after the delete succeeded,
# so poll rather than sampling once.
$gone = $false
for ($attempt = 0; $attempt -lt 20; $attempt++) {
    if (-not (Get-Service -Name $ServiceName -ErrorAction SilentlyContinue)) {
        $gone = $true
        break
    }
    Start-Sleep -Milliseconds 500
}
Test-True $gone 'the registration is gone'
$statusAfter = Invoke-Agent @('status')
Test-True ($statusAfter.ExitCode -ne 0) 'status reports that the service is not installed'

Step 'summary'
$tail = Get-CurrentLog
if ($tail) {
    Write-Report ("  last log file = {0}" -f $tail.FullName)
    foreach ($line in (Get-Content -LiteralPath $tail.FullName -Tail 16)) {
        Write-Report "  | $line"
    }
}

if ($script:failures.Count -eq 0) {
    Write-Report 'RESULT: all service lifecycle checks passed'
    exit 0
}

Write-Report ("RESULT: {0} check(s) failed" -f $script:failures.Count)
foreach ($failure in $script:failures) {
    Write-Report "  - $failure"
}
exit 1
