#requires -Version 5.1
<#
.SYNOPSIS
    End-to-end verification of the secure agent transport (Stage 05).

.DESCRIPTION
    Runs the real server and the real agent against a scratch database and a
    freshly generated venue PKI, and checks the properties that only exist when
    both halves meet:

      1. Provisioning: a token enrols a PC, the credential is sealed to disk and
         the agent reports a heartbeat and its queued events.
      2. Token hygiene: a used token and an expired token are both refused.
      3. Rotation: an aged credential is replaced, the file on disk changes, and
         a copy of the old credential stops authenticating.
      4. Offline drain: events accumulated while the server is down are delivered
         exactly once when it returns.
      5. Revocation: a revoked PC is refused, the agent reports the condition and
         stops retrying.
      6. Pinning: a certificate from an unrelated CA is rejected at the
         handshake, so no credential is ever issued over it.

    Nothing here is mocked. The server is the release binary on a TLS listener,
    the agent is the release binary in console mode, and the proof for the drain
    is the row count in PostgreSQL.

    The script owns a scratch database (`krida_s5_smoke` by default) and drops it
    at the start of every run. It never touches the development database.

.PARAMETER WorkDir
    Scratch directory. Recreated on every run.

.PARAMETER Port
    Loopback port for the TLS listener.

.PARAMETER Container
    PostgreSQL container from deploy/dev/docker-compose.yml.

.PARAMETER Database
    Scratch database name. Dropped and recreated by this script.
#>
param(
    [string]$WorkDir = (Join-Path $env:TEMP 'krida-agent-transport'),
    [int]$Port = 8444,
    [string]$Container = 'krida-postgres-dev',
    [string]$Database = 'krida_s5_smoke'
)

$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$ServerExe = Join-Path $repo 'target\release\krida-server.exe'
$AgentExe = Join-Path $repo 'target\release\krida-agent.exe'
$BootstrapExe = Join-Path $repo 'target\release\krida-bootstrap.exe'

$script:failures = @()
$script:passes = 0
$script:agentStarts = 0
$script:baseUrl = "https://localhost:$Port"
$script:caCert = Join-Path $WorkDir 'pki\venue-ca.pem'
$script:jar = Join-Path $WorkDir 'cookies.txt'
$script:bodyPath = Join-Path $WorkDir 'body.json'
$script:requestPath = Join-Path $WorkDir 'request.json'
$script:logMarks = @{}

function Write-Report {
    param([string]$Message)
    Write-Host $Message
    Add-Content -LiteralPath (Join-Path $WorkDir 'report.txt') -Value $Message -Encoding ASCII
}

function Test-True {
    param([bool]$Condition, [string]$Message)
    if ($Condition) {
        $script:passes++
        Write-Report "PASS  $Message"
    } else {
        $script:failures += $Message
        Write-Report "FAIL  $Message"
    }
}

function Wait-Until {
    param([scriptblock]$Condition, [int]$Seconds = 30)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 400
    }
    return $false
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
    # The session cookie appears in the sign-in response, so only a call that can
    # produce one writes the jar. An anonymous call must never rewrite it: a
    # registration request would otherwise wipe the operator's session.
    if (-not $Anonymous) { $arguments += @('-b', $script:jar) }
    if ($Persist -or -not $Anonymous) { $arguments += @('-c', $script:jar) }
    if ($null -ne $Body) {
        $json = if ($Body -is [string]) { $Body } else { $Body | ConvertTo-Json -Depth 8 -Compress }
        [IO.File]::WriteAllText($script:requestPath, $json, (New-Object Text.UTF8Encoding($false)))
        $arguments += @('-H', 'Content-Type: application/json', '--data-binary', "@$script:requestPath")
    }
    $arguments += "$script:baseUrl$Path"

    $raw = & curl.exe @arguments
    $code = [int](($raw | Out-String).Trim())
    $text = ''
    if (Test-Path -LiteralPath $script:bodyPath) { $text = [IO.File]::ReadAllText($script:bodyPath) }
    $json = $null
    if ($text -and $text.TrimStart().StartsWith('{')) {
        try { $json = $text | ConvertFrom-Json } catch { $json = $null }
    }
    [pscustomobject]@{ Status = $code; Text = $text; Json = $json }
}

