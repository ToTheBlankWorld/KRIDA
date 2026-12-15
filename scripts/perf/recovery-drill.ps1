# Recovery drill: run simulated agents through an outage and check for loss.
#
# Modes:
#   server   - kill the KRIDA server process without warning, restart it
#   database - stop the PostgreSQL container, start it again
#
# The script starts the server itself so it can stop and restart it, launches
# the real agent binary in simulate mode, and reports both the simulator summary
# and (when a Docker container/database is given) the database row delta.
param(
  [ValidateSet('server', 'database')][string]$Mode = 'server',
  [Parameter(Mandatory = $true)][string]$ServerExe,
  [Parameter(Mandatory = $true)][string]$AgentExe,
  [Parameter(Mandatory = $true)][string]$CaCert,
  [Parameter(Mandatory = $true)][string]$Cert,
  [Parameter(Mandatory = $true)][string]$Key,
  [Parameter(Mandatory = $true)][string]$DatabaseUrl,
  [Parameter(Mandatory = $true)][string]$TokensFile,
  [Parameter(Mandatory = $true)][string]$DataRoot,
  [Parameter(Mandatory = $true)][string]$SummaryFile,
  [string]$ServerBind = '127.0.0.1:18443',
  [string]$BaseUrl = 'https://127.0.0.1:18443',
  [string]$WebDir = 'E:\Projects\KRIDA\web\dist',
  [int]$Agents = 20,
  [int]$OutageAfterSecs = 10,
  [int]$OutageSecs = 8,
  [int]$TotalSecs = 55,
  [int]$ToggleMs = 1000,
  [string]$LocalAddressBase = '127.0.0.1',
  [string]$DockerContainer = '',
  [string]$DatabaseName = '',
  [string]$ResultFile = ''
)

$curl = (Get-Command curl.exe -ErrorAction Stop).Source
$work = Join-Path ([System.IO.Path]::GetTempPath()) ("krida-drill-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $work | Out-Null
if (Test-Path $DataRoot) { Remove-Item -Recurse -Force $DataRoot }

function Start-KridaServer {
  $env:KRIDA_DATABASE_URL = $DatabaseUrl
  $env:KRIDA_BIND = $ServerBind
  $env:KRIDA_TLS_CERT = $Cert
  $env:KRIDA_TLS_KEY = $Key
  $env:KRIDA_COOKIE_SECURE = 'false'
  $env:KRIDA_WEB_DIR = $WebDir
  $env:RUST_LOG = 'info,krida_server=info'
  $process = Start-Process -FilePath $ServerExe -RedirectStandardOutput (Join-Path $work "server-$([guid]::NewGuid().ToString('N')).out") -RedirectStandardError (Join-Path $work "server-$([guid]::NewGuid().ToString('N')).err") -PassThru -WindowStyle Hidden
  $null = $process.Handle
  return $process
}

function Wait-Healthy {
  param([int]$Seconds = 20)
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $deadline) {
    $code = & $curl -sk -o NUL -w '%{http_code}' "$BaseUrl/healthz"
    if ($LASTEXITCODE -eq 0 -and $code -eq '200') { return $true }
    Start-Sleep -Milliseconds 250
  }
  return $false
}

function Query-Count {
  param([string]$Sql)
  if (-not $DockerContainer -or -not $DatabaseName) { return $null }
  $value = & docker exec $DockerContainer psql -U krida -d $DatabaseName -tAc $Sql 2>$null
  if ($LASTEXITCODE -ne 0) { return $null }
  return [int64]($value | Select-Object -First 1)
}

$server = $null
$simulator = $null
$utf8 = [System.Text.UTF8Encoding]::new($false)

