# Samples one idle agent process for the given window.
#
# Used for the Stage 12/TESTING_STRATEGY §5.3 idle CPU and memory metric. The
# agent runs in console mode against a fresh data directory with no server
# configured and no device changes. A full budget run is 3600 seconds; pass a
# shorter window only when the result is reported with that actual window.
param(
  [int]$DurationSecs = 3600,
  [int]$IntervalSecs = 5,
  [string]$AgentExe = 'target\release\krida-agent.exe',
  [string]$DataDir = '',
  [string]$ResultFile = '',
  [string]$SamplesFile = ''
)

if (-not (Test-Path $AgentExe)) {
  Write-Output "FAILED: agent binary not found at $AgentExe"
  exit 2
}
if ($DurationSecs -lt 5 -or $IntervalSecs -lt 1) {
  Write-Output 'FAILED: duration must be at least 5 s and interval at least 1 s'
  exit 2
}

$utf8 = [System.Text.UTF8Encoding]::new($false)
if (-not $DataDir) {
  $DataDir = Join-Path ([System.IO.Path]::GetTempPath()) ("krida-idle-" + [guid]::NewGuid().ToString('N'))
}
if (Test-Path $DataDir) {
  $existing = @(Get-ChildItem -Force $DataDir -ErrorAction SilentlyContinue)
  if ($existing.Count -gt 0) {
    Write-Output "FAILED: data directory $DataDir is not empty; pass a fresh directory"
    exit 2
  }
}
else {
  New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
}

$outFile = Join-Path $DataDir 'idle-agent-out.txt'
$errFile = Join-Path $DataDir 'idle-agent-err.txt'
$arguments = @('console', '--data-dir', $DataDir)
$process = Start-Process -FilePath $AgentExe -ArgumentList $arguments -RedirectStandardOutput $outFile -RedirectStandardError $errFile -PassThru -WindowStyle Hidden
$null = $process.Handle

$logical = [Environment]::ProcessorCount
$started = Get-Date
$cpuStart = $process.TotalProcessorTime.TotalSeconds
$wsStart = $process.WorkingSet64
$previousCpu = $cpuStart
$previousTime = $started
$samples = New-Object System.Collections.Generic.List[string]
$cpuSamples = New-Object System.Collections.Generic.List[double]
$wsSamples = New-Object System.Collections.Generic.List[double]
$privateSamples = New-Object System.Collections.Generic.List[double]

while ($true) {
  $elapsed = ((Get-Date) - $started).TotalSeconds
  if ($elapsed -ge $DurationSecs) { break }
  $sleep = [Math]::Min($IntervalSecs, [Math]::Max(0.05, $DurationSecs - $elapsed))
  Start-Sleep -Milliseconds ([int]($sleep * 1000))
  if ($process.HasExited) { break }
  $process.Refresh()
  $now = Get-Date
  $cpu = $process.TotalProcessorTime.TotalSeconds
  $dt = ($now - $previousTime).TotalSeconds
  if ($dt -le 0) { continue }
  $cpuOneCore = 100.0 * ($cpu - $previousCpu) / $dt
  $wsMb = $process.WorkingSet64 / 1MB
  $privateMb = $process.PrivateMemorySize64 / 1MB
  $cpuSamples.Add($cpuOneCore)
  $wsSamples.Add($wsMb)
  $privateSamples.Add($privateMb)
  $t = [Math]::Round(((Get-Date) - $started).TotalSeconds, 1)
  $samples.Add(("{0},{1:N3},{2:N2},{3:N2},{4}" -f $t, $cpuOneCore, $wsMb, $privateMb, $process.Threads.Count))
  $previousCpu = $cpu
  $previousTime = $now
}

$windowElapsed = ((Get-Date) - $started).TotalSeconds
$endedExited = $process.HasExited
if (-not $endedExited) {
  Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
  $process.WaitForExit(5000) | Out-Null
}
$finalCpu = $cpuStart
try {
  $final = Get-Process -Id $process.Id -ErrorAction Stop
  $finalCpu = $final.TotalProcessorTime.TotalSeconds
}
catch {
  $finalCpu = $previousCpu
}
$cpuTotal = [Math]::Max(0.0, $finalCpu - $cpuStart)
$meanCpu = if ($cpuSamples.Count -gt 0) { ($cpuSamples | Measure-Object -Average).Average } else { 0 }
$maxCpu = if ($cpuSamples.Count -gt 0) { ($cpuSamples | Measure-Object -Maximum).Maximum } else { 0 }
$meanWs = if ($wsSamples.Count -gt 0) { ($wsSamples | Measure-Object -Average).Average } else { 0 }
$maxWs = if ($wsSamples.Count -gt 0) { ($wsSamples | Measure-Object -Maximum).Maximum } else { 0 }
$maxPrivate = if ($privateSamples.Count -gt 0) { ($privateSamples | Measure-Object -Maximum).Maximum } else { 0 }

$result = [ordered]@{
  duration_requested_secs = $DurationSecs
  window_secs             = [Math]::Round($windowElapsed, 1)
  interval_secs           = $IntervalSecs
  samples                 = $cpuSamples.Count
  exit_code               = $process.ExitCode
  mean_cpu_core_pct       = [Math]::Round($meanCpu, 3)
  max_cpu_core_pct        = [Math]::Round($maxCpu, 3)
  mean_cpu_total_pct      = [Math]::Round($meanCpu / $logical, 3)
  average_cpu_core_pct    = [Math]::Round(100.0 * $cpuTotal / [Math]::Max($windowElapsed, 0.001), 3)
  cpu_seconds             = [Math]::Round($cpuTotal, 3)
  start_ws_mb             = [Math]::Round($wsStart / 1MB, 2)
  mean_ws_mb              = [Math]::Round($meanWs, 2)
  max_ws_mb               = [Math]::Round($maxWs, 2)
  max_private_mb          = [Math]::Round($maxPrivate, 2)
  logical_cpus            = $logical
  stopped_by_script       = -not $endedExited
}
if ($ResultFile) {
  $parent = Split-Path -Parent $ResultFile
  if ($parent -and -not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
  [System.IO.File]::WriteAllText($ResultFile, ($result | ConvertTo-Json -Depth 4), $utf8)
}
if ($SamplesFile -and $samples.Count -gt 0) {
  $parent = Split-Path -Parent $SamplesFile
  if ($parent -and -not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
  $header = 'elapsed_s,cpu_core_pct,ws_mb,private_mb,threads'
  [System.IO.File]::WriteAllText($SamplesFile, ($header + "`n" + ($samples -join "`n") + "`n"), $utf8)
}
$result | ConvertTo-Json -Depth 4
if (-not $endedExited -and $windowElapsed -lt ($DurationSecs - 1)) {
  Write-Output "FAILED: agent exited early after $([Math]::Round($windowElapsed,1)) s"
  exit 1
}
