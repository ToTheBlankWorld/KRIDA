#requires -Version 5.1
<#
.SYNOPSIS
    Stage 14 end-to-end acceptance harness for KRIDA.

.DESCRIPTION
    Executes the thirteen-step acceptance scenario from docs/PROJECT_ROADMAP.md
    section 17 against the real release server and the real agent runtime:

      1. Start the central server.
      2. Register five PCs.
      3. Connect five agents.
      4. Register mouse, keyboard and headset for each PC.
      5. Disconnect the mouse from PC 03.
      6. Verify the event reaches the server.
      7. Verify the dashboard alert appears in real time.
      8. Acknowledge the alert.
      9. Confirm it appears in history.
     10. Reconnect the mouse; verify state recovery.
     11. Stop an agent; verify offline detection.
     12. Restart the server; verify recovery.
     13. Stop the server, generate events, restart; verify queued delivery.

    What is real:
      - target/release/krida-server.exe on a TLS listener, against PostgreSQL;
      - five real Runtime<MockDeviceSource> processes (scripts/e2e/agent), each
        with its own outbox, credential, TLS pinning, enrolment and heartbeat;
      - the built dashboard in a real browser (Edge by default) over CDP.

    What is not physical:
      - There is one Windows host, so the five PCs are five harness processes
        and the mouse disconnect is the harness control channel, not a physical
        USB unplug. This deviation is recorded in the evidence and docs.
      - KRIDA has no "create PC" API: step 2 issues five single-use enrolment
        tokens, and step 3's agent enrolment creates the five PC rows.

    The script owns a scratch database and a scratch directory, drops/recreates
    both at the start, and leaves a timestamped JSON + Markdown evidence set in
    the work directory. It never touches the development database.

.PARAMETER WorkDir
    Evidence directory. Recreated on every run.

.PARAMETER Port
    Loopback TLS port for the server.

.PARAMETER Container
    PostgreSQL container from deploy/dev/docker-compose.yml.

.PARAMETER Database
    Scratch database name. Dropped and recreated by this script.

.PARAMETER Browser
    edge or chrome (or an absolute browser executable path).
#>
param(
    [string]$WorkDir = (Join-Path $env:TEMP 'opencode\krida-stage14'),
    [int]$Port = 8450,
    [string]$Container = 'krida-postgres-dev',
    [string]$Database = 'krida_s14_e2e',
    [string]$Browser = 'edge'
)

$ErrorActionPreference = 'Stop'

$script:repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:ServerExe = Join-Path $script:repo 'target\release\krida-server.exe'
$script:BootstrapExe = Join-Path $script:repo 'target\release\krida-bootstrap.exe'
$script:HarnessExe = Join-Path $script:repo 'target\e2e\release\krida-e2e-agent.exe'
$script:WebDir = Join-Path $script:repo 'web\dist'
$script:BrowserScript = Join-Path $script:repo 'scripts\e2e\browser-acceptance.mjs'

$script:baseUrl = "https://localhost:$Port"
$script:caCert = Join-Path $WorkDir 'pki\venue-ca.pem'
$script:jar = Join-Path $WorkDir 'cookies.txt'
$script:bodyPath = Join-Path $WorkDir 'body.json'
$script:requestPath = Join-Path $WorkDir 'request.json'
$script:OwnerEmail = 'owner@e2e.local'

$script:failures = New-Object System.Collections.ArrayList
$script:passes = 0
$script:steps = New-Object System.Collections.ArrayList
$script:currentStep = $null
$script:runStartedAt = $null
$script:server = $null
$script:serverStarts = 0
$script:agents = @()
$script:browserProcess = $null
$script:browserControl = $null
$script:browserInfo = $null
$script:trapError = $null
$script:password = $null

# --------------------------------------------------------------------------
# Reporting and evidence helpers
# --------------------------------------------------------------------------
function Get-Utc {
    return [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
}

function Write-Utf8 {
    param([string]$Path, [string]$Text)
    [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding($false)))
}

function Write-Report {
    param([string]$Message)
    $line = "$(Get-Utc)  $Message"
    Write-Host $line
    if ($script:runStartedAt -ne $null -and (Test-Path -LiteralPath $WorkDir)) {
        try { Add-Content -LiteralPath (Join-Path $WorkDir 'report.txt') -Value $line -Encoding UTF8 } catch { }
    }
}

function Test-True {
    param([bool]$Condition, [string]$Message)
    if ($Condition) {
        $script:passes++
        Write-Report "PASS  $Message"
    } else {
        [void]$script:failures.Add($Message)
        Write-Report "FAIL  $Message"
    }
    if ($script:currentStep -ne $null) {
        $check = [ordered]@{ at = (Get-Utc); ok = [bool]$Condition; message = $Message }
        $script:currentStep.checks = @($script:currentStep.checks) + @($check)
        if (-not $Condition) { $script:currentStep.failed = $true }
    }
}

function Write-Evidence {
    $status = 'passed'
    if ($script:failures.Count -gt 0 -or $script:trapError) { $status = 'failed' }
    $payload = [ordered]@{
        stage = 14
        title = 'KRIDA end-to-end acceptance evidence'
        started_at = $script:runStartedAt
        updated_at = (Get-Utc)
        status = $status
        failures = @($script:failures)
        trap_error = $script:trapError
        environment = [ordered]@{
            host = $env:COMPUTERNAME
            os = [Environment]::OSVersion.VersionString
            powershell = $PSVersionTable.PSVersion.ToString()
            node = $script:nodeVersion
            browser_requested = $Browser
            work_dir = $WorkDir
            database = $Database
            container = $Container
            port = $Port
            base_url = $script:baseUrl
            git_head = $script:gitHead
            git_status_at_start = $script:gitStatusAtStart
            server_sha256 = $script:serverHash
            harness_sha256 = $script:harnessHash
            web_index_sha256 = $script:webHash
        }
        configuration = [ordered]@{
            server_heartbeat_secs = 5
            server_offline_after_secs = 10
            server_sweep_interval_secs = 15
            agent_presence_arrival_settle_ms = 150
            agent_presence_removal_settle_ms = 150
            agent_presence_silent_grace_ms = 1000
            agent_heartbeat_secs = 5
            agent_request_timeout_secs = 2
            agent_retry_base_secs = 1
            agent_retry_max_secs = 4
            alert_rule_peripheral_removed_verification_secs = 20
            alert_rule_peripheral_removed_cooldown_secs = 300
            note = 'Presence settle times are the fast values used by the agent simulator; server production defaults are unchanged. The peripheral_removed rule was left at its built-in default (20 s verification, 15 s sweeps) rather than changed through the API.'
        }
        interpretations = @(
            'Step 2: KRIDA has no separate PC-create API. Five single-use enrolment tokens were issued (the product registration workflow); the five PC rows are created when the five agents enrol in step 3.',
            'Steps 5 and 10: with one Windows host and no physical USB hardware, the mouse disconnect/reconnect is driven through the harness control channel on a real Runtime<MockDeviceSource> agent process. This proves the software pipeline, not a physical USB removal.',
            'Step 4: the 15 peripherals were registered through the supported POST /api/v1/inventory API, which is the same endpoint the dashboard Register dialog calls. The PC detail screen was captured in the browser as additional evidence.'
        )
        steps = @($script:steps)
        browser = $script:browserInfo
        carry_overs = $script:carryOvers
        artefacts = [ordered]@{
            work_dir = $WorkDir
            report = (Join-Path $WorkDir 'report.txt')
            evidence_json = (Join-Path $WorkDir 'acceptance-evidence.json')
            screenshots_dir = (Join-Path $WorkDir 'screenshots')
            browser_evidence = (Join-Path $WorkDir 'browser-work\browser-evidence.json')
        }
    }
    try {
        Write-Utf8 (Join-Path $WorkDir 'acceptance-evidence.json') ($payload | ConvertTo-Json -Depth 14)
    } catch {
        Write-Host "could not write acceptance-evidence.json: $($_.Exception.Message)"
    }
}

function Start-Step {
    param([int]$Number, [string]$Title)
    $script:currentStep = [ordered]@{
        step = $Number
        title = $Title
        started_at = (Get-Utc)
        completed_at = $null
        status = 'in_progress'
        failed = $false
        checks = @()
        detail = ''
        data = $null
        artefacts = @()
    }
    Write-Report "--- step ${Number}: $Title ---"
}

function Add-StepData {
    param([object]$Data)
    if ($script:currentStep -ne $null) { $script:currentStep.data = $Data }
}

function Complete-Step {
    param([string]$Detail = '', [string[]]$Artefacts = @())
    if ($script:currentStep -eq $null) { return }
    $script:currentStep.completed_at = (Get-Utc)
    if ($script:currentStep.failed) { $script:currentStep.status = 'Failed' } else { $script:currentStep.status = 'Passed' }
    $script:currentStep.detail = $Detail
    if ($Artefacts.Count -gt 0) { $script:currentStep.artefacts = @($Artefacts) }
    [void]$script:steps.Add($script:currentStep)
    Write-Report "=== step $($script:currentStep.step): $($script:currentStep.status) ==="
    $script:currentStep = $null
    Write-Evidence
}

function Add-Outcome {
    param(
        [string]$Id,
        [string]$Title,
        [string]$Status,
        [string]$Detail,
        [object]$Data = $null
    )
    $item = [ordered]@{
        step = $Id
        title = $Title
        started_at = (Get-Utc)
        completed_at = (Get-Utc)
        status = $Status
        checks = @()
        detail = $Detail
        data = $Data
        artefacts = @()
    }
    [void]$script:steps.Add($item)
    Write-Report "--- ${Id}: $Title -> $Status ($Detail) ---"
}

# --------------------------------------------------------------------------
# Generic helpers
# --------------------------------------------------------------------------
function Wait-Until {
    param([scriptblock]$Condition, [int]$Seconds = 30)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            if (& $Condition) { return $true }
        } catch {
        }
        Start-Sleep -Milliseconds 300
    }
    return $false
}