function Get-DbScalar {
    param([string]$Sql)
    $output = & docker exec $Container psql -U krida -d $Database -tAc $Sql
    return ($output | Out-String).Trim()
}

function Get-NewestLogFile {
    param([string]$DataDir)
    $directory = Join-Path $DataDir 'logs'
    if (-not (Test-Path -LiteralPath $directory)) { return $null }
    return Get-ChildItem -LiteralPath $directory -File |
        Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
}

function Get-LogText {
    param([string]$DataDir)
    $file = Get-NewestLogFile -DataDir $DataDir
    if (-not $file) { return '' }
    # The agent keeps the log open for writing, and the appender does not share
    # read access with a plain ReadAllText. An explicit share mode is what makes
    # the log observable while the agent is still running.
    $stream = $null
    $reader = $null
    try {
        $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
        $stream = [IO.File]::Open($file, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
        $reader = New-Object IO.StreamReader($stream, [Text.Encoding]::UTF8)
        return $reader.ReadToEnd()
    } catch {
        return ''
    } finally {
        if ($null -ne $reader) { $reader.Dispose() }
        if ($null -ne $stream) { $stream.Dispose() }
    }
}

# The log file is appended to for the whole day, and several runs share a data
# directory. A mark makes every wait below look only at what the current run
# wrote, so a line from an earlier phase can never satisfy a later check.
function Set-LogMark {
    param([string]$DataDir)
    $script:logMarks[$DataDir] = (Get-LogText -DataDir $DataDir).Length
}

function Get-NewLogText {
    param([string]$DataDir)
    $text = Get-LogText -DataDir $DataDir
    $mark = 0
    if ($script:logMarks.ContainsKey($DataDir)) { $mark = $script:logMarks[$DataDir] }
    if ($text.Length -le $mark) { return '' }
    return $text.Substring($mark)
}

function Wait-NewLogMatch {
    param([string]$DataDir, [string]$Pattern, [int]$Seconds = 40)
    $matched = Wait-Until -Seconds $Seconds -Condition {
        (Get-NewLogText -DataDir $DataDir) -match $Pattern
    }
    if (-not $matched) {
        $text = Get-LogText -DataDir $DataDir
        $mark = 0
        if ($script:logMarks.ContainsKey($DataDir)) { $mark = $script:logMarks[$DataDir] }
        Write-Report "  (no match for '$Pattern': mark=$mark length=$($text.Length) file=$(Get-NewestLogFile -DataDir $DataDir))"
    }
    return $matched
}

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

function Start-KridaServer {
    param([string]$Pki)
    $env:KRIDA_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/$Database"
    $env:KRIDA_BIND = "127.0.0.1:$Port"
    $env:KRIDA_TLS_CERT = Join-Path $Pki 'server.pem'
    $env:KRIDA_TLS_KEY = Join-Path $Pki 'server.key'
    $process = Start-Process -FilePath $ServerExe -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $WorkDir 'server-stdout.log') `
        -RedirectStandardError (Join-Path $WorkDir 'server-stderr.log')
    if (-not (Wait-ForPort -Seconds 30)) {
        if ($process.HasExited) { Write-Report "server exited with $($process.ExitCode)" }
        throw 'the TLS listener never came up'
    }
    return $process
}

function Stop-KridaServer {
    param($Process)
    if ($null -ne $Process -and -not $Process.HasExited) {
        Stop-Process -Id $Process.Id -Force
        [void]$Process.WaitForExit(10000)
    }
    [void](Wait-ForPortClosed -Seconds 20)
}

function Start-Agent {
    param([string]$DataDir, [string]$Tag)
    Set-LogMark -DataDir $DataDir
    $script:agentStarts++
    $process = Start-Process -FilePath $AgentExe -ArgumentList @('console', '--data-dir', $DataDir) `
        -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $WorkDir "$Tag-stdout.log") `
        -RedirectStandardError (Join-Path $WorkDir "$Tag-stderr.log")
    Write-Report "  started $Tag (pid $($process.Id))"
    return $process
}

function Stop-Agent {
    param($Process)
    if ($null -ne $Process -and -not $Process.HasExited) {
        Stop-Process -Id $Process.Id -Force
        [void]$Process.WaitForExit(10000)
    }
    # The outbox is a single-writer database; give the handle time to close
    # before `probe` opens it.
    Start-Sleep -Milliseconds 700
}

function Write-AgentConfig {
    param(
        [string]$DataDir,
        [string]$CaPath,
        [string]$Token,
        [int]$HeartbeatSecs = 5,
        [int]$TimeoutSecs = 2,
        [int]$RotateAfterHours = 720
    )
    $tokenLine = '# enrollment_token: removed now that this PC has a credential'
    if ($Token) { $tokenLine = "enrollment_token = `"$Token`"" }
    $slashedData = $DataDir -replace '\\', '/'
    $slashedCa = $CaPath -replace '\\', '/'
    $text = @"
