# Runs one load level with the real agent binary and records server resources.
#
# The server must already be running; pass its PID so the script can sample
# its CPU and memory while the simulated agents run. The simulator binds each
# simulated PC to its own loopback address, matching one machine per address
# on a venue LAN and avoiding the per-address request budget on loopback.
param(
  [Parameter(Mandatory = $true)][string]$ServerUrl,
  [Parameter(Mandatory = $true)][string]$CaCert,
  [Parameter(Mandatory = $true)][string]$TokensFile,
  [Parameter(Mandatory = $true)][string]$DataRoot,
  [Parameter(Mandatory = $true)][string]$SummaryFile,
  [Parameter(Mandatory = $true)][int]$ServerPid,
  [int]$Agents = 10,
  [int]$DurationSecs = 30,
  [int]$ToggleMs = 1000,
  [int]$TickMs = 250,
  [string]$LocalAddressBase = '127.0.0.1',
  [string]$AgentExe = 'target\release\krida-agent.exe',
  [string]$ResultFile = '',
  [string]$SamplesFile = ''
)

if (-not (Test-Path $AgentExe)) {
  Write-Output "FAILED: agent binary not found at $AgentExe"
  exit 2
}
if (Test-Path $DataRoot) {
  Remove-Item -Recurse -Force $DataRoot
}

$utf8 = [System.Text.UTF8Encoding]::new($false)
$work = Split-Path -Parent $SummaryFile
if ($work -and -not (Test-Path $work)) { New-Item -ItemType Directory -Force -Path $work | Out-Null }
$outFile = "$SummaryFile.stdout.txt"
$errFile = "$SummaryFile.stderr.txt"
$arguments = @(
  'simulate',
  '--agents', "$Agents",
  '--server', $ServerUrl,
  '--ca', $CaCert,
  '--tokens-file', $TokensFile,
  '--data-root', $DataRoot,
  '--duration-secs', "$DurationSecs",
  '--tick-ms', "$TickMs",
  '--toggle-ms', "$ToggleMs",
  '--local-address-base', $LocalAddressBase,
  '--summary-file', $SummaryFile
)

$server = Get-Process -Id $ServerPid -ErrorAction Stop
$serverCpuStart = $server.TotalProcessorTime.TotalSeconds
$simStart = Get-Date
$simulator = Start-Process -FilePath $AgentExe -ArgumentList $arguments -RedirectStandardOutput $outFile -RedirectStandardError $errFile -PassThru -WindowStyle Hidden
# Caching the handle keeps ExitCode readable after the process has gone.
$null = $simulator.Handle

$logical = [Environment]::ProcessorCount
$samples = New-Object System.Collections.Generic.List[object]
$peakServerWorkingSet = 0
$peakServerPrivate = 0
$peakSimWorkingSet = 0
$peakSimPrivate = 0
$serverThreadsPeak = 0
$simThreadsPeak = 0
$serverWsFirst = 0
$serverWsLast = 0
$sampleLines = New-Object System.Collections.Generic.List[string]

while (-not $simulator.HasExited) {
  Start-Sleep -Milliseconds 1000
  try {
    $srv = Get-Process -Id $ServerPid -ErrorAction Stop
    $sim = Get-Process -Id $simulator.Id -ErrorAction Stop
    if ($serverWsFirst -eq 0) { $serverWsFirst = $srv.WorkingSet64 }
    $serverWsLast = $srv.WorkingSet64
    $peakServerWorkingSet = [Math]::Max($peakServerWorkingSet, $srv.WorkingSet64)
    $peakServerPrivate = [Math]::Max($peakServerPrivate, $srv.PrivateMemorySize64)
    $serverThreadsPeak = [Math]::Max($serverThreadsPeak, $srv.Threads.Count)
    $peakSimWorkingSet = [Math]::Max($peakSimWorkingSet, $sim.WorkingSet64)
    $peakSimPrivate = [Math]::Max($peakSimPrivate, $sim.PrivateMemorySize64)
    $simThreadsPeak = [Math]::Max($simThreadsPeak, $sim.Threads.Count)
    if ($SamplesFile) {
      $elapsedSample = [Math]::Round(((Get-Date) - $simStart).TotalSeconds, 1)
      $sampleLines.Add(("{0},{1:N1},{2:N1},{3:N1},{4:N1},{5},{6}" -f $elapsedSample,
        ($srv.WorkingSet64 / 1MB), ($srv.PrivateMemorySize64 / 1MB),
        ($sim.WorkingSet64 / 1MB), ($sim.PrivateMemorySize64 / 1MB),
        $srv.Threads.Count, $sim.Threads.Count))
    }
  }
  catch {
    # A process may exit between polls; the final numbers are read below.
  }
}

