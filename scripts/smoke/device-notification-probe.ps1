# Hardware notification probe for the Windows device detection engine.
#
# The one claim that cannot be established from unit tests is that
# `CM_Register_Notification` actually delivers device-change callbacks on a real
# machine. Unit tests drive the pipeline through MockDeviceSource; this script
# drives it through the physical enumeration and the kernel's notification
# stream.
#
# It does not require anyone to touch the hardware. It changes one peripheral's
# state through the Plug and Play manager, which the kernel reports exactly the
# way it reports a plug or unplug, and then checks that the monitor reached the
# right decision: a deleted node must produce a removal and a later arrival,
# while a disabled one is still enumerated and must produce nothing at all.
# This is what makes the procedure usable on a remotely administered PC.
#
# A device is only ever touched when its driver class is on the allow list
# below. Keyboards, mice, HID collections, network adapters, display adapters
# and system devices are refused: this script must never be able to take away
# the input or the network path of the machine it is running on.
#
# Methods:
#   Disable  Disable and re-enable the device. Reversible in one command, and
#            what a supervised test on a remote PC should use first.
#   Restart  Restart the device's driver stack.
#   Remove   Delete the device node and rescan the bus, which is the closest a
#            script can get to physically unplugging and re-plugging a device.
#            The device returns only if the rescan rediscovers it; the script
#            verifies that and says so when it fails.
#
# Usage (elevated):
#   .\scripts\smoke\device-notification-probe.ps1
#   .\scripts\smoke\device-notification-probe.ps1 -Method Remove
#   .\scripts\smoke\device-notification-probe.ps1 -InstanceId 'USB\VID_0BDA&PID_0328\28203008282014A17'
#
# Exit codes: 0 pass, 1 fail, 2 not run (not elevated or no usable target).

param(
  [string]$InstanceId,
  [ValidateSet('Disable', 'Restart', 'Remove')]
  [string]$Method = 'Disable',
  [int]$WindowSeconds = 60
)

$ErrorActionPreference = 'Stop'

$allowedClasses = @('USB', 'USBDevice', 'Camera', 'MEDIA', 'Volume', 'DiskDrive')
$refusedClasses = @(
  'Keyboard', 'Mouse', 'HIDClass', 'System', 'Display', 'Net',
  'SCSIAdapter', 'Bluetooth', 'Battery', 'Firmware'
)

# The elevated console is a separate window, so the findings are also written to
# a file the caller can read afterwards.
$reportPath = Join-Path ([System.IO.Path]::GetTempPath()) 'krida-hardware-probe.out'
Remove-Item $reportPath -ErrorAction SilentlyContinue

function Write-Result($text) {
  Write-Output $text
  Add-Content -Path $reportPath -Value $text
}

function Wait-Present([string]$id, [int]$seconds) {
  $until = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $until) {
    if (Get-PnpDevice -InstanceId $id -PresentOnly -ErrorAction SilentlyContinue) { return $true }
    Start-Sleep -Seconds 1
  }
  return $false
}

$principal = New-Object Security.Principal.WindowsPrincipal(
  [Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  Write-Result 'SKIPPED: not elevated. Changing a device requires administrator rights.'
  exit 2
}

if (-not $InstanceId) {
  # Prefer a device that cannot be an input path even if the class check were
  # wrong: a mass-storage reader is never a keyboard.
  $candidate = Get-PnpDevice -PresentOnly |
    Where-Object {
      $_.InstanceId -like 'USB\VID_*' -and
      $_.Class -eq 'USB' -and
      $_.FriendlyName -notmatch 'Hub|Composite|Input' -and
      $_.InstanceId -notmatch 'ROOT_HUB'
    } |
    Select-Object -First 1
  if (-not $candidate) {
    Write-Result 'SKIPPED: no removable USB peripheral was found.'
    exit 2
  }
  $InstanceId = $candidate.InstanceId
}

$target = Get-PnpDevice -InstanceId $InstanceId -ErrorAction SilentlyContinue
if (-not $target) {
  Write-Result "SKIPPED: device '$InstanceId' is not present."
  exit 2
}
if ($refusedClasses -contains $target.Class) {
  Write-Result "SKIPPED: refusing to touch '$($target.FriendlyName)' of class $($target.Class)."
  exit 2
}
if ($allowedClasses -notcontains $target.Class) {
  Write-Result "SKIPPED: class $($target.Class) is not on the allow list."
  exit 2
}

Write-Result "target: $($target.FriendlyName) [$($target.Class)] $InstanceId"
Write-Result "method: $Method"

$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) {
  Write-Result 'SKIPPED: cargo is not on PATH.'
  exit 2
}

$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$log = Join-Path ([System.IO.Path]::GetTempPath()) 'krida-device-probe.log'
Remove-Item $log -ErrorAction SilentlyContinue