function Get-FileSha256 {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-IsoDate {
    param([string]$Iso)
    if (-not $Iso) { return $null }
    return [DateTimeOffset]::Parse($Iso, [Globalization.CultureInfo]::InvariantCulture).UtcDateTime
}

function Get-MsBetween {
    param([string]$FromIso, [string]$ToIso)
    $from = Get-IsoDate $FromIso
    $to = Get-IsoDate $ToIso
    if ($null -eq $from -or $null -eq $to) { return $null }
    return [int][Math]::Round(($to - $from).TotalMilliseconds)
}

function Invoke-Api {
    param(
        [string]$Path,
        [string]$Method = 'GET',
        [object]$Body = $null,
        [switch]$Anonymous,
        [switch]$Persist
    )
    $arguments = @(
        '-s', '--ssl-no-revoke',
        '--cacert', $script:caCert,
        '--connect-timeout', '5', '--max-time', '20',
        '-o', $script:bodyPath, '-w', '%{http_code}', '-X', $Method
    )
    if (-not $Anonymous) { $arguments += @('-b', $script:jar) }
    if ($Persist -or -not $Anonymous) { $arguments += @('-c', $script:jar) }
    if ($null -ne $Body) {
        $json = if ($Body -is [string]) { $Body } else { $Body | ConvertTo-Json -Depth 8 -Compress }
        Write-Utf8 $script:requestPath $json
        $arguments += @('-H', 'Content-Type: application/json', '--data-binary', "@$($script:requestPath)")
    }
    $arguments += "$($script:baseUrl)$Path"

    $raw = & curl.exe @arguments
    $code = [int](($raw | Out-String).Trim())
    $text = ''
    if (Test-Path -LiteralPath $script:bodyPath) { $text = [IO.File]::ReadAllText($script:bodyPath) }
    $json = $null
    if ($text -and $text.TrimStart().StartsWith('{')) {
        try { $json = $text | ConvertFrom-Json } catch { $json = $null }
    }
    return [pscustomobject]@{ Status = $code; Text = $text; Json = $json }
}

function Get-DbScalar {
    param([string]$Sql)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & docker exec $Container psql -U krida -d $Database -v ON_ERROR_STOP=1 -tAc $Sql 2>&1
    $code = $LASTEXITCODE
    $ErrorActionPreference = $previous
    if ($code -ne 0) { throw "psql failed: $(($output | Out-String).Trim())" }
    return (($output | Out-String).Trim())
}

function Get-DbRow {
    param([string]$Sql)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & docker exec $Container psql -U krida -d $Database -v ON_ERROR_STOP=1 -tAc $Sql 2>&1
    $code = $LASTEXITCODE
    $ErrorActionPreference = $previous
    if ($code -ne 0) { throw "psql failed: $(($output | Out-String).Trim())" }
    return @((($output | Out-String).Trim() -split "`r?`n"))
}

function Get-Fleet {
    $response = Invoke-Api -Path '/api/v1/pcs?limit=200'
    if ($response.Status -ne 200) { throw "fleet query failed (status $($response.Status)): $($response.Text)" }
    return @($response.Json.pcs)
}

function Get-PcByName {
    param([string]$Name)
    $pcs = @(Get-Fleet)
    return ($pcs | Where-Object { $_.name -eq $Name } | Select-Object -First 1)
}

function Get-PcDetail {
    param([string]$PcId)
    $response = Invoke-Api -Path "/api/v1/pcs/$PcId"
    if ($response.Status -ne 200) { return $null }
    return $response.Json
}

function Get-AlertDetail {
    param([string]$AlertId)
    $response = Invoke-Api -Path "/api/v1/alerts/$AlertId"
    if ($response.Status -ne 200) { return $null }
    return $response.Json
}

function Find-Agent {
    param([string]$Name)
    foreach ($agent in $script:agents) {
        if ($agent.PcName -eq $Name) { return $agent }
    }
    return $null
}

# --------------------------------------------------------------------------
# Harness control channel
# --------------------------------------------------------------------------
function Send-Harness {
    param([string]$ControlPort, [string]$Command, [int]$TimeoutMs = 10000)
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $client.Connect('127.0.0.1', [int]$ControlPort)
        $client.ReceiveTimeout = $TimeoutMs
        $client.SendTimeout = $TimeoutMs
        $stream = $client.GetStream()
        $bytes = [Text.Encoding]::ASCII.GetBytes("$Command`n")
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Flush()
        $buffer = New-Object byte[] 65536
        $memory = New-Object IO.MemoryStream
        while ($true) {
            $read = $stream.Read($buffer, 0, $buffer.Length)
            if ($read -le 0) { break }
            $memory.Write($buffer, 0, $read)
            $text = [Text.Encoding]::UTF8.GetString($memory.ToArray())
            if ($text.Contains("`n")) { break }
        }
        $line = ([Text.Encoding]::UTF8.GetString($memory.ToArray())).Trim()
        if (-not $line) { throw "harness returned no reply to '$Command'" }
        return ($line | ConvertFrom-Json)
    } finally {
        $client.Close()
    }
}

function Get-HarnessState {
    param($Agent)
    return (Send-Harness -ControlPort $Agent.ControlPort -Command 'state')
}

function Wait-ProcessExit {
    param($Process, [int]$Seconds = 15)
    if ($null -eq $Process) { return $true }
    try {
        if ($Process.HasExited) { return $true }
        return $Process.WaitForExit($Seconds * 1000)
    } catch {
        return $true
    }
}

# --------------------------------------------------------------------------
# Server and browser process helpers
# --------------------------------------------------------------------------
function Wait-ForPort {
    param([int]$Seconds = 30)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $client = New-Object Net.Sockets.TcpClient
        try {
            $client.Connect('127.0.0.1', $Port)
            $client.Close()
            return $true
        } catch {
            $client.Dispose()
            Start-Sleep -Milliseconds 250
        }
    }
    return $false
}

function Wait-ForPortClosed {
    param([int]$Seconds = 20)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $client = New-Object Net.Sockets.TcpClient
        try {
            $client.Connect('127.0.0.1', $Port)
            $client.Close()
            Start-Sleep -Milliseconds 250
        } catch {
            $client.Dispose()
            return $true
        }
    }
    return $false
}

function Set-ServerEnv {
    param([string]$Pki)
    $env:KRIDA_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/$Database"
    $env:KRIDA_BIND = "127.0.0.1:$Port"
    $env:KRIDA_TLS_CERT = Join-Path $Pki 'server.pem'
    $env:KRIDA_TLS_KEY = Join-Path $Pki 'server.key'
    $env:KRIDA_HEARTBEAT_SECS = '5'
    $env:KRIDA_OFFLINE_AFTER_SECS = '10'
    $env:KRIDA_WEB_DIR = $script:WebDir
}

function Start-KridaServer {
    param([string]$Tag)
    $script:serverStarts++
    Set-ServerEnv -Pki (Join-Path $WorkDir 'pki')
    $stdout = Join-Path $WorkDir "server-$Tag-stdout.log"
    $stderr = Join-Path $WorkDir "server-$Tag-stderr.log"
    $process = Start-Process -FilePath $script:ServerExe -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    if (-not (Wait-ForPort -Seconds 30)) {
        if ($process.HasExited) { Write-Report "server exited with $($process.ExitCode)" }
        throw "the TLS listener never came up for $Tag"
    }
    $script:server = $process
    Write-Report "started server ($Tag, pid $($process.Id))"
    return $process
}

function Stop-KridaServer {
    if ($null -ne $script:server) {
        $process = $script:server
        if (-not $process.HasExited) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            [void](Wait-ProcessExit -Process $process -Seconds 10)
        }
        $script:server = $null
    }
    [void](Wait-ForPortClosed -Seconds 20)
}

function Wait-Health {
    param([int]$Seconds = 30)
    return (Wait-Until -Seconds $Seconds -Condition {
        $response = & curl.exe -s --ssl-no-revoke --cacert $script:caCert --max-time 3 -o NUL -w '%{http_code}' "$($script:baseUrl)/healthz"
        return (($response | Out-String).Trim() -eq '200')
    })
}

function Invoke-BrowserControl {
    param([string]$Path, [string]$Method = 'GET', [object]$Body = $null, [int]$TimeoutSec = 120)
    if (-not $script:browserControl) { throw 'browser control channel is not running' }
    $uri = "$($script:browserControl)$Path"
    try {
        if ($Method -eq 'GET') {
            return Invoke-RestMethod -Uri $uri -Method Get -TimeoutSec $TimeoutSec
        }
        $json = if ($null -eq $Body) { '{}' } else { $Body | ConvertTo-Json -Depth 10 -Compress }
        return Invoke-RestMethod -Uri $uri -Method Post -ContentType 'application/json' -Body $json -TimeoutSec $TimeoutSec
    } catch {
        throw "browser control $Path failed: $($_.Exception.Message)"
    }
}

function Start-BrowserHarness {
    $browserWork = Join-Path $WorkDir 'browser-work'
    $shots = Join-Path $WorkDir 'screenshots'
    New-Item -ItemType Directory -Force -Path $browserWork | Out-Null
    New-Item -ItemType Directory -Force -Path $shots | Out-Null
    $readyFile = Join-Path $browserWork 'ready.json'
    $node = Get-Command node.exe -ErrorAction SilentlyContinue
    if (-not $node) { $node = Get-Command node -ErrorAction SilentlyContinue }
    if (-not $node) { throw 'node is required to drive the browser acceptance harness' }

    $arguments = @(
        $script:BrowserScript,
        '--browser', $Browser,
        '--base-url', $script:baseUrl,
        '--email', $script:OwnerEmail,
        '--work-dir', $browserWork,
        '--screenshots-dir', $shots,
        '--ready-file', $readyFile,
        '--control-port', '0'
    )
    $env:KRIDA_E2E_PASSWORD = $script:password
    try {
        $script:browserProcess = Start-Process -FilePath $node.Source -ArgumentList $arguments -PassThru -WindowStyle Hidden `
            -RedirectStandardOutput (Join-Path $browserWork 'node-stdout.log') `
            -RedirectStandardError (Join-Path $browserWork 'node-stderr.log')
    } finally {
        Remove-Item Env:KRIDA_E2E_PASSWORD -ErrorAction SilentlyContinue
    }
    $ready = $false
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline -and -not $ready) {
        if (Test-Path -LiteralPath $readyFile) { $ready = $true; break }
        if ($script:browserProcess.HasExited) { break }
        Start-Sleep -Milliseconds 200
    }
    if (-not $ready) {
        throw "browser harness did not write ready.json (exited=$($script:browserProcess.HasExited))"
    }
    $readyJson = (Get-Content -LiteralPath $readyFile -Raw) | ConvertFrom-Json
    $script:browserControl = $readyJson.controlUrl
    Write-Report "browser harness control at $($script:browserControl) (pid $($script:browserProcess.Id))"

    $initialized = $false
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Date) -lt $deadline) {
        if ($script:browserProcess.HasExited) { break }
        try {
            $status = Invoke-BrowserControl -Path '/status' -TimeoutSec 15
            if ($status.phase -eq 'ready') { $initialized = $true; break }
            if ($status.phase -eq 'error') {
                throw "browser harness failed to initialize: $($status.error)"
            }
        } catch {
            throw $_
        }
        Start-Sleep -Milliseconds 300
    }
    if (-not $initialized) { throw 'browser harness did not become ready within 60 seconds' }
    return $status
}