$simulator.WaitForExit()
$simulator.Refresh()
$elapsed = ((Get-Date) - $simStart).TotalSeconds
$server = Get-Process -Id $ServerPid
$serverCpuSeconds = ($server.TotalProcessorTime.TotalSeconds - $serverCpuStart)
$serverCpuOneCore = if ($elapsed -gt 0) { 100.0 * $serverCpuSeconds / $elapsed } else { 0 }
$serverCpuTotal = $serverCpuOneCore / $logical
$simCpuSeconds = $simulator.TotalProcessorTime.TotalSeconds
$simCpuOneCore = if ($elapsed -gt 0) { 100.0 * $simCpuSeconds / $elapsed } else { 0 }
$simCpuTotal = $simCpuOneCore / $logical

$summary = $null
if (Test-Path $SummaryFile) {
  $summary = Get-Content $SummaryFile -Raw -Encoding utf8 | ConvertFrom-Json
}
$totals = if ($summary) { $summary.totals } else { $null }

$result = [ordered]@{
  agents                = $Agents
  duration_secs         = $DurationSecs
  toggle_ms             = $ToggleMs
  elapsed_secs          = [Math]::Round($elapsed, 2)
  exit_code             = $simulator.ExitCode
  requests_per_sec      = if ($totals -and $elapsed -gt 0) { [Math]::Round(($totals.batches + $totals.heartbeats + $Agents) / $elapsed, 1) } else { 0 }
  events_per_sec        = if ($totals -and $elapsed -gt 0) { [Math]::Round($totals.events_delivered / $elapsed, 1) } else { 0 }
  events_delivered      = if ($totals) { $totals.events_delivered } else { 0 }
  enqueued              = if ($totals) { $totals.enqueued } else { 0 }
  batches               = if ($totals) { $totals.batches } else { 0 }
  heartbeats            = if ($totals) { $totals.heartbeats } else { 0 }
  failures              = if ($totals) { $totals.failures } else { 0 }
  duplicates            = if ($totals) { $totals.duplicates } else { 0 }
  dropped               = if ($totals) { $totals.dropped } else { 0 }
  outbox_depth          = if ($totals) { $totals.outbox_depth } else { 0 }
  batch_latency_samples = if ($totals -and $totals.batch_latency) { $totals.batch_latency.samples } else { 0 }
  batch_min_ms          = if ($totals -and $totals.batch_latency) { $totals.batch_latency.min_ms } else { 0 }
  batch_mean_ms         = if ($totals -and $totals.batch_latency) { $totals.batch_latency.mean_ms } else { 0 }
  batch_p50_ms          = if ($totals -and $totals.batch_latency) { $totals.batch_latency.p50_ms } else { 0 }
  batch_p95_ms          = if ($totals -and $totals.batch_latency) { $totals.batch_latency.p95_ms } else { 0 }
  batch_p99_ms          = if ($totals -and $totals.batch_latency) { $totals.batch_latency.p99_ms } else { 0 }
  batch_max_ms          = if ($totals -and $totals.batch_latency) { $totals.batch_latency.max_ms } else { 0 }
  server_cpu_core_pct   = [Math]::Round($serverCpuOneCore, 1)
  server_cpu_total_pct  = [Math]::Round($serverCpuTotal, 1)
  server_cpu_seconds    = [Math]::Round($serverCpuSeconds, 2)
  server_peak_ws_mb     = [Math]::Round($peakServerWorkingSet / 1MB, 1)
  server_peak_private_mb = [Math]::Round($peakServerPrivate / 1MB, 1)
  server_ws_first_mb    = [Math]::Round($serverWsFirst / 1MB, 1)
  server_ws_last_mb     = [Math]::Round($serverWsLast / 1MB, 1)
  server_threads_peak   = $serverThreadsPeak
  simulator_cpu_core_pct = [Math]::Round($simCpuOneCore, 1)
  simulator_cpu_total_pct = [Math]::Round($simCpuTotal, 1)
  simulator_peak_ws_mb  = [Math]::Round($peakSimWorkingSet / 1MB, 1)
  simulator_peak_private_mb = [Math]::Round($peakSimPrivate / 1MB, 1)
  simulator_threads_peak = $simThreadsPeak
  logical_cpus          = $logical
}

if ($ResultFile) {
  [System.IO.File]::WriteAllText($ResultFile, ($result | ConvertTo-Json -Depth 4), $utf8)
}
if ($SamplesFile -and $sampleLines.Count -gt 0) {
  $parent = Split-Path -Parent $SamplesFile
  if ($parent -and -not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
  $header = 'elapsed_s,server_ws_mb,server_private_mb,sim_ws_mb,sim_private_mb,server_threads,sim_threads'
  [System.IO.File]::WriteAllText($SamplesFile, ($header + "`n" + ($sampleLines -join "`n") + "`n"), $utf8)
}
$result | ConvertTo-Json -Depth 4
if ($simulator.ExitCode -ne 0) { exit $simulator.ExitCode }