data_dir = '$slashedData'

[presence]
arrival_settle_ms = 2000
removal_settle_ms = 1500
silent_disappearance_grace_ms = 15000

[outbox]
max_events = 5000
max_age_days = 30

[health]
sample_secs = 60
disk_warn_free_percent = 10

[logging]
level = "debug"
directory = "logs"
max_files = 14

[service]
reload_secs = 5

[server]
url = "$script:baseUrl"
ca_cert = '$slashedCa'
$tokenLine
heartbeat_secs = $HeartbeatSecs
request_timeout_secs = $TimeoutSecs
batch_size = 50
retry_base_secs = 1
retry_max_secs = 4
rotate_after_hours = $RotateAfterHours
"@
    Set-Content -LiteralPath (Join-Path $DataDir 'agent.toml') -Value $text -Encoding ASCII
}

function New-EnrollmentToken {
    param([string]$Label)
    $response = Invoke-Api -Path '/api/v1/enrollment-tokens' -Method POST -Body @{ label = $Label; hours = 1 }
    if ($response.Status -ne 200) { throw "token creation failed: $($response.Text)" }
    return $response.Json.token
}

function Get-Fleet {
    $response = Invoke-Api -Path '/api/v1/pcs'
    if ($response.Status -ne 200) { throw "fleet query failed: $($response.Text)" }
    return $response.Json.pcs
}

function Get-Probe {
    param([string]$DataDir)
    $output = & $AgentExe probe --data-dir $DataDir 2>&1
    return ($output | Out-String)
}

function Get-OutboxDepth {
    param([string]$ProbeText)
    if ($ProbeText -match 'outbox_events:\s*(\d+)') { return [int]$Matches[1] }
    return -1
}

# --------------------------------------------------------------------------
# Setup
# --------------------------------------------------------------------------
# A listener left behind by an interrupted run would be mistaken for this run's
# server, so it is diagnosed rather than shadowed.
$listener = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
if ($listener) {
    Write-Host "FAIL port $Port is already in use by pid $($listener[0].OwningProcess)"
    exit 1
}

# Any terminating error still has to leave the machine as it found it.
trap {
    Write-Host "ERROR: $($_.Exception.Message)"
    foreach ($name in @('krida-server', 'krida-agent')) {
        Get-Process -Name $name -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -eq $ServerExe -or $_.Path -eq $AgentExe } |
            Stop-Process -Force -ErrorAction SilentlyContinue
    }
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
New-Item -ItemType Directory -Path $WorkDir | Out-Null

Write-Report 'KRIDA Stage 05 agent transport verification'
Write-Report "work_dir = $WorkDir"
Write-Report "server   = $ServerExe"
Write-Report "agent    = $AgentExe"
Write-Report "database = $Database on $Container"

foreach ($exe in @($ServerExe, $AgentExe, $BootstrapExe)) {
    if (-not (Test-Path -LiteralPath $exe)) {
        Write-Report "FAIL missing binary: $exe"
        exit 1
    }
}

& docker exec $Container psql -U krida -d postgres -c "DROP DATABASE IF EXISTS $Database WITH (FORCE)" 2>$null | Out-Null
& docker exec $Container psql -U krida -d postgres -c "CREATE DATABASE $Database" 2>$null | Out-Null
Test-True ($LASTEXITCODE -eq 0) 'the scratch database was created'

