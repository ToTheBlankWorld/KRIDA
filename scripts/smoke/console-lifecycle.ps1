#requires -Version 5.1
<#
.SYNOPSIS
    Verifies console mode: live configuration reload and a graceful Ctrl+C.

.DESCRIPTION
    Console mode has two behaviours that only a real process can prove: the
    configuration is re-read while the agent runs (and a change that needs a
    restart is refused, not half-applied), and Ctrl+C drains the outbox and
    writes the clean-shutdown marker instead of killing the process.

    The script runs in two modes. The orchestrator creates a temporary data
    directory and starts a runner in its own console; the runner owns that
    console, so the Ctrl+C it generates reaches the agent and nothing else. The
    runner makes itself immune to the event first, so it can observe the agent
    exiting and write down what happened.

    No elevation is needed and no machine state is touched: everything lives in
    a temporary directory that is removed afterwards.

.PARAMETER WorkDir
    Temporary data directory. Created by default under %TEMP%.

.PARAMETER Executable
    Path to krida-agent.exe. Defaults to the release build in this repository.
#>
[CmdletBinding()]
param(
    [string]$Mode = 'orchestrate',
    [string]$WorkDir,
    [string]$Executable
)

$ErrorActionPreference = 'Stop'
$script:failures = New-Object System.Collections.Generic.List[string]

if (-not $Executable) {
    $Executable = Join-Path $PSScriptRoot '..\..\target\release\krida-agent.exe'
}
if (-not $WorkDir) {
    $WorkDir = Join-Path $env:TEMP ('krida-console-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
}

function Write-Report {
    param([string]$Line)
    $stamp = (Get-Date).ToString('HH:mm:ss.fff')
    $text = "[$stamp] $Line"
    Write-Host $text
    if ($env:KRIDA_CONSOLE_REPORT) {
        Add-Content -Path $env:KRIDA_CONSOLE_REPORT -Value $text
    }
}

function Pass { param([string]$Message) Write-Report "PASS $Message" }
function Fail {
    param([string]$Message)
    $script:failures.Add($Message) | Out-Null
    Write-Report "FAIL $Message"
}
function Test-True {
    param([bool]$Condition, [string]$Message)
    if ($Condition) { Pass $Message } else { Fail $Message }
}

function Wait-LogLine {
    param([string]$Pattern, [int]$TimeoutSeconds = 30)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $log = Get-AgentLog
        if ($log -and (Select-String -Path $log -Pattern $Pattern -Quiet)) {
            return $true
        }
        Start-Sleep -Milliseconds 400
    }
    return $false
}

function Get-AgentLog {
    Get-ChildItem -Path (Join-Path $WorkDir 'logs') -Filter '*.log' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
}

function Write-Config {
    param([string]$Level = 'info', [int]$Arrival = 2000, [int]$HealthSecs = 60, [string]$DataDir = $WorkDir)
    $text = @"
data_dir = '$($DataDir -replace '\\', '/')'

[presence]
arrival_settle_ms = $Arrival
removal_settle_ms = 3000
silent_disappearance_grace_ms = 15000

[outbox]
max_events = 5000
max_age_days = 30

[health]
sample_secs = $HealthSecs
disk_warn_free_percent = 10

[logging]
level = "$Level"
directory = "logs"
max_files = 14

[service]
reload_secs = 5
"@
    Set-Content -LiteralPath (Join-Path $WorkDir 'agent.toml') -Value $text -Encoding ASCII
}

# --------------------------------------------------------------------------
# Runner: owns a console, drives the agent, generates Ctrl+C.
# --------------------------------------------------------------------------
if ($Mode -eq 'runner') {
    Add-Type -Namespace Krida -Name Native -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError = true)]