function Cleanup-All {
    if ($script:browserControl) {
        try {
            [void](Invoke-BrowserControl -Path '/shutdown' -TimeoutSec 5)
        } catch { }
        if ($null -ne $script:browserProcess) {
            [void](Wait-ProcessExit -Process $script:browserProcess -Seconds 5)
            if (-not $script:browserProcess.HasExited) {
                & taskkill /PID $script:browserProcess.Id /T /F 2>$null | Out-Null
            }
        }
        $script:browserControl = $null
    }
    foreach ($agent in $script:agents) {
        if ($null -eq $agent.Process) { continue }
        if (-not $agent.Process.HasExited) {
            try { [void](Send-Harness -ControlPort $agent.ControlPort -Command 'shutdown' -TimeoutMs 3000) } catch { }
            if (-not (Wait-ProcessExit -Process $agent.Process -Seconds 5)) {
                Stop-Process -Id $agent.Process.Id -Force -ErrorAction SilentlyContinue
            }
        }
    }
    Stop-KridaServer
}

# ==========================================================================
# Start of run
# ==========================================================================
$script:runStartedAt = Get-Utc

$listener = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
if ($listener) {
    Write-Host "FAIL port $Port is already in use by pid $($listener[0].OwningProcess)"
    exit 1
}

trap {
    $script:trapError = $_.Exception.Message
    Write-Host "ERROR: $($_.Exception.Message)"
    if ($script:runStartedAt -ne $null -and (Test-Path -LiteralPath $WorkDir)) {
        try { Add-Content -LiteralPath (Join-Path $WorkDir 'report.txt') -Value "$(Get-Utc)  ERROR  $($_.Exception.Message)" -Encoding UTF8 } catch { }
        if ($script:currentStep -ne $null) {
            $script:currentStep.completed_at = (Get-Utc)
            $script:currentStep.status = 'Failed'
            $script:currentStep.detail = "terminating error: $($_.Exception.Message)"
            [void]$script:steps.Add($script:currentStep)
            $script:currentStep = $null
        }
        [void]$script:failures.Add("terminating error: $($_.Exception.Message)")
        Write-Evidence
    }
    Cleanup-All
    exit 1
}

if (Test-Path -LiteralPath $WorkDir) {
    $removed = $false
    for ($attempt = 0; $attempt -lt 10 -and -not $removed; $attempt++) {
        try {
            Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction Stop
            $removed = $true
        } catch {
            Start-Sleep -Milliseconds 400
        }
    }
    if (-not $removed) { throw "cannot clear $WorkDir; a previous run still holds a file there" }
}
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $WorkDir 'screenshots') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $WorkDir 'agents') | Out-Null

$script:gitHead = (& git -C $script:repo rev-parse HEAD | Out-String).Trim()
$script:gitStatusAtStart = (& git -C $script:repo status --porcelain | Out-String).Trim()
$script:serverHash = Get-FileSha256 $script:ServerExe
$script:harnessHash = Get-FileSha256 $script:HarnessExe
$script:webHash = Get-FileSha256 (Join-Path $script:WebDir 'index.html')
$nodeCommand = Get-Command node.exe -ErrorAction SilentlyContinue
if (-not $nodeCommand) { $nodeCommand = Get-Command node -ErrorAction SilentlyContinue }
$script:nodeVersion = if ($nodeCommand) { (& $nodeCommand.Source --version | Out-String).Trim() } else { 'missing' }
$script:carryOvers = @()

Write-Report 'KRIDA Stage 14 end-to-end acceptance'
Write-Report "work_dir  = $WorkDir"
Write-Report "server    = $($script:ServerExe)"
Write-Report "harness   = $($script:HarnessExe)"
Write-Report "database  = $Database on $Container"
Write-Report "browser   = $Browser"
Write-Report "git_head  = $($script:gitHead)"
Write-Report "node      = $($script:nodeVersion)"

foreach ($exe in @($script:ServerExe, $script:BootstrapExe, $script:HarnessExe)) {
    if (-not (Test-Path -LiteralPath $exe)) { throw "missing binary: $exe" }
}
if (-not (Test-Path -LiteralPath (Join-Path $script:WebDir 'index.html'))) {
    throw "missing built dashboard: $($script:WebDir)\index.html"
}
if (-not (Test-Path -LiteralPath $script:BrowserScript)) {
    throw "missing browser harness: $($script:BrowserScript)"
}

# ==========================================================================
# Step 1 - Start the central server
# ==========================================================================
Start-Step 1 'Start the central server'
$script:password = 's14-' + [guid]::NewGuid().ToString('N')

$previousEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
& docker exec $Container psql -U krida -d postgres -c "DROP DATABASE IF EXISTS $Database WITH (FORCE)" 2>&1 | Out-Null
& docker exec $Container psql -U krida -d postgres -c "CREATE DATABASE $Database" 2>&1 | Out-Null
$createDatabaseCode = $LASTEXITCODE
$ErrorActionPreference = $previousEap
Test-True ($createDatabaseCode -eq 0) 'the scratch PostgreSQL database was created'


$env:KRIDA_TLS_NAMES = 'localhost'
$pki = Join-Path $WorkDir 'pki'
$initOutput = & $script:ServerExe init $pki 2>&1
Test-True (Test-Path -LiteralPath (Join-Path $pki 'venue-ca.pem')) 'the venue PKI was generated'
Test-True (Test-Path -LiteralPath (Join-Path $pki 'server.pem')) 'the server certificate was generated'
Remove-Item Env:KRIDA_TLS_NAMES -ErrorAction SilentlyContinue

$env:KRIDA_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/$Database"
$env:KRIDA_BOOTSTRAP_EMAIL = $script:OwnerEmail
$env:KRIDA_BOOTSTRAP_PASSWORD = $script:password
$bootstrapOutput = & $script:BootstrapExe 2>&1
Test-True ($LASTEXITCODE -eq 0) 'the bootstrap owner was created'
Remove-Item Env:KRIDA_BOOTSTRAP_PASSWORD -ErrorAction SilentlyContinue

$server = Start-KridaServer -Tag 'start1'
Test-True ($null -ne $server) 'the server is listening with TLS'
Test-True (Wait-Health -Seconds 20) 'GET /healthz answers 200 through the venue CA'

$untrusted = & curl.exe -s -o NUL -w '%{http_code}' --max-time 5 "$($script:baseUrl)/healthz" 2>$null
Test-True ($LASTEXITCODE -ne 0) 'the venue CA is not trusted by the operating system certificate store'
$trusted = & curl.exe -s --ssl-no-revoke -o NUL -w '%{http_code}' --cacert $script:caCert "$($script:baseUrl)/healthz"
Test-True (($trusted | Out-String).Trim() -eq '200') 'the venue CA validates the TLS endpoint'