$env:KRIDA_TLS_NAMES = 'localhost'
$null = & $ServerExe init (Join-Path $WorkDir 'pki') 2>&1
Test-True (Test-Path -LiteralPath (Join-Path $WorkDir 'pki\venue-ca.pem')) 'the venue PKI was generated'
$null = & $ServerExe init (Join-Path $WorkDir 'other-pki') 2>&1
Test-True (Test-Path -LiteralPath (Join-Path $WorkDir 'other-pki\venue-ca.pem')) 'a second, unrelated PKI was generated'
Remove-Item Env:KRIDA_TLS_NAMES

$env:KRIDA_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/$Database"
$env:KRIDA_BOOTSTRAP_EMAIL = 'owner@smoke.local'
$env:KRIDA_BOOTSTRAP_PASSWORD = 'smoke-test-password-1'
$null = & $BootstrapExe 2>&1
Test-True ($LASTEXITCODE -eq 0) 'the bootstrap owner was created'

$server = Start-KridaServer -Pki (Join-Path $WorkDir 'pki')
Test-True ($null -ne $server) 'the server is listening with TLS'

# The system store must not trust the venue CA: that is what makes the agent's
# pinning meaningful rather than redundant.
$null = & curl.exe -s -o NUL -w '%{http_code}' "$script:baseUrl/healthz" 2>&1
Test-True ($LASTEXITCODE -ne 0) 'the venue certificate is not trusted by the operating system'
$trusted = & curl.exe -s --ssl-no-revoke -o NUL -w '%{http_code}' --cacert (Join-Path $WorkDir 'pki\venue-ca.pem') "$script:baseUrl/healthz"
Test-True ($trusted -eq '200') 'the venue CA validates the same endpoint'