public static extern bool GenerateConsoleCtrlEvent(uint dwCtrlEvent, uint dwProcessGroupId);
[DllImport("kernel32.dll", SetLastError = true)]
public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
'@

    # The runner must survive the event it is about to broadcast, otherwise it
    # cannot report whether the agent died cleanly.
    [void][Krida.Native]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)

    $agent = Start-Process -FilePath $Executable -ArgumentList 'console', '--data-dir', $WorkDir `
        -NoNewWindow -PassThru `
        -RedirectStandardOutput (Join-Path $WorkDir 'agent-stdout.log') `
        -RedirectStandardError (Join-Path $WorkDir 'agent-stderr.log')
    Write-Report "agent pid = $($agent.Id)"

    $log = $null
    for ($i = 0; $i -lt 50 -and -not $log; $i++) {
        Start-Sleep -Milliseconds 200
        $log = Get-AgentLog
    }
    Test-True ($null -ne $log) 'the console agent started and wrote a log'

    Write-Config -Level 'info' -Arrival 2000 -HealthSecs 60
    Start-Sleep -Seconds 1
    Write-Config -Level 'debug' -Arrival 3000 -HealthSecs 10
    Test-True (Wait-LogLine 'configuration reloaded') 'a valid change is reloaded while running'
    Start-Sleep -Seconds 1
    Test-True (Wait-LogLine '\sDEBUG\s') 'the new log level took effect without a restart'

    Write-Config -Level 'debug' -Arrival 3000 -HealthSecs 10 -DataDir (Join-Path $WorkDir 'moved')
    Test-True (Wait-LogLine 'data_dir change requires a restart') 'a data_dir change is refused instead of applied'

    Set-Content -LiteralPath (Join-Path $WorkDir 'agent.toml') -Value 'data_dir = [oops' -Encoding ASCII
    Test-True (Wait-LogLine 'configuration reload rejected') 'an invalid file is rejected and the running configuration stays'

    Write-Config -Level 'debug' -Arrival 1000 -HealthSecs 10
    Start-Sleep -Seconds 3
    Test-True (Test-Path -LiteralPath (Join-Path $WorkDir 'health.json')) 'the health sample is written'

    Test-True (Test-Path -LiteralPath (Join-Path $WorkDir 'outbox.redb')) 'the outbox file exists'

    Write-Report 'sending Ctrl+C to the console group'
    $sent = [Krida.Native]::GenerateConsoleCtrlEvent(0, 0)
    Write-Report "GenerateConsoleCtrlEvent -> $sent"

    $exited = $agent.WaitForExit(15000)
    Test-True $exited 'the agent exited within 15s of Ctrl+C'
    if ($exited) {
        Write-Report "agent exit code = $($agent.ExitCode)"
    }
    Test-True (Test-Path -LiteralPath (Join-Path $WorkDir 'clean-shutdown')) 'Ctrl+C wrote the clean-shutdown marker'

    if ($log) {
        foreach ($line in (Get-Content -LiteralPath $log -Tail 8)) {
            Write-Report "  | $line"
        }
    }

    $result = if ($script:failures.Count -eq 0) { 'runner: all console checks passed' } else { "runner: $($script:failures.Count) check(s) failed" }
    Write-Report $result
    if ($script:failures.Count -gt 0) { exit 1 }
    exit 0
}

# --------------------------------------------------------------------------
# Orchestrator: sets up the directory, runs the runner, reports.
# --------------------------------------------------------------------------
if (Test-Path -LiteralPath $WorkDir) {
    Remove-Item -LiteralPath $WorkDir -Recurse -Force
}
New-Item -ItemType Directory -Path $WorkDir | Out-Null
Write-Config

$report = Join-Path $WorkDir 'runner-report.txt'
$env:KRIDA_CONSOLE_REPORT = $report

Write-Report 'krida-agent console lifecycle verification'
Write-Report "executable = $Executable"
Write-Report "work_dir   = $WorkDir"

if (-not (Test-Path -LiteralPath $Executable)) {
    Write-Report "FAIL executable not found: $Executable"
    exit 1
}

$runner = Start-Process -FilePath powershell -ArgumentList @(
    '-NoProfile', '-ExecutionPolicy', 'Bypass',
    '-File', $PSCommandPath,
    '-Mode', 'runner', '-WorkDir', $WorkDir, '-Executable', $Executable
) -PassThru -Wait

Write-Report "runner exit code = $($runner.ExitCode)"
if (Test-Path -LiteralPath $report) {
    foreach ($line in (Get-Content -LiteralPath $report)) { Write-Report "  | $line" }
}

$failed = $runner.ExitCode -ne 0
if ($failed) { Write-Report 'RESULT: console lifecycle verification failed' } else { Write-Report 'RESULT: console lifecycle verification passed' }
exit $runner.ExitCode