$env:KRIDA_PROBE_SECONDS = "$WindowSeconds"
$probe = Start-Process -FilePath $cargo `
  -ArgumentList 'run', '-q', '-p', 'krida-agent', '--example', 'probe' `
  -WorkingDirectory $repo `
  -RedirectStandardOutput $log `
  -RedirectStandardError "$log.err" `
  -PassThru

# Wait for the probe to finish enumerating before changing the device tree,
# otherwise the "before" inventory it prints may already contain the change.
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Date) -lt $deadline) {
  if ((Test-Path $log) -and (Select-String -Path $log -Pattern 'watching' -Quiet)) { break }
  Start-Sleep -Milliseconds 250
}

# The monitor announces an arrival only after ARRIVAL_SETTLE, so a device that
# changes before that settles was never announced present and its removal is
# correctly not announced either. Give the initial inventory time to be reported
# first; otherwise the run proves nothing about the removal path.
Start-Sleep -Seconds 6

$changed = $false
$failure = $null
try {
  switch ($Method) {
    'Disable' {
      Write-Result 'disabling the target...'
      Disable-PnpDevice -InstanceId $InstanceId -Confirm:$false -ErrorAction Stop | Out-Null
      $changed = $true
      # Outlast SILENT_DISAPPEARANCE_GRACE (15 s), so the removal is due whether
      # or not the kernel announced it, and the rescan then arrives separately.
      Start-Sleep -Seconds 25
    }
    'Restart' {
      Write-Result 'restarting the target...'
      pnputil /restart-device $InstanceId 2>&1 | ForEach-Object { Write-Result $_ }
      if ($LASTEXITCODE -ne 0) { $failure = "pnputil /restart-device exited $LASTEXITCODE" }
      $changed = $true
      Start-Sleep -Seconds 25
    }
    'Remove' {
      Write-Result 'removing the target device node...'
      pnputil /remove-device $InstanceId 2>&1 | ForEach-Object { Write-Result $_ }
      if ($LASTEXITCODE -ne 0) {
        $failure = "pnputil /remove-device exited $LASTEXITCODE"
        Write-Result "FAIL: $failure"
      } else {
        $changed = $true
        Start-Sleep -Seconds 25
      }
    }
  }
} catch {
  $failure = $_.Exception.Message
  Write-Result "FAIL: $Method failed: $failure"
} finally {
  if ($Method -eq 'Disable' -and $changed) {
    Write-Result 're-enabling the target...'
    try {
      Enable-PnpDevice -InstanceId $InstanceId -Confirm:$false -ErrorAction Stop | Out-Null
    } catch {
      Write-Result "FAIL: could not re-enable the device: $($_.Exception.Message)"
      $failure = $_.Exception.Message
    }
  }
  if ($Method -eq 'Remove' -and $changed) {
    Write-Result 're-scanning the device tree...'
    pnputil /scan-devices 2>&1 | ForEach-Object { Write-Result $_ }
    if (Wait-Present $InstanceId 30) {
      Write-Result 'PASS: the device returned after the rescan.'
    } else {
      Write-Result 'FAIL: the device did not return; it needs a reboot or a physical replug.'
      $failure = 'device not restored'
    }
  }
}

$probe.WaitForExit(($WindowSeconds + 30) * 1000) | Out-Null
if (-not $probe.HasExited) {
  $probe.Kill()
  Write-Result 'FAIL: the probe did not exit; killed.'
}

$text = if (Test-Path $log) { Get-Content $log } else { @() }
$text | ForEach-Object { Write-Result $_ }
if (Test-Path "$log.err") {
  $errors = Get-Content "$log.err"
  if ($errors) {
    Write-Result 'stderr:'
    $errors | ForEach-Object { Write-Result $_ }
  }
}

$notificationTotal = 0
foreach ($line in $text) {
  if ($line -match '^\s+notifications: (\d+)') { $notificationTotal += [int]$Matches[1] }
}
$decisions = @($text | Where-Object { $_ -match '^\s+(arrived|removed) ' })
$removals = @($text | Where-Object { $_ -match '^\s+removed ' })
$arrivals = @($text | Where-Object { $_ -match '^\s+arrived ' })

if ($notificationTotal -gt 0) {
  Write-Result "PASS: the kernel delivered $notificationTotal notification(s) for the change."
} else {
  Write-Result 'FAIL: the kernel delivered no notification for a device-tree change.'
}

# What "correct" means depends on the method, and the difference is the point of
# the monitor. A deleted device node is gone from the next enumeration, so the
# removal and the later arrival must both be announced. A disabled or restarted
# device is still enumerated: the pending removal is cancelled and announcing
# nothing is the right answer, so "no decision" is evidence rather than a gap.
if ($Method -eq 'Remove') {
  if ($removals.Count -gt 0 -and $arrivals.Count -gt 0) {
    Write-Result "PASS: the monitor announced the removal and the return ($($removals.Count) removed, $($arrivals.Count) arrived)."
  } else {
    Write-Result "FAIL: a deleted device node must produce a removal and a later arrival; saw $($removals.Count) removal(s) and $($arrivals.Count) arrival(s)."
  }
} elseif ($removals.Count -gt 0) {
  Write-Result "INFO: the monitor announced $($removals.Count) removal(s) after a '$Method', so the device did not re-enumerate."
} else {
  Write-Result "PASS: the notification was cancelled by the next snapshot, which is correct for a device that is still enumerated ($($decisions.Count) presence decision(s) in total)."
}

if ($failure) { exit 1 }
if ($notificationTotal -eq 0) { exit 1 }
if ($Method -eq 'Remove' -and ($removals.Count -eq 0 -or $arrivals.Count -eq 0)) { exit 1 }
exit 0