$login = Invoke-Api -Path '/api/v1/auth/login' -Method POST -Anonymous -Persist `
    -Body @{ email = 'owner@smoke.local'; password = 'smoke-test-password-1' }
Test-True ($login.Status -eq 200) "the owner can sign in (status $($login.Status))"

$agentA = Join-Path $WorkDir 'agent-a'
New-Item -ItemType Directory -Path $agentA | Out-Null

# --------------------------------------------------------------------------
# 1. Provisioning: token -> PC -> sealed credential -> heartbeat -> events
# --------------------------------------------------------------------------
Write-Report '--- phase 1: provisioning'
# --------------------------------------------------------------------------
$token1 = New-EnrollmentToken 'smoke pc'
Write-AgentConfig -DataDir $agentA -CaPath (Join-Path $WorkDir 'pki\venue-ca.pem') -Token $token1

$a = Start-Agent -DataDir $agentA -Tag 'agent-a-enrol'
Test-True (Wait-NewLogMatch -DataDir $agentA -Pattern 'enrolled with the venue server') 'the agent enrolled against the TLS server'

$pcVisible = Wait-Until -Seconds 20 -Condition {
    $fleet = @(Get-Fleet)
    return ($fleet.Count -eq 1 -and $null -ne $fleet[0].last_seen_at)
}
if (-not $pcVisible) {
    $raw = Invoke-Api -Path '/api/v1/pcs'
    Write-Report "  (fleet status $($raw.Status): $($raw.Text))"
}
Test-True $pcVisible 'the fleet lists the PC and its last heartbeat'
$pcId = (Get-Fleet)[0].id
Test-True (Test-Path -LiteralPath (Join-Path $agentA 'credential.bin')) 'the credential was written to disk'

Test-True (Wait-NewLogMatch -DataDir $agentA -Pattern 'delivered events to the server') 'the queued startup event was delivered'
Stop-Agent $a

$credentialText = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes((Join-Path $agentA 'credential.bin')))
Test-True (-not $credentialText.Contains('"version"')) 'the credential file is sealed, not JSON on disk'

# The ACL is checked by SID rather than by name: group names are localised, and an
# assertion that only works on an English install is not an assertion.
$acl = Get-Acl -LiteralPath (Join-Path $agentA 'credential.bin')
$sid = @()
foreach ($rule in $acl.Access) {
    try { $sid += $rule.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value }
    catch { $sid += $rule.IdentityReference.Value }
}
Write-Report "  credential ACL: $($sid -join ', ') (inherited: $(-not $acl.AreAccessRulesProtected))"
Test-True $acl.AreAccessRulesProtected 'the credential file does not inherit the directory permissions'
Test-True (($sid -contains 'S-1-5-18') -and ($sid -contains 'S-1-5-32-544') -and ($sid -contains 'S-1-5-19')) 'only SYSTEM, Administrators and LOCAL SERVICE hold an access rule'
Test-True (-not ($sid -contains 'S-1-5-32-545') -and -not ($sid -contains 'S-1-1-0')) 'ordinary users and Everyone hold no access rule'
Test-True ((Get-DbScalar "SELECT count(*) FROM pcs WHERE id = '$pcId'") -eq '1') 'exactly one PC row was created'

# --------------------------------------------------------------------------
# 2. Token hygiene: replay and expiry
# --------------------------------------------------------------------------
Write-Report '--- phase 2: token hygiene'
# --------------------------------------------------------------------------
$token2 = New-EnrollmentToken 'replay'
$registerBody = @{
    enrollment_token = $token2
    machine_name = 'Replay PC'
    os_version = 'Windows 11 Pro'
    agent_version = '0.1.0'
    protocol_version = 1
}
$first = Invoke-Api -Path '/api/v1/agent/register' -Method POST -Anonymous -Body $registerBody
Test-True ($first.Status -eq 200) 'an enrolment token works once'
$replay = Invoke-Api -Path '/api/v1/agent/register' -Method POST -Anonymous -Body $registerBody
Test-True ($replay.Status -eq 401) 'the same token is refused the second time'
Test-True ($replay.Json.code -eq 'invalid_enrollment_token') 'the refusal names the cause'

$token3 = New-EnrollmentToken 'expired'
$null = Get-DbScalar "UPDATE enrollment_tokens SET expires_at = now() - interval '5 minutes' WHERE label = 'expired'"
$expired = Invoke-Api -Path '/api/v1/agent/register' -Method POST -Anonymous -Body @{
    enrollment_token = $token3
    machine_name = 'Expired PC'
    os_version = 'Windows 11 Pro'
    agent_version = '0.1.0'
    protocol_version = 1
}
Test-True ($expired.Status -eq 401) 'an expired token is refused'
Test-True ((Get-DbScalar 'SELECT count(*) FROM pcs') -eq '2') 'the refused registrations created no PC'

# --------------------------------------------------------------------------
# 3. Rotation: an aged credential is replaced, and the old copy dies
# --------------------------------------------------------------------------
Write-Report '--- phase 3: rotation'
# --------------------------------------------------------------------------
Copy-Item -LiteralPath (Join-Path $agentA 'credential.bin') -Destination (Join-Path $WorkDir 'old-credential.bin') -Force
$oldStamp = (Get-Date).AddDays(-2)
(Get-Item -LiteralPath (Join-Path $agentA 'credential.bin')).LastWriteTime = $oldStamp

Write-AgentConfig -DataDir $agentA -CaPath (Join-Path $WorkDir 'pki\venue-ca.pem') -Token $null -RotateAfterHours 24
$a = Start-Agent -DataDir $agentA -Tag 'agent-a-rotate'
Test-True (Wait-NewLogMatch -DataDir $agentA -Pattern 'rotated the agent credential') 'an aged credential is rotated at the first opportunity'
Stop-Agent $a

$newStamp = (Get-Item -LiteralPath (Join-Path $agentA 'credential.bin')).LastWriteTime
Test-True ($newStamp -gt $oldStamp.AddHours(24)) 'the credential file was replaced'
Test-True ((Get-DbScalar 'SELECT count(*) FROM pcs WHERE credential_rotated_at IS NOT NULL') -eq '1') 'the server recorded the rotation'
Copy-Item -LiteralPath (Join-Path $agentA 'credential.bin') -Destination (Join-Path $WorkDir 'new-credential.bin') -Force

# Put the pre-rotation file back. The server has already replaced the digest, so
# this copy must be refused; the agent must remove it and stop.
Copy-Item -LiteralPath (Join-Path $WorkDir 'old-credential.bin') -Destination (Join-Path $agentA 'credential.bin') -Force
$a = Start-Agent -DataDir $agentA -Tag 'agent-a-stale'
Test-True (Wait-NewLogMatch -DataDir $agentA -Pattern "rejected this PC's credential") 'a copy of the pre-rotation credential is refused'
Stop-Agent $a
Test-True (-not (Test-Path -LiteralPath (Join-Path $agentA 'credential.bin'))) 'the refused credential was deleted'

Copy-Item -LiteralPath (Join-Path $WorkDir 'new-credential.bin') -Destination (Join-Path $agentA 'credential.bin') -Force
$seenBefore = Get-DbScalar "SELECT last_seen_at FROM pcs WHERE id = '$pcId'"
$a = Start-Agent -DataDir $agentA -Tag 'agent-a-rotated'
$backOnline = Wait-Until -Seconds 30 -Condition {
    (Get-DbScalar "SELECT last_seen_at FROM pcs WHERE id = '$pcId'") -ne $seenBefore
}
Test-True $backOnline 'the agent authenticates with the rotated credential'
Stop-Agent $a

# --------------------------------------------------------------------------
# 4. Offline drain: queue while the server is down, deliver once when it returns
# --------------------------------------------------------------------------
Write-Report '--- phase 4: offline drain'
# --------------------------------------------------------------------------
Stop-KridaServer $server
Test-True (Wait-ForPortClosed -Seconds 5) 'the server is down'

$a = Start-Agent -DataDir $agentA -Tag 'agent-a-offline'
Start-Sleep -Seconds 8
Stop-Agent $a

$probe = Get-Probe -DataDir $agentA
$depth = Get-OutboxDepth -ProbeText $probe
Test-True ($depth -gt 0) "events were queued while offline (outbox_events: $depth)"
Test-True ($probe -match 'enrolment: enrolled') 'the agent still holds a readable credential'

$before = [int](Get-DbScalar 'SELECT count(*) FROM device_events')
# A copy of the queue as it stands is what makes the idempotency test possible
# later: it can be put back and delivered a second time.
Copy-Item -LiteralPath (Join-Path $agentA 'outbox.redb') -Destination (Join-Path $WorkDir 'outbox-before-drain.redb') -Force
$server = Start-KridaServer -Pki (Join-Path $WorkDir 'pki')
Test-True ($null -ne $server) 'the server is back'

$a = Start-Agent -DataDir $agentA -Tag 'agent-a-drain'
Start-Sleep -Seconds 8
Stop-Agent $a

# `probe` is the authority on the queue, not the log: it reads the database the
# agent wrote.
$probe = Get-Probe -DataDir $agentA
$remaining = Get-OutboxDepth -ProbeText $probe
Test-True ($remaining -eq 0) "the queue drained completely (remaining: $remaining)"

$after = [int](Get-DbScalar 'SELECT count(*) FROM device_events')
Test-True (($after - $before) -ge $depth) "the backlog was stored (queued $depth, rows added $($after - $before))"

# Replay the exact events that were just delivered. The server recognises every
# one of them by event id, so the second delivery must add no rows beyond the
# events the replaying agent generates for itself.
Copy-Item -LiteralPath (Join-Path $WorkDir 'outbox-before-drain.redb') -Destination (Join-Path $agentA 'outbox.redb') -Force
$a = Start-Agent -DataDir $agentA -Tag 'agent-a-replay'
Test-True (Wait-NewLogMatch -DataDir $agentA -Pattern "duplicates=$depth\b") 'the server recognises the replayed events as duplicates'
Stop-Agent $a

# A batch is bounded, so a backlog and a fresh startup can be delivered in
# separate calls. Every delivery line from this run is summed; reading only the
# first one would under-count and make the arithmetic below meaningless.
$delivered = 0
$duplicates = 0
foreach ($match in [regex]::Matches((Get-NewLogText -DataDir $agentA), 'events=(\d+) duplicates=(\d+)')) {
    $delivered += [int]$match.Groups[1].Value
    $duplicates += [int]$match.Groups[2].Value
}
Test-True ($duplicates -eq $depth) "the replayed backlog was refused as duplicates (expected $depth, saw $duplicates)"
$afterReplay = [int](Get-DbScalar 'SELECT count(*) FROM device_events')
Test-True (($afterReplay - $after) -eq ($delivered - $duplicates)) "the replay stored only the new events, never the old ones again (delivered $delivered, duplicates $duplicates, stored $($afterReplay - $after))"

$starts = [int](Get-DbScalar "SELECT count(*) FROM device_events WHERE kind = 'agent_started'")
Test-True ($starts -eq $script:agentStarts) "one agent_started row per agent start (expected $($script:agentStarts), found $starts)"

# --------------------------------------------------------------------------
# 5. Revocation: the PC is refused, reports it, and stops calling
# --------------------------------------------------------------------------
Write-Report '--- phase 5: revocation'
# --------------------------------------------------------------------------
$lastSeen = Get-DbScalar "SELECT last_seen_at FROM pcs WHERE id = '$pcId'"
$revoke = Invoke-Api -Path "/api/v1/pcs/$pcId/revoke" -Method POST
Test-True ($revoke.Status -eq 200) "the operator can revoke the PC (status $($revoke.Status))"
Test-True ((Get-DbScalar "SELECT count(*) FROM pcs WHERE id = '$pcId' AND revoked_at IS NOT NULL") -eq '1') 'the revocation is recorded'

$a = Start-Agent -DataDir $agentA -Tag 'agent-a-revoked'
Test-True (Wait-NewLogMatch -DataDir $agentA -Pattern 'enrolment is required') 'the agent reports the revocation instead of retrying silently'
Stop-Agent $a
Test-True (-not (Test-Path -LiteralPath (Join-Path $agentA 'credential.bin'))) 'the revoked credential was removed from disk'
$lastSeenAfter = Get-DbScalar "SELECT last_seen_at FROM pcs WHERE id = '$pcId'"
Test-True ($lastSeen -eq $lastSeenAfter) 'the revoked PC was not marked as seen again'

# --------------------------------------------------------------------------
# 6. Pinning: a certificate from another CA is not accepted
# --------------------------------------------------------------------------
Write-Report '--- phase 6: pinning'
# --------------------------------------------------------------------------
$agentP = Join-Path $WorkDir 'agent-pinned'
New-Item -ItemType Directory -Path $agentP | Out-Null
$token4 = New-EnrollmentToken 'wrong ca'
Write-AgentConfig -DataDir $agentP -CaPath (Join-Path $WorkDir 'other-pki\venue-ca.pem') -Token $token4

$pcsBeforePin = [int](Get-DbScalar 'SELECT count(*) FROM pcs')
$p = Start-Agent -DataDir $agentP -Tag 'agent-pinned'
Test-True (Wait-NewLogMatch -DataDir $agentP -Pattern 'certificate|UnknownIssuer|handshake') 'a server certificate from another CA fails the handshake'
Stop-Agent $p
$pinnedLog = Get-LogText -DataDir $agentP
Test-True ($pinnedLog -notmatch 'enrolled with the venue server') 'no credential was issued over the pinned connection'
Test-True (-not (Test-Path -LiteralPath (Join-Path $agentP 'credential.bin'))) 'no credential file was written'
Test-True ([int](Get-DbScalar 'SELECT count(*) FROM pcs') -eq $pcsBeforePin) 'no PC was enrolled by the failed handshakes'

# --------------------------------------------------------------------------
# Teardown and result
# --------------------------------------------------------------------------
Stop-KridaServer $server
Remove-Item Env:KRIDA_TLS_CERT -ErrorAction SilentlyContinue
Remove-Item Env:KRIDA_TLS_KEY -ErrorAction SilentlyContinue
Remove-Item Env:KRIDA_BOOTSTRAP_PASSWORD -ErrorAction SilentlyContinue

Write-Report ''
Write-Report "checks passed: $script:passes"
Write-Report "checks failed: $($script:failures.Count)"
foreach ($failure in $script:failures) { Write-Report "  failed: $failure" }
if ($script:failures.Count -eq 0) {
    Write-Report 'RESULT: agent transport verification passed'
    exit 0
}
Write-Report 'RESULT: agent transport verification failed'
exit 1