try {
  $server = Start-KridaServer
  if (-not (Wait-Healthy -Seconds 25)) {
    Write-Output 'FAILED: server did not become healthy'
    exit 1
  }
  $serverPid = $server.Id
  $eventsBefore = Query-Count -Sql 'SELECT count(*) FROM device_events;'

  $arguments = @(
    'simulate',
    '--agents', "$Agents",
    '--server', $BaseUrl,
    '--ca', $CaCert,
    '--tokens-file', $TokensFile,
    '--data-root', $DataRoot,
    '--duration-secs', "$TotalSecs",
    '--tick-ms', '250',
    '--toggle-ms', "$ToggleMs",
    '--local-address-base', $LocalAddressBase,
    '--summary-file', "$SummaryFile"
  )
  $simOut = "$SummaryFile.stdout.txt"
  $simErr = "$SummaryFile.stderr.txt"
  $simulator = Start-Process -FilePath $AgentExe -ArgumentList $arguments -RedirectStandardOutput $simOut -RedirectStandardError $simErr -PassThru -WindowStyle Hidden
  $null = $simulator.Handle

  Start-Sleep -Seconds $OutageAfterSecs
  $outageStart = Get-Date
  $outageAction = if ($Mode -eq 'server') { 'server-process kill' } else { "docker stop $DockerContainer" }
  Write-Output "outage: $outageAction"
  if ($Mode -eq 'server') {
    # A hard kill is deliberate: it leaves no graceful shutdown, matching a
    # process that died mid-request rather than one that drained its sockets.
    Stop-Process -Id $serverPid -Force -ErrorAction SilentlyContinue
    $server.WaitForExit(5000) | Out-Null
  }
  elseif ($Mode -eq 'database') {
    if (-not $DockerContainer) { throw 'database mode needs -DockerContainer' }
    & docker stop $DockerContainer | Out-Null
  }
  $downAt = Get-Date

  Start-Sleep -Seconds $OutageSecs
  if ($Mode -eq 'server') {
    $server = Start-KridaServer
    $serverPid = $server.Id
    $healthy = Wait-Healthy -Seconds 25
  }
  else {
    & docker start $DockerContainer | Out-Null
    $healthy = $false
    $deadline = (Get-Date).AddSeconds(40)
    while ((Get-Date) -lt $deadline) {
      & docker exec $DockerContainer pg_isready -U krida -q
      if ($LASTEXITCODE -eq 0) { $healthy = $true; break }
      Start-Sleep -Milliseconds 500
    }
    if ($healthy) { $healthy = Wait-Healthy -Seconds 20 }
  }
  $restoredAt = Get-Date
  if (-not $healthy) {
    Write-Output 'FAILED: dependency did not come back healthy'
    exit 1
  }

  while (-not $simulator.HasExited) { Start-Sleep -Milliseconds 500 }
  $simulator.WaitForExit()
  $simulator.Refresh()
  $simExit = $simulator.ExitCode
  $eventsAfter = Query-Count -Sql 'SELECT count(*) FROM device_events;'
  $pcs = Query-Count -Sql 'SELECT count(*) FROM pcs;'
  $summary = Get-Content $SummaryFile -Raw -Encoding utf8 | ConvertFrom-Json
  $dbDelta = if ($null -ne $eventsBefore -and $null -ne $eventsAfter) { $eventsAfter - $eventsBefore } else { $null }
  $uniqueDelivered = $summary.totals.events_delivered - $summary.totals.duplicates
  $loss = if ($null -ne $dbDelta) { $summary.totals.enqueued - $summary.totals.outbox_depth - $dbDelta } else { $null }

  $result = [ordered]@{
    mode                  = $Mode
    agents                = $Agents
    outage_action         = $outageAction
    outage_secs_actual    = [Math]::Round(($restoredAt - $downAt).TotalSeconds, 1)
    simulator_exit        = $simExit
    enqueued              = $summary.totals.enqueued
    events_delivered      = $summary.totals.events_delivered
    duplicates            = $summary.totals.duplicates
    unique_delivered      = $uniqueDelivered
    dropped               = $summary.totals.dropped
    failures              = $summary.totals.failures
    outbox_depth          = $summary.totals.outbox_depth
    db_events_before      = $eventsBefore
    db_events_after       = $eventsAfter
    db_events_delta       = $dbDelta
    db_pcs                = $pcs
    unexplained_loss      = $loss
    outage_seconds        = $OutageSecs
    total_seconds         = $TotalSecs
  }
  if ($ResultFile) {
    [System.IO.File]::WriteAllText($ResultFile, ($result | ConvertTo-Json -Depth 4), $utf8)
  }
  $result | ConvertTo-Json -Depth 4
  if ($simExit -ne 0) { exit $simExit }
  if ($null -ne $loss -and $loss -ne 0) { exit 3 }
}
finally {
  if ($simulator -and -not $simulator.HasExited) { Stop-Process -Id $simulator.Id -Force -ErrorAction SilentlyContinue }
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
  if ($Mode -eq 'database' -and $DockerContainer) {
    & docker start $DockerContainer | Out-Null
  }
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