$login = Invoke-Api -Path '/api/v1/auth/login' -Method POST -Anonymous -Persist `
    -Body @{ email = $script:OwnerEmail; password = $script:password }
Test-True ($login.Status -eq 200) "the owner can sign in (status $($login.Status))"
Test-True ((Get-DbScalar "SELECT count(*) FROM pcs") -eq '0') 'the fleet starts empty'

Add-StepData ([ordered]@{
    server_pid = $server.Id
    bootstrap_exit = $LASTEXITCODE
    health_trusted_status = ($trusted | Out-String).Trim()
    login_status = $login.Status
    owner_email = $script:OwnerEmail
})
Complete-Step -Detail 'Scratch database, venue PKI, bootstrap owner and TLS server started; signed in as owner.'

# ==========================================================================
# Step 2 - Register five PCs
# ==========================================================================
Start-Step 2 'Register five PCs'
$pcNames = @('PC-01', 'PC-02', 'PC-03', 'PC-04', 'PC-05')
$serialPrefixes = @('S14-PC01', 'S14-PC02', 'S14-PC03', 'S14-PC04', 'S14-PC05')
$tokens = @{}
for ($index = 0; $index -lt $pcNames.Count; $index++) {
    $name = $pcNames[$index]
    $response = Invoke-Api -Path '/api/v1/enrollment-tokens' -Method POST -Body @{ label = "s14-register-$name"; hours = 1 }
    $ok = ($response.Status -eq 200 -and $null -ne $response.Json -and -not [string]::IsNullOrEmpty($response.Json.token))
    Test-True $ok "single-use enrolment token issued for $name (status $($response.Status))"
    if ($ok) { $tokens[$name] = $response.Json.token }
}
$tokenCount = Get-DbScalar "SELECT count(*) FROM enrollment_tokens WHERE label LIKE 's14-register-PC-0%'"
Test-True ($tokenCount -eq '5') "five enrolment tokens are recorded for the five PCs (found $tokenCount)"
$pcsBefore = Get-DbScalar 'SELECT count(*) FROM pcs'
Test-True ($pcsBefore -eq '0') 'PC records are still zero before agent enrolment (no separate PC-create API exists)'

Add-StepData ([ordered]@{
    interpretation = 'Five single-use enrolment tokens issued; the five PC rows are created by the five agents enrolling in step 3. KRIDA has no separate PC-create API.'
    token_labels = @($pcNames | ForEach-Object { "s14-register-$_" })
    tokens_issued = $tokens.Count
    pcs_before_enrolment = [int]$pcsBefore
})
Complete-Step -Detail 'Five single-use tokens issued (product registration workflow); PC rows created on enrolment in step 3.'

# ==========================================================================
# Step 3 - Connect five agents
# ==========================================================================
Start-Step 3 'Connect five agents'
$connectStarted = Get-Utc
for ($index = 0; $index -lt $pcNames.Count; $index++) {
    $name = $pcNames[$index]
    $prefix = $serialPrefixes[$index]
    $dataDir = Join-Path $WorkDir "agents\$name"
    New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
    $stdout = Join-Path $WorkDir "agents\$name-stdout.log"
    $stderr = Join-Path $WorkDir "agents\$name-stderr.log"
    $arguments = @(
        '--data-dir', $dataDir,
        '--server', $script:baseUrl,
        '--ca', $script:caCert,
        '--token', $tokens[$name],
        '--machine-name', $name,
        '--serial-prefix', $prefix,
        '--control-port', '0',
        '--heartbeat-secs', '5',
        '--tick-ms', '200'
    )
    $process = Start-Process -FilePath $script:HarnessExe -ArgumentList $arguments -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $agent = [pscustomobject]@{
        PcName = $name
        SerialPrefix = $prefix
        DataDir = $dataDir
        ControlPort = 0
        Process = $process
        StartedAt = (Get-Utc)
    }
    $script:agents += $agent
    $startedFile = Join-Path $dataDir 'harness-started.json'
    $ready = Wait-Until -Seconds 20 -Condition { Test-Path -LiteralPath $startedFile }
    Test-True $ready "harness process for $name started and wrote harness-started.json (pid $($process.Id))"
    if ($ready) {
        $started = (Get-Content -LiteralPath $startedFile -Raw) | ConvertFrom-Json
        $agent.ControlPort = [int]$started.control_port
    }
}

$allOnline = Wait-Until -Seconds 60 -Condition {
    $states = $true
    foreach ($agent in $script:agents) {
        $state = Get-HarnessState -Agent $agent
        if ($state.link_state -ne 'online' -or [string]::IsNullOrEmpty($state.pc_id)) { $states = $false; break }
    }
    if (-not $states) { return $false }
    $fleet = @(Get-Fleet)
    return ($fleet.Count -eq 5)
}
Test-True $allOnline 'all five agent runtimes reached link_state=online and the fleet lists five PCs'

$fleetAfterConnect = @(Get-Fleet)
$registered = 0
foreach ($name in $pcNames) {
    $pc = $fleetAfterConnect | Where-Object { $_.name -eq $name } | Select-Object -First 1
    if ($null -ne $pc -and $pc.status -eq 'online' -and $null -ne $pc.last_seen_at) { $registered++ }
}
Test-True ($registered -eq 5) "all five named PCs are online with a heartbeat ($registered of 5)"

$devicesReady = Wait-Until -Seconds 30 -Condition {
    $total = [int](Get-DbScalar 'SELECT count(*) FROM devices')
    $present = [int](Get-DbScalar 'SELECT count(*) FROM devices WHERE present = true')
    return ($total -eq 15 -and $present -eq 15)
}
Test-True $devicesReady 'fifteen peripherals were reported present by the five agents (three each)'

$serialised = 0
foreach ($name in $pcNames) {
    $pc = Get-PcByName -Name $name
    if ($null -eq $pc) { continue }
    $detail = Get-PcDetail -PcId $pc.id
    $keys = @($detail.devices | ForEach-Object { $_.stable_key })
    $prefix = ($script:agents | Where-Object { $_.PcName -eq $name }).SerialPrefix
    $expected = @("serial:$prefix-MOUSE", "serial:$prefix-KEYBOARD", "serial:$prefix-HEADSET")
    $hasAll = $true
    foreach ($key in $expected) {
        if (-not ($keys -contains $key)) { $hasAll = $false }
    }
    if ($hasAll) { $serialised++ }
    $agent = Find-Agent -Name $name
    $agent | Add-Member -NotePropertyName PcId -NotePropertyValue $pc.id -Force
}
Test-True ($serialised -eq 5) 'each PC reports serial-bearing mouse, keyboard and headset devices'

Test-True ((Get-DbScalar "SELECT count(*) FROM pcs WHERE status = 'online'") -eq '5') 'the database records all five PCs online'

Add-StepData ([ordered]@{
    connect_started_at = $connectStarted
    agents = @($script:agents | ForEach-Object {
        $state = Get-HarnessState -Agent $_
        [ordered]@{
            pc = $_.PcName
            pid = $_.Process.Id
            control_port = $_.ControlPort
            data_dir = $_.DataDir
            pc_id = $state.pc_id
            link_state = $state.link_state
            started_at = $_.StartedAt
        }
    })
    fleet = $fleetAfterConnect
})
Complete-Step -Detail 'Five agent runtimes enrolled with single-use tokens, came online and reported 15 serial-bearing peripherals.'

# --------------------------------------------------------------------------
# Browser ready for dashboard evidence (steps 4, 7-10, 11, 12)
# --------------------------------------------------------------------------
$browserStatus = Start-BrowserHarness
$script:browserInfo = $browserStatus
Test-True ($browserStatus.liveBadge -eq 'Live') "dashboard opened in $($browserStatus.browser) $($browserStatus.browserVersion) with live channel Live"

# ==========================================================================
# Step 4 - Register mouse, keyboard and headset for each PC
# ==========================================================================
Start-Step 4 'Register mouse, keyboard and headset for each PC'
$assetRegistrations = @()
$registeredCount = 0
$categoryOrder = @('mouse', 'keyboard', 'headset')
$categoryLabel = @{ mouse = 'Mouse'; keyboard = 'Keyboard'; headset = 'Headset' }
foreach ($name in $pcNames) {
    $agent = Find-Agent -Name $name
    $detail = Get-PcDetail -PcId $agent.PcId
    foreach ($category in $categoryOrder) {
        $device = @($detail.devices) | Where-Object { $_.category -eq $category } | Select-Object -First 1
        if ($null -eq $device) {
            Test-True $false "PC detail lists a $category device for $name"
            continue
        }
        $serial = $device.stable_key
        if ($serial.StartsWith('serial:')) { $serial = $serial.Substring(7) }
        $label = "$name $($categoryLabel[$category])"
        $body = @{
            label = $label
            category = $category
            serial = $serial
            pc_id = $agent.PcId
            device_id = $device.id
        }
        $response = Invoke-Api -Path '/api/v1/inventory' -Method POST -Body $body
        $ok = ($response.Status -eq 200 -and $null -ne $response.Json -and $response.Json.serial -eq $serial -and $response.Json.pc_id -eq $agent.PcId)
        if ($ok) { $registeredCount++ }
        Test-True $ok "registered $label ($($device.name), serial $serial)"
        $assetRegistrations += [ordered]@{
            pc = $name
            device = $category
            label = $label
            serial = $serial
            asset_id = if ($response.Json) { $response.Json.id } else { $null }
            status = $response.Status
            observation = if ($response.Json) { $response.Json.observation } else { $null }
        }
    }
}
Test-True ($registeredCount -eq 15) "fifteen inventory assets were registered ($registeredCount of 15)"
$inventory = Invoke-Api -Path '/api/v1/inventory?limit=200'
$assetTotal = if ($inventory.Json) { $inventory.Json.total } else { -1 }
Test-True ($assetTotal -eq 15) "the inventory register lists fifteen assets (total $assetTotal)"
foreach ($name in $pcNames) {
    $agent = Find-Agent -Name $name
    $detail = Get-PcDetail -PcId $agent.PcId
    $assetCount = @($detail.assets).Count
    if ($assetCount -ne 3) { Test-True $false "$name detail lists three registered assets (found $assetCount)" }
}

$pc01 = Find-Agent -Name 'PC-01'
$pc01Detail = Get-PcDetail -PcId $pc01.PcId
$pc01Mouse = @($pc01Detail.devices) | Where-Object { $_.category -eq 'mouse' } | Select-Object -First 1
$step4Browser = $null
try {
    $step4Browser = Invoke-BrowserControl -Path '/verify-pc' -Method POST -Body @{
        pc = 'PC-01'
        pcId = $pc01.PcId
        deviceName = $pc01Mouse.name
        screenshot = "step04-assets-registered-$Browser.png"
    }
    Test-True ($step4Browser.ok -eq $true) 'dashboard PC-01 screen shows the registered mouse in place'
    $registeredText = [string]$step4Browser.registeredText
    Test-True ($registeredText -match 'PC-01 Mouse') 'dashboard PC-01 screen lists the registered asset register entries'
} catch {
    Test-True $false "dashboard step 4 screenshot failed: $($_.Exception.Message)"
}

Add-StepData ([ordered]@{
    registered = $registeredCount
    inventory_total = $assetTotal
    registrations = $assetRegistrations
    dashboard_check = $step4Browser
})
$artefacts = @()
if ($step4Browser -and $step4Browser.screenshot) { $artefacts += $step4Browser.screenshot.path }
Complete-Step -Detail 'All 15 peripherals registered through the supported inventory API; PC detail checked in the dashboard.' -Artefacts $artefacts

# ==========================================================================
# Step 5 - Disconnect the mouse from PC 03
# ==========================================================================
Start-Step 5 'Disconnect the mouse from PC 03'
$pc03 = Find-Agent -Name 'PC-03'
$pc03DetailBefore = Get-PcDetail -PcId $pc03.PcId
$pc03Mouse = @($pc03DetailBefore.devices) | Where-Object { $_.category -eq 'mouse' } | Select-Object -First 1
Test-True ($null -ne $pc03Mouse -and $pc03Mouse.present -eq $true) 'PC-03 mouse is present before the disconnect'

$arm5 = Invoke-BrowserControl -Path '/arm' -Method POST -Body @{
    pc = 'PC-03'
    title = 'Peripheral removed'
    timeoutMs = 70000
}
Test-True ($arm5.ok -eq $true -and -not [string]::IsNullOrEmpty($arm5.armed.armedAt)) 'dashboard Alerts screen armed before the disconnect'

$unplugAt = Get-Utc
$unplug = Send-Harness -ControlPort $pc03.ControlPort -Command 'unplug mouse'
Test-True ($unplug.ok -eq $true -and $unplug.action -eq 'unplug') 'harness confirmed unplug of mouse on PC-03'
Test-True ($unplug.stable_key -eq "serial:$($pc03.SerialPrefix)-MOUSE") "unplug target is PC-03 mouse ($($unplug.stable_key))"

Add-StepData ([ordered]@{
    pc = 'PC-03'
    device_id = $pc03Mouse.id
    device_name = $pc03Mouse.name
    stable_key = $pc03Mouse.stable_key
    unplug_requested_at = $unplugAt
    harness_reply = $unplug
    armed_at = $arm5.armed.armedAt
})
Complete-Step -Detail 'PC-03 mouse disconnected through the agent harness control channel while the dashboard Alerts screen was armed.'

# ==========================================================================
# Step 6 - Verify the event reaches the server
# ==========================================================================
Start-Step 6 'Verify the event reaches the server'
$eventReached = Wait-Until -Seconds 20 -Condition {
    $events = Get-DbScalar "SELECT count(*) FROM device_events WHERE device_id = '$($pc03Mouse.id)' AND kind = 'device_disconnected' AND occurred_at >= '$unplugAt'::timestamptz"
    if ($events -ne '1') { return $false }
    $detail = Get-PcDetail -PcId $pc03.PcId
    $device = @($detail.devices) | Where-Object { $_.id -eq $pc03Mouse.id } | Select-Object -First 1
    return ($null -ne $device -and $device.present -eq $false)
}
Test-True $eventReached 'server stored device_disconnected for PC-03 mouse and marked it not present'

$eventObservedAt = Get-Utc
$eventRow = @(Get-DbRow "SELECT id || '|' || occurred_at::text || '|' || received_at::text FROM device_events WHERE device_id = '$($pc03Mouse.id)' AND kind = 'device_disconnected' AND occurred_at >= '$unplugAt'::timestamptz ORDER BY received_at DESC LIMIT 1")
$eventParts = if ($eventRow.Count -gt 0) { $eventRow[0] -split '\|' } else { @('', '', '') }
Test-True ($eventParts.Count -ge 3 -and $eventParts[0].Length -gt 0) 'the server event row has an id, occurred_at and received_at'
$pc03After = Get-PcDetail -PcId $pc03.PcId
$pc03MouseAfter = @($pc03After.devices) | Where-Object { $_.id -eq $pc03Mouse.id } | Select-Object -First 1
Test-True ($pc03MouseAfter.present -eq $false) 'GET /api/v1/pcs/{id} reports PC-03 mouse present=false'
$recentEvent = @($pc03After.events) | Where-Object { $_.kind -eq 'device_disconnected' -and $_.device_name -eq $pc03Mouse.name } | Select-Object -First 1
Test-True ($null -ne $recentEvent) 'PC-03 recent events include device_disconnected for the mouse'
$unplugLatencyMs = Get-MsBetween $unplugAt $eventObservedAt

Add-StepData ([ordered]@{
    unplug_requested_at = $unplugAt
    event_observed_at = $eventObservedAt
    latency_ms_to_observed = $unplugLatencyMs
    occurred_at = if ($eventParts.Count -ge 3) { $eventParts[1] } else { $null }
    received_at = if ($eventParts.Count -ge 3) { $eventParts[2] } else { $null }
    device_present = $pc03MouseAfter.present
    recent_event = $recentEvent
})
Complete-Step -Detail 'device_disconnected reached the server and the fleet API reports PC-03 mouse absent.'

# ==========================================================================
# Step 7 - Verify the dashboard alert appears in real time
# ==========================================================================
Start-Step 7 'Verify the dashboard alert appears in real time'
$waitAlert = Invoke-BrowserControl -Path '/wait-alert' -Method POST -TimeoutSec 110 -Body @{
    timeoutMs = 75000
    since = $arm5.armed.armedAt
    screenshot = "step07-alert-live-$Browser.png"
}
Test-True ($waitAlert.ok -eq $true) 'dashboard alert appeared on the Alerts screen without a manual refresh'
if ($waitAlert.ok -eq $true) {
    $found = $waitAlert.found
    Test-True ($found.markerAlive -eq $true) 'page marker survived: the alert arrived by live update, not a reload'
    Test-True ([int]$found.navEntries -eq 1) "navigation entry count stayed at 1 (remained $($found.navEntries))"
    Test-True ($found.text -match 'PC-03' -and $found.text -match 'Peripheral removed') 'live row names PC-03 and the Peripheral removed alert'
    $alertId = ($found.href -replace '^/alerts/', '')
    Test-True ($alertId.Length -gt 0) 'live row links to the alert detail page'
    $frameMatch = @($waitAlert.liveMessages | Where-Object { $_.type -eq 'alert.created' -and $_.alertId -eq $alertId } | Select-Object -First 1)
    Test-True ($frameMatch.Count -ge 1) 'the browser observed an alert.created WebSocket frame for this alert'
    $alertDetail = Get-AlertDetail -AlertId $alertId
    Test-True ($null -ne $alertDetail) 'GET /api/v1/alerts/{id} returns the alert'
    if ($alertDetail) {
        Test-True ($alertDetail.alert.state -eq 'open' -and $alertDetail.alert.kind -eq 'peripheral_removed') 'server alert is open and of kind peripheral_removed'
        Test-True ($alertDetail.alert.pc_name -eq 'PC-03') 'server alert names PC-03'
        Test-True ($null -ne $alertDetail.evidence -and $alertDetail.evidence.kind -eq 'device_disconnected') 'server alert links device_disconnected evidence'
    }
    $screenshot = $waitAlert.screenshot
    Test-True ($null -ne $screenshot -and (Test-Path -LiteralPath $screenshot.path) -and $screenshot.bytes -gt 1000) "live alert screenshot captured ($($screenshot.path))"
    $totalAlertLatency = Get-MsBetween $unplugAt $found.wallAt
    $alertRaiseLatency = if ($alertDetail) { Get-MsBetween $eventParts[1] $alertDetail.alert.created_at } else { $null }
    $livePushLatency = if ($alertDetail) { Get-MsBetween $alertDetail.alert.created_at $found.wallAt } else { $null }
    Add-StepData ([ordered]@{
        alert_id = $alertId
        found = $found
        ws_alert_created_frames = @($waitAlert.liveMessages | Where-Object { $_.type -eq 'alert.created' })
        alert = if ($alertDetail) { $alertDetail.alert } else { $null }
        evidence = if ($alertDetail) { $alertDetail.evidence } else { $null }
        unplug_requested_at = $unplugAt
        event_occurred_at = $eventParts[1]
        alert_created_at = if ($alertDetail) { $alertDetail.alert.created_at } else { $null }
        browser_row_seen_at = $found.wallAt
        total_unplug_to_dashboard_ms = $totalAlertLatency
        event_to_alert_ms = $alertRaiseLatency
        alert_to_dashboard_ms = $livePushLatency
        screenshot = $screenshot
        alert_rule_verification_secs = 20
        sweep_interval_secs = 15
    })
    $artefacts7 = @()
    if ($screenshot) { $artefacts7 += $screenshot.path }
    Complete-Step -Detail 'Alert raised after the 20 s verification window and pushed over WebSocket to the open Alerts screen without reload.' -Artefacts $artefacts7
} else {
    Add-StepData ([ordered]@{ browser_error = $waitAlert.bodyExcerpt; watch = $waitAlert.watch })
    Complete-Step -Detail "Dashboard did not show the alert within the timeout: $($waitAlert.error)"
}

# ==========================================================================
# Step 8 - Acknowledge the alert
# ==========================================================================
Start-Step 8 'Acknowledge the alert'
$alertId8 = $null
if ($waitAlert.ok -eq $true) { $alertId8 = $waitAlert.found.href -replace '^/alerts/', '' }
$ackReason = 'Acknowledged during Stage 14 acceptance run'
$ackResponse = $null
if ($alertId8) {
    $ackResponse = Invoke-BrowserControl -Path '/acknowledge' -Method POST -TimeoutSec 60 -Body @{
        reason = $ackReason
        screenshot = "step08-acknowledged-$Browser.png"
    }
    Test-True ($ackResponse.ok -eq $true) 'dashboard acknowledged the alert through the alert detail dialog'
    if ($ackResponse.ok -eq $true) {
        Test-True ($ackResponse.before.state -eq 'open') 'alert detail showed state open before acknowledgement'
        Test-True ($ackResponse.after.state -eq 'acknowledged') 'alert detail shows state acknowledged after acknowledgement'
        Test-True ($ackResponse.alertId -eq $alertId8) 'acknowledged the same alert that arrived live'
        $shot8 = $ackResponse.screenshot
        Test-True ($null -ne $shot8 -and (Test-Path -LiteralPath $shot8.path) -and $shot8.bytes -gt 1000) "acknowledged alert screenshot captured ($($shot8.path))"
        $serverAfterAck = Get-AlertDetail -AlertId $alertId8
        Test-True ($serverAfterAck.alert.state -eq 'acknowledged') 'server alert state is acknowledged'
        $userTransition = @($serverAfterAck.transitions | Where-Object { $_.to -eq 'acknowledged' -and $_.actor_kind -eq 'user' } | Select-Object -First 1)
        Test-True ($userTransition.Count -eq 1 -and $userTransition[0].reason -eq $ackReason) 'server transition history records the operator reason'
        $ackedBy = Get-DbScalar "SELECT count(*) FROM alerts WHERE id = '$alertId8' AND state = 'acknowledged' AND acknowledged_by IS NOT NULL"
        Test-True ($ackedBy -eq '1') 'database records the acknowledging operator on the alert'
        Add-StepData ([ordered]@{
            alert_id = $alertId8
            reason = $ackReason
            before = $ackResponse.before
            detail_before = $ackResponse.detailBefore
            after = $ackResponse.after
            transitions = $serverAfterAck.transitions
            screenshot = $shot8
        })
        $artefacts8 = @()
        if ($shot8) { $artefacts8 += $shot8.path }
        Complete-Step -Detail 'Operator acknowledged the alert from the dashboard detail dialog; state and reason recorded on the server.' -Artefacts $artefacts8
    } else {
        Complete-Step -Detail 'Dashboard acknowledgement did not confirm.'
    }
} else {
    Test-True $false 'cannot acknowledge because step 7 produced no alert id'
    Complete-Step -Detail 'Blocked by step 7.'
}

# ==========================================================================
# Step 9 - Confirm it appears in history
# ==========================================================================
Start-Step 9 'Confirm it appears in history'
$historyResponse = $null
if ($alertId8) {
    $historyResponse = Invoke-BrowserControl -Path '/capture' -Method POST -TimeoutSec 30 -Body @{
        filename = "step09-history-$Browser.png"
        scrollText = 'History'
    }
    Test-True ($historyResponse.ok -eq $true) 'dashboard History section captured'
    $shot9 = $historyResponse.screenshot
    Test-True ($null -ne $shot9 -and (Test-Path -LiteralPath $shot9.path) -and $shot9.bytes -gt 1000) "alert history screenshot captured ($($shot9.path))"

    $detail9 = Get-AlertDetail -AlertId $alertId8
    $historyEntry = @($detail9.transitions | Where-Object { $_.from -eq 'open' -and $_.to -eq 'acknowledged' } | Select-Object -First 1)
    Test-True ($historyEntry.Count -eq 1) 'alert detail history contains an open -> acknowledged transition'
    if ($historyEntry.Count -eq 1) {
        Test-True ($historyEntry[0].actor_kind -eq 'user' -and $historyEntry[0].reason -eq $ackReason) 'history transition names the operator and reason'
        Test-True ($null -ne $historyEntry[0].created_at) 'history transition has a timestamp'
    }
    $browserHistory = @($ackResponse.after.history)
    $browserHistoryMatch = @($browserHistory | Where-Object { $_ -match 'open' -and $_ -match 'acknowledged' })
    Test-True ($browserHistoryMatch.Count -ge 1) 'browser DOM history list shows open -> acknowledged'
    $historyList = Invoke-Api -Path "/api/v1/alerts?state=acknowledged&limit=200"
    $listed = @($historyList.Json.alerts | Where-Object { $_.id -eq $alertId8 })
    Test-True ($historyList.Status -eq 200 -and $listed.Count -eq 1) 'the acknowledged alert remains listed in the alert history query'
    $dbTransition = Get-DbScalar "SELECT count(*) FROM alert_transitions WHERE alert_id = '$alertId8' AND from_state = 'open' AND to_state = 'acknowledged' AND reason = '$ackReason'"
    Test-True ($dbTransition -eq '1') 'the transition is persisted in alert_transitions'

    Add-StepData ([ordered]@{
        alert_id = $alertId8
        transitions = $detail9.transitions
        browser_history = $browserHistory
        acknowledged_list_total = $historyList.Json.total
        screenshot = $shot9
    })
    $artefacts9 = @()
    if ($shot9) { $artefacts9 += $shot9.path }
    Complete-Step -Detail 'Acknowledged alert and operator reason appear in the dashboard History card and alert transition history.' -Artefacts $artefacts9
} else {
    Test-True $false 'cannot verify history because no alert was acknowledged'
    Complete-Step -Detail 'Blocked by step 8.'
}

# ==========================================================================
# Step 10 - Reconnect the mouse; verify state recovery
# ==========================================================================
Start-Step 10 'Reconnect the mouse; verify state recovery'
$plugAt = Get-Utc
$plug = Send-Harness -ControlPort $pc03.ControlPort -Command 'plug mouse'
Test-True ($plug.ok -eq $true -and $plug.action -eq 'plug') 'harness confirmed reconnect of the mouse on PC-03'
Test-True ($plug.stable_key -eq "serial:$($pc03.SerialPrefix)-MOUSE") "reconnect target is PC-03 mouse ($($plug.stable_key))"

$recovered = Wait-Until -Seconds 20 -Condition {
    $detail = Get-PcDetail -PcId $pc03.PcId
    $device = @($detail.devices) | Where-Object { $_.id -eq $pc03Mouse.id } | Select-Object -First 1
    if ($null -eq $device -or $device.present -ne $true) { return $false }
    if (-not $alertId8) { return $false }
    $alert = Get-AlertDetail -AlertId $alertId8
    return ($null -ne $alert -and $alert.alert.state -eq 'resolved')
}
Test-True $recovered 'server marked PC-03 mouse present again and auto-resolved its removal alert'
$recoveredAt = Get-Utc

if ($alertId8) {
    $waitResolved = Invoke-BrowserControl -Path '/wait-resolved' -Method POST -TimeoutSec 40 -Body @{
        alertId = $alertId8
        timeoutMs = 25000
        screenshot = "step10-alert-resolved-$Browser.png"
    }
    Test-True ($waitResolved.ok -eq $true) 'dashboard alert detail updated to resolved without reload'
    if ($waitResolved.ok -eq $true) {
        Test-True ($waitResolved.resolved.state -eq 'resolved') 'dashboard shows state resolved after reconnect'
        $resolvedHistory = @($waitResolved.resolved.history | Where-Object { $_ -match 'acknowledged' -and $_ -match 'resolved' })
        Test-True ($resolvedHistory.Count -ge 1) 'dashboard history shows acknowledged -> resolved'
        Test-True ($null -ne $waitResolved.screenshot -and (Test-Path -LiteralPath $waitResolved.screenshot.path)) 'resolved alert screenshot captured'
    }
    $detail10 = Get-AlertDetail -AlertId $alertId8
    $resolveTransition = @($detail10.transitions | Where-Object { $_.to -eq 'resolved' } | Select-Object -First 1)
    Test-True ($resolveTransition.Count -eq 1 -and $resolveTransition[0].actor_kind -eq 'system') 'server history records the automatic system resolution'
}

$verifyPc10 = Invoke-BrowserControl -Path '/verify-pc' -Method POST -TimeoutSec 40 -Body @{
    pc = 'PC-03'
    pcId = $pc03.PcId
    deviceName = $pc03Mouse.name
    screenshot = "step10-pc-recovered-$Browser.png"
}
Test-True ($verifyPc10.ok -eq $true) 'dashboard PC-03 peripherals screen shows the mouse present after reconnect'
if ($verifyPc10.deviceRow) {
    Test-True ($verifyPc10.deviceRow.present -eq $true) "PC-03 mouse row reads present ($($verifyPc10.deviceRow.text))"
}
Test-True ($null -ne $verifyPc10.screenshot -and (Test-Path -LiteralPath $verifyPc10.screenshot.path)) 'PC-03 recovery screenshot captured'

Add-StepData ([ordered]@{
    pc = 'PC-03'
    device_id = $pc03Mouse.id
    reconnect_requested_at = $plugAt
    recovered_observed_at = $recoveredAt
    alert_id = $alertId8
    alert_after = if ($alertId8) { (Get-AlertDetail -AlertId $alertId8).alert } else { $null }
    transitions = if ($alertId8) { (Get-AlertDetail -AlertId $alertId8).transitions } else { $null }
    browser_resolved = if ($alertId8) { $waitResolved } else { $null }
    pc_detail_check = $verifyPc10
})
$artefacts10 = @()
if ($alertId8 -and $waitResolved -and $waitResolved.screenshot) { $artefacts10 += $waitResolved.screenshot.path }
if ($verifyPc10 -and $verifyPc10.screenshot) { $artefacts10 += $verifyPc10.screenshot.path }
Complete-Step -Detail 'PC-03 mouse reattached; the device returned to present and the alert auto-resolved with history updated.' -Artefacts $artefacts10

# ==========================================================================
# Step 11 - Stop an agent; verify offline detection
# ==========================================================================
Start-Step 11 'Stop an agent; verify offline detection'
$pc05 = Find-Agent -Name 'PC-05'
$arm11 = Invoke-BrowserControl -Path '/arm' -Method POST -Body @{
    pc = 'PC-05'
    title = 'PC offline'
    timeoutMs = 70000
}
Test-True ($arm11.ok -eq $true) 'dashboard Alerts screen armed for the PC-05 offline alert'

$stopAgentAt = Get-Utc
$shutdownReply = Send-Harness -ControlPort $pc05.ControlPort -Command 'shutdown'
Test-True ($shutdownReply.ok -eq $true -and $shutdownReply.action -eq 'shutdown') 'PC-05 harness accepted graceful shutdown'
$agentExited = Wait-ProcessExit -Process $pc05.Process -Seconds 15
Test-True $agentExited 'PC-05 agent process exited'

$offlineDetected = Wait-Until -Seconds 70 -Condition {
    $pc = Get-PcByName -Name 'PC-05'
    if ($null -eq $pc -or $pc.status -ne 'offline') { return $false }
    $alertsResponse = Invoke-Api -Path "/api/v1/alerts?pc_id=$($pc05.PcId)&kind=pc_offline&limit=20"
    if ($alertsResponse.Status -ne 200 -or $null -eq $alertsResponse.Json) { return $false }
    $offlineAlerts = @($alertsResponse.Json.alerts | Where-Object { $_.kind -eq 'pc_offline' -and $_.state -ne 'resolved' })
    return ($offlineAlerts.Count -ge 1)
}
Test-True $offlineDetected 'PC-05 was marked offline and a pc_offline alert was raised by the maintenance sweep'
$offlineObservedAt = Get-Utc

$offlineAlertsResponse = Invoke-Api -Path "/api/v1/alerts?pc_id=$($pc05.PcId)&kind=pc_offline&limit=20"
$offlineAlert = @($offlineAlertsResponse.Json.alerts | Where-Object { $_.kind -eq 'pc_offline' } | Select-Object -First 1)
Test-True ($offlineAlert.Count -eq 1) 'the pc_offline alert is listed by the API'
$offlineAlertId = if ($offlineAlert.Count -eq 1) { $offlineAlert[0].id } else { $null }
if ($offlineAlertId) {
    Test-True ($offlineAlert[0].pc_name -eq 'PC-05' -and $offlineAlert[0].state -eq 'open') 'the offline alert names PC-05 and is open'
    $offlineDetail = Get-AlertDetail -AlertId $offlineAlertId
    Test-True ($null -ne $offlineDetail -and $offlineDetail.alert.detail -match 'No heartbeat from PC-05 for 10 seconds') 'offline alert detail records the configured 10 s threshold'
}
$otherOnline = @(Get-Fleet | Where-Object { $_.name -in @('PC-01', 'PC-02', 'PC-03', 'PC-04') -and $_.status -eq 'online' }).Count
Test-True ($otherOnline -eq 4) "the four running agents remain online ($otherOnline of 4)"

$offlineWait = $null
if ($offlineAlertId) {
    $offlineWait = Invoke-BrowserControl -Path '/wait-alert' -Method POST -TimeoutSec 60 -Body @{
        timeoutMs = 30000
        since = $arm11.armed.armedAt
        screenshot = "step11-offline-alert-$Browser.png"
    }
    Test-True ($offlineWait.ok -eq $true) 'dashboard showed the PC-05 offline alert in real time'
    if ($offlineWait.ok -eq $true) {
        Test-True ($offlineWait.found.markerAlive -eq $true) 'offline alert arrived without a page reload'
        $offlineFrame = @($offlineWait.liveMessages | Where-Object { $_.type -eq 'alert.created' -and $_.alertId -eq $offlineAlertId })
        Test-True ($offlineFrame.Count -ge 1) 'the browser observed an alert.created frame for the offline alert'
    }
}
$dbOffline = Get-DbScalar "SELECT status || '|' || (last_seen_at < now() - interval '10 seconds')::text FROM pcs WHERE id = '$($pc05.PcId)'"
Test-True ($dbOffline -eq 'offline|true') "database records PC-05 offline with a stale heartbeat ($dbOffline)"

Add-StepData ([ordered]@{
    pc = 'PC-05'
    agent_pid = $pc05.Process.Id
    stopped_at = $stopAgentAt
    offline_observed_at = $offlineObservedAt
    detection_time_ms = Get-MsBetween $stopAgentAt $offlineObservedAt
    offline_threshold_secs = 10
    sweep_interval_secs = 15
    alert = if ($offlineAlertId) { (Get-AlertDetail -AlertId $offlineAlertId).alert } else { $null }
    alert_id = $offlineAlertId
    browser = $offlineWait
    other_pcs_online = $otherOnline
    db_check = $dbOffline
})
$artefacts11 = @()
if ($offlineWait -and $offlineWait.screenshot) { $artefacts11 += $offlineWait.screenshot.path }
Complete-Step -Detail 'PC-05 agent stopped gracefully; after the 10 s heartbeat threshold and a 15 s sweep the PC is offline with a live pc_offline alert.' -Artefacts $artefacts11

# ==========================================================================
# Step 12 - Restart the server; verify recovery
# ==========================================================================
Start-Step 12 'Restart the server; verify recovery'
$pc01Before = Get-PcByName -Name 'PC-01'
$pc01LastSeenBefore = $pc01Before.last_seen_at
$serverStopAt = Get-Utc
Stop-KridaServer
Test-True (Wait-ForPortClosed -Seconds 10) 'server stopped before restart'
Test-True (-not (Wait-Health -Seconds 2)) 'health endpoint is unavailable while the server is stopped'

$restart1At = Get-Utc
$server = Start-KridaServer -Tag 'restart1'
Test-True ($null -ne $server) 'server restarted on the same database and PKI'
$restart1ReadyAt = Get-Utc
Test-True (Wait-Health -Seconds 20) 'restarted server answers /healthz 200'

$recoveredAgents = Wait-Until -Seconds 45 -Condition {
    foreach ($agent in $script:agents) {
        if ($agent.PcName -eq 'PC-05') { continue }
        $state = Get-HarnessState -Agent $agent
        if ($state.link_state -ne 'online') { return $false }
    }
    $pc = Get-PcByName -Name 'PC-01'
    if ($null -eq $pc -or $pc.status -ne 'online') { return $false }
    if ($null -eq $pc.last_seen_at -or $pc.last_seen_at -eq $pc01LastSeenBefore) { return $false }
    $detail = Get-PcDetail -PcId $pc.id
    $present = @($detail.devices | Where-Object { $_.present -eq $true }).Count
    return ($present -eq 3)
}
Test-True $recoveredAgents 'the four running agents reconnected, PC-01 heartbeat advanced and its three devices are present'
$recoveryObservedAt = Get-Utc

$fleetAfterRestart = @(Get-Fleet)
Test-True ($fleetAfterRestart.Count -eq 5) 'the fleet still has exactly five PCs (no duplicates on restart)'
$onlineCount = @($fleetAfterRestart | Where-Object { $_.status -eq 'online' }).Count
Test-True ($onlineCount -eq 4) "four running PCs are online after restart ($onlineCount of 4)"
$pc05AfterRestart = $fleetAfterRestart | Where-Object { $_.name -eq 'PC-05' } | Select-Object -First 1
Test-True ($null -ne $pc05AfterRestart -and $pc05AfterRestart.status -eq 'offline') 'PC-05 remains offline after the server restart'

if ($offlineAlertId) {
    $offlineStill = Get-AlertDetail -AlertId $offlineAlertId
    Test-True ($null -ne $offlineStill -and $offlineStill.alert.state -eq 'open') 'the existing pc_offline alert survived the restart'
}

$waitLive = Invoke-BrowserControl -Path '/wait-live' -Method POST -TimeoutSec 110 -Body @{
    timeoutMs = 90000
    since = $serverStopAt
    screenshot = "step12-dashboard-reconnected-$Browser.png"
}
Test-True ($waitLive.ok -eq $true -and $waitLive.badge -eq 'Live') 'dashboard live channel reconnected after the server restart'
Test-True ($waitLive.fresh -eq $true) 'a fresh WebSocket connection was established after the restart timestamp'
$sessionCheck = Invoke-BrowserControl -Path '/verify-session' -Method POST -TimeoutSec 20 -Body @{}
Test-True ($sessionCheck.ok -eq $true -and $sessionCheck.session.status -eq '200') 'the browser operator session remains valid after the restart'

$pc01AfterRestart = Get-PcDetail -PcId $pc01Before.id
$pc01MouseAfterRestart = @($pc01AfterRestart.devices) | Where-Object { $_.category -eq 'mouse' } | Select-Object -First 1
$verifyPc12 = Invoke-BrowserControl -Path '/verify-pc' -Method POST -TimeoutSec 40 -Body @{
    pc = 'PC-01'
    pcId = $pc01Before.id
    deviceName = $pc01MouseAfterRestart.name
    screenshot = "step12-pc-recovered-$Browser.png"
}
Test-True ($verifyPc12.ok -eq $true) 'dashboard PC-01 peripherals screen shows the mouse present after restart'
Test-True ([string]$verifyPc12.registeredText -match 'PC-01 Mouse') 'dashboard PC-01 screen still lists the registered assets after restart'

Add-StepData ([ordered]@{
    server_stopped_at = $serverStopAt
    server_restarted_at = $restart1At
    health_ready_at = $restart1ReadyAt
    recovery_observed_at = $recoveryObservedAt
    recovery_time_ms = Get-MsBetween $restart1ReadyAt $recoveryObservedAt
    pc01_last_seen_before = $pc01LastSeenBefore
    pc01_last_seen_after = (Get-PcByName -Name 'PC-01').last_seen_at
    fleet = $fleetAfterRestart
    browser_wait_live = $waitLive
    browser_session = $sessionCheck
    browser_pc_check = $verifyPc12
})
$artefacts12 = @()
if ($waitLive -and $waitLive.screenshot) { $artefacts12 += $waitLive.screenshot.path }
if ($verifyPc12 -and $verifyPc12.screenshot) { $artefacts12 += $verifyPc12.screenshot.path }
Complete-Step -Detail 'Server restarted on the same database; four agents reconnected, PC-05 stayed offline and the dashboard live channel re-established.' -Artefacts $artefacts12

# ==========================================================================
# Step 13 - Stop the server, generate events, restart; verify queued delivery
# ==========================================================================
Start-Step 13 'Stop the server, generate events, restart; verify queued delivery'
$queueTargets = @(
    [pscustomobject]@{ Pc = 'PC-01'; Device = 'mouse'; Category = 'mouse' },
    [pscustomobject]@{ Pc = 'PC-02'; Device = 'headset'; Category = 'headset' },
    [pscustomobject]@{ Pc = 'PC-04'; Device = 'keyboard'; Category = 'keyboard' }
)
$resolvedTargets = @()
foreach ($target in $queueTargets) {
    $agent = Find-Agent -Name $target.Pc
    $detail = Get-PcDetail -PcId $agent.PcId
    $device = @($detail.devices) | Where-Object { $_.category -eq $target.Category } | Select-Object -First 1
    $resolved = $null -ne $device -and -not [string]::IsNullOrEmpty($device.id)
    Test-True $resolved "$($target.Pc) $($target.Device) device resolved before the outage ($($device.id))"
    $resolvedTargets += [pscustomobject]@{
        Pc = $target.Pc
        Device = $target.Device
        Category = $target.Category
        PcId = $agent.PcId
        DeviceId = if ($resolved) { $device.id } else { '' }
        DeviceName = if ($resolved) { $device.name } else { '' }
    }
}
$queueTargets = $resolvedTargets

$downAt = Get-Utc
Stop-KridaServer
Test-True (Wait-ForPortClosed -Seconds 10) 'server stopped for the queued-delivery phase'

$queueEvidence = @()
foreach ($target in $queueTargets) {
    $agent = Find-Agent -Name $target.Pc
    $device = [pscustomobject]@{ id = $target.DeviceId; name = $target.DeviceName }
    $before = Get-HarnessState -Agent $agent
    $unplugOffline = Send-Harness -ControlPort $agent.ControlPort -Command "unplug $($target.Device)"
    Test-True ($unplugOffline.ok -eq $true) "generated offline unplug of $($target.Pc) $($target.Device)"
    $queuedOne = Wait-Until -Seconds 10 -Condition {
        $s = Get-HarnessState -Agent $agent
        return ([int]$s.outbox_depth -ge 1)
    }
    Test-True $queuedOne "$($target.Pc) queued the disconnect event in its outbox while the server was down"
    Start-Sleep -Milliseconds 700
    $plugOffline = Send-Harness -ControlPort $agent.ControlPort -Command "plug $($target.Device)"
    Test-True ($plugOffline.ok -eq $true) "generated offline reconnect of $($target.Pc) $($target.Device)"
    $queuedTwo = Wait-Until -Seconds 10 -Condition {
        $s = Get-HarnessState -Agent $agent
        return ([int]$s.outbox_depth -ge 2)
    }
    Test-True $queuedTwo "$($target.Pc) queued the reconnect event in its outbox while the server was down"
    $afterGen = Get-HarnessState -Agent $agent
    $queueEvidence += [ordered]@{
        pc = $target.Pc
        device = $target.Device
        device_id = $device.id
        unplug_reply = $unplugOffline
        plug_reply = $plugOffline
        outbox_depth_after_generation = $afterGen.outbox_depth
        events_delivered_before = $before.events_delivered
        state_after_generation = $afterGen
    }
}
$queuedAt = Get-Utc
$totalQueued = 0
foreach ($item in $queueEvidence) { $totalQueued += [int]$item.outbox_depth_after_generation }
Test-True ($totalQueued -ge 6) "at least six events are queued across three agents ($totalQueued queued)"
Test-True ((Get-DbScalar "SELECT count(*) FROM device_events WHERE received_at > '$downAt'::timestamptz") -eq '0') 'no events reached the database while the server was down'

$restart2At = Get-Utc
$server = Start-KridaServer -Tag 'restart2'
Test-True ($null -ne $server) 'server restarted for queued delivery'
$restart2ReadyAt = Get-Utc
Test-True (Wait-Health -Seconds 20) 'restarted server answers /healthz 200'

$drainedResults = @()
$allDrained = $true
foreach ($item in $queueEvidence) {
    $agent = Find-Agent -Name $item.pc
    $drained = Wait-Until -Seconds 60 -Condition {
        $s = Get-HarnessState -Agent $agent
        return ($s.link_state -eq 'online' -and [int]$s.outbox_depth -eq 0)
    }
    if (-not $drained) { $allDrained = $false }
    Test-True $drained "$($item.pc) reconnected and drained its outbox completely"
    $afterDrain = Get-HarnessState -Agent $agent
    $deliveredDelta = [int]$afterDrain.events_delivered - [int]$item.events_delivered_before
    Test-True ($deliveredDelta -ge 2) "$($item.pc) reported at least two queued events delivered (delta $deliveredDelta)"
    $disconnectRows = @(Get-DbRow "SELECT id || '|' || occurred_at::text || '|' || received_at::text FROM device_events WHERE device_id = '$($item.device_id)' AND kind = 'device_disconnected' AND occurred_at >= '$downAt'::timestamptz AND received_at >= '$restart2At'::timestamptz")
    $connectRows = @(Get-DbRow "SELECT id || '|' || occurred_at::text || '|' || received_at::text FROM device_events WHERE device_id = '$($item.device_id)' AND kind = 'device_connected' AND occurred_at >= '$downAt'::timestamptz AND received_at >= '$restart2At'::timestamptz")
    $discOk = (@($disconnectRows | Where-Object { $_ -and $_.Length -gt 0 }).Count -eq 1)
    $connOk = (@($connectRows | Where-Object { $_ -and $_.Length -gt 0 }).Count -eq 1)
    Test-True $discOk "$($item.pc) $($item.device) has exactly one stored device_disconnected delivered after restart"
    Test-True $connOk "$($item.pc) $($item.device) has exactly one stored device_connected delivered after restart"
    $drainedResults += [ordered]@{
        pc = $item.pc
        device = $item.device
        device_id = $item.device_id
        outbox_before = $item.outbox_depth_after_generation
        outbox_after = $afterDrain.outbox_depth
        link_state_after = $afterDrain.link_state
        events_delivered_before = $item.events_delivered_before
        events_delivered_after = $afterDrain.events_delivered
        delivered_delta = $deliveredDelta
        disconnect_rows = @($disconnectRows | Where-Object { $_ })
        connect_rows = @($connectRows | Where-Object { $_ })
    }
}
$allDrainedAt = Get-Utc
Test-True $allDrained 'all three agents drained their outbox after the server came back'

$windowRows = @(Get-DbRow "SELECT id || '|' || kind || '|' || received_at::text FROM device_events WHERE occurred_at >= '$downAt'::timestamptz AND occurred_at <= '$queuedAt'::timestamptz")
$windowCount = @($windowRows | Where-Object { $_ -and $_.Length -gt 0 }).Count
Test-True ($windowCount -ge 6) "the offline event window produced at least six delivered rows ($windowCount)"
$duplicateIds = Get-DbScalar "SELECT count(*) - count(DISTINCT id) FROM device_events WHERE occurred_at >= '$downAt'::timestamptz"
Test-True ($duplicateIds -eq '0') 'no duplicate event ids were stored (exactly-once ingestion)'
$fleetAfterDrain = @(Get-Fleet)
$online13 = @($fleetAfterDrain | Where-Object { $_.status -eq 'online' }).Count
if ($online13 -ne 4) {
    # PC-03 was not part of the offline queue targets, so its server-side status catches up on
    # its next 5 s heartbeat after the restart. Wait for that heartbeat rather than reading the
    # fleet before the agent has reported in.
    $allOnline = Wait-Until -Seconds 20 -Condition {
        $fleetNow = @(Get-Fleet)
        return (@($fleetNow | Where-Object { $_.status -eq 'online' }).Count -eq 4)
    }
    $fleetAfterDrain = @(Get-Fleet)
    $online13 = @($fleetAfterDrain | Where-Object { $_.status -eq 'online' }).Count
    Test-True $allOnline "all four running PCs reported a post-restart heartbeat within 20 s"
}
$fleet13 = $fleetAfterDrain
$onlineObservedAt = Get-Utc
Test-True ($online13 -eq 4) "four PCs are online after the final restart ($online13 of 4)"

Add-StepData ([ordered]@{
    server_stopped_at = $downAt
    events_generated_by = $queuedAt
    queued_total_depth = $totalQueued
    server_restarted_at = $restart2At
    health_ready_at = $restart2ReadyAt
    drained_at = $allDrainedAt
    drain_time_ms = Get-MsBetween $restart2ReadyAt $allDrainedAt
    online_observed_at = $onlineObservedAt
    targets = $queueEvidence
    drained = $drainedResults
    offline_window_rows = @($windowRows | Where-Object { $_ })
    duplicate_ids = [int]$duplicateIds
})
Complete-Step -Detail 'While the server was down three agents queued disconnect+reconnect events; after restart every outbox drained and each event was stored exactly once.'

# ==========================================================================
# Carry-over checks (honest status, never claimed as passed without evidence)
# ==========================================================================
$firefoxPaths = @(
    'C:\Program Files\Mozilla Firefox\firefox.exe',
    'C:\Program Files (x86)\Mozilla Firefox\firefox.exe'
)
$firefoxFound = @($firefoxPaths | Where-Object { Test-Path -LiteralPath $_ })
$webkitFound = [bool](Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA 'ms-playwright') -Filter '*webkit*' -ErrorAction SilentlyContinue)
$nvdaPaths = @(
    'C:\Program Files (x86)\NVDA\nvda.exe',
    'C:\Program Files\NVDA\nvda.exe'
)
$nvdaFound = @($nvdaPaths | Where-Object { Test-Path -LiteralPath $_ })

if ($firefoxFound.Count -eq 0) {
    Add-Outcome 'carry-over-browser-firefox' 'Cross-browser pass: Firefox' 'Not tested' 'Firefox is not installed on this host; no claim is made for Firefox.' ([ordered]@{ executable_candidates = $firefoxPaths; found = @() })
} else {
    Add-Outcome 'carry-over-browser-firefox' 'Cross-browser pass: Firefox' 'Not tested' "Firefox found at $($firefoxFound[0]) but no automated acceptance run was performed in it during this run." ([ordered]@{ found = $firefoxFound })
}
if (-not $webkitFound) {
    Add-Outcome 'carry-over-browser-webkit' 'Cross-browser pass: WebKit' 'Not tested' 'No Playwright WebKit browser bundle is installed on this host; no claim is made for WebKit.' ([ordered]@{ ms_playwright_dir = (Join-Path $env:LOCALAPPDATA 'ms-playwright'); found = $false })
} else {
    Add-Outcome 'carry-over-browser-webkit' 'Cross-browser pass: WebKit' 'Not tested' 'A WebKit bundle directory exists but no automated acceptance run was performed in it during this run.' ([ordered]@{ found = $true })
}
if ($nvdaFound.Count -eq 0) {
    Add-Outcome 'carry-over-screen-reader' 'Assistive technology pass: NVDA' 'Not tested' 'NVDA is not installed on this host; the dashboard was not exercised with a real screen reader.' ([ordered]@{ executable_candidates = $nvdaPaths; found = @() })
} else {
    Add-Outcome 'carry-over-screen-reader' 'Assistive technology pass: NVDA' 'Not tested' "NVDA found at $($nvdaFound[0]) but no assisted pass was performed during this run." ([ordered]@{ found = $nvdaFound })
}
Add-Outcome 'carry-over-mobile-talkback' 'Assistive technology pass: TalkBack' 'Not tested' 'No Android device or emulator was attached for a TalkBack pass.' ([ordered]@{})
Add-Outcome 'carry-over-real-lan' 'Real-LAN transport measurement' 'Not tested' 'The acceptance run is single-host loopback (localhost); no second physical machine or venue LAN was available, so no real-LAN latency/throughput claim is made.' ([ordered]@{ transport = 'single-host TLS loopback'; base_url = $script:baseUrl })
Add-Outcome 'carry-over-idle-hour' 'One-hour idle CPU run' 'Not tested' 'The one-hour idle CPU measurement is a separate long-running measurement and was not executed inside this acceptance run.' ([ordered]@{ previous_measurement = 'Stage 12: 0.52 percent over 808.5 s (not one hour)' })

# Final browser evidence copy for convenience.
try {
    $browserEvidenceSource = Join-Path $WorkDir 'browser-work\browser-evidence.json'
    if (Test-Path -LiteralPath $browserEvidenceSource) {
        Copy-Item -LiteralPath $browserEvidenceSource -Destination (Join-Path $WorkDir 'browser-evidence.json') -Force
    }
} catch { }

# ==========================================================================
# Teardown and result
# ==========================================================================
Cleanup-All
foreach ($name in @('KRIDA_DATABASE_URL', 'KRIDA_BOOTSTRAP_EMAIL', 'KRIDA_BOOTSTRAP_PASSWORD', 'KRIDA_TLS_CERT', 'KRIDA_TLS_KEY', 'KRIDA_BIND', 'KRIDA_HEARTBEAT_SECS', 'KRIDA_OFFLINE_AFTER_SECS', 'KRIDA_WEB_DIR', 'KRIDA_TLS_NAMES', 'KRIDA_E2E_PASSWORD')) {
    Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}

$finalStatus = 'passed'
if ($script:failures.Count -gt 0 -or $script:trapError) { $finalStatus = 'failed' }
Write-Report ''
Write-Report "checks passed: $($script:passes)"
Write-Report "checks failed: $($script:failures.Count)"
foreach ($failure in $script:failures) { Write-Report "  failed: $failure" }
Write-Evidence

$summary = [ordered]@{
    status = $finalStatus
    started_at = $script:runStartedAt
    finished_at = (Get-Utc)
    checks_passed = $script:passes
    checks_failed = $script:failures.Count
    failures = @($script:failures)
    work_dir = $WorkDir
    evidence = (Join-Path $WorkDir 'acceptance-evidence.json')
    screenshots_dir = (Join-Path $WorkDir 'screenshots')
}
Write-Utf8 (Join-Path $WorkDir 'acceptance-summary.json') ($summary | ConvertTo-Json -Depth 8)

if ($finalStatus -eq 'passed') {
    Write-Report 'RESULT: Stage 14 acceptance passed'
    exit 0
}
Write-Report 'RESULT: Stage 14 acceptance failed'
exit 1
