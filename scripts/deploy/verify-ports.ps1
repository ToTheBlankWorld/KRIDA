#requires -Version 5.1
<#
.SYNOPSIS
    Verifies the deployed KRIDA port set by enumerating sockets and firewall rules.

.DESCRIPTION
    The deployment contract is:

    - krida-server listens on the configured HTTPS port (default 8443) on the
      venue interface; no other listening socket belongs to krida-server.exe;
    - PostgreSQL listens on loopback only (5432 by default), never on a
      routable address;
    - krida-agent.exe listens on nothing;
    - every enabled inbound allow rule that covers TCP 8443 or names
      krida-server.exe is restricted to a non-Any remote address and to
      krida-server.exe; no enabled inbound allow rule opens PostgreSQL TCP 5432.

    This script reads the live state (Get-NetTCPConnection, Get-NetFirewallRule,
    Get-NetFirewallPortFilter, Get-NetFirewallAddressFilter,
    Get-NetFirewallApplicationFilter, Get-Process) and fails on a violation.
    Run it elevated so every firewall filter and process owner is visible.

.PARAMETER ServerPort
    HTTPS port the server should be listening on. Defaults to 8443.

.PARAMETER DatabasePort
    PostgreSQL port expected on loopback. Defaults to 5432.

.PARAMETER ServerExe
    Installed server executable the firewall rules must name. Defaults to
    C:\Program Files\KRIDA Server\krida-server.exe.

.PARAMETER ReportPath
    Transcript path.
#>
[CmdletBinding()]
param(
    [int]$ServerPort = 8443,
    [int]$DatabasePort = 5432,
    [string]$ServerExe = (Join-Path $env:ProgramFiles 'KRIDA Server\krida-server.exe'),
    [string]$ReportPath = (Join-Path $env:TEMP 'krida-port-verification.log'),
    [switch]$SkipProcessChecks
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
function Assert-True {
    param([bool]$Condition, [string]$Message, [string]$Detail)
    if ($Condition) { Write-Report "PASS $Message" }
    else {
        if ($Detail) { $Message = "$Message ($Detail)" }
        $script:failures.Add($Message) | Out-Null
        Write-Report "FAIL $Message"
    }
}
function Test-PortFilterCovers {
    param($PortFilter, [int]$Port)
    if ($null -eq $PortFilter) { return $false }
    foreach ($value in @($PortFilter.LocalPort)) {
        $text = [string]$value
        if ($text -eq "$Port") { return $true }
        $range = [regex]::Match($text, '^(\d+)-(\d+)$')
        if ($range.Success) {
            $start = [int]$range.Groups[1].Value
            $end = [int]$range.Groups[2].Value
            if ($Port -ge $start -and $Port -le $end) { return $true }
        }
    }
    return $false
}

Remove-Item -LiteralPath $ReportPath -ErrorAction SilentlyContinue
Write-Report 'KRIDA port and firewall verification'
Write-Report ("date = {0}" -f (Get-Date).ToString('o'))
Write-Report ("expected = TCP {0} (krida-server HTTPS), TCP {1} (PostgreSQL loopback)" -f $ServerPort, $DatabasePort)

Step "listening sockets on TCP $ServerPort and TCP $DatabasePort"
$sockets = @(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue |
    Where-Object { $_.LocalPort -eq $ServerPort -or $_.LocalPort -eq $DatabasePort })
foreach ($socket in $sockets) {
    $proc = Get-Process -Id $socket.OwningProcess -ErrorAction SilentlyContinue
    Write-Report ("  {0}:{1} pid={2} process={3}" -f $socket.LocalAddress, $socket.LocalPort,
        $socket.OwningProcess, $(if ($proc) { $proc.ProcessName } else { '?' }))
}

$serverSockets = @($sockets | Where-Object { $_.LocalPort -eq $ServerPort })
Assert-True ($serverSockets.Count -gt 0) "something is listening on TCP $ServerPort"
if ($serverSockets.Count -gt 0) {
    if (-not $SkipProcessChecks) {
        $owners = @($serverSockets | ForEach-Object {
            (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName
        })
        Assert-True (@($owners | Where-Object { $_ -ne 'krida-server' }).Count -eq 0 -and $owners.Count -gt 0) `
            "TCP $ServerPort is owned only by krida-server" ("owners=$($owners -join ',')")
    }
}

$dbSockets = @($sockets | Where-Object { $_.LocalPort -eq $DatabasePort })
Assert-True ($dbSockets.Count -gt 0) "PostgreSQL is listening on TCP $DatabasePort"
if ($dbSockets.Count -gt 0) {
    $routable = @($dbSockets | Where-Object {
        $_.LocalAddress -notin @('127.0.0.1', '::1') })
    Assert-True ($routable.Count -eq 0) "TCP $DatabasePort listens on loopback only" `
        ("addresses=" + (($routable | ForEach-Object { $_.LocalAddress }) -join ','))
}

Step 'all listening sockets owned by KRIDA binaries'
$kridaSockets = @(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | ForEach-Object {
    $proc = Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue
    if ($proc -and $proc.ProcessName -in @('krida-server', 'krida-agent')) {
        [pscustomobject]@{ Process = $proc.ProcessName; Address = $_.LocalAddress; Port = $_.LocalPort }
    }
})
foreach ($entry in $kridaSockets) {
    Write-Report ("  {0} listening {1}:{2}" -f $entry.Process, $entry.Address, $entry.Port)
}
$agentSockets = @($kridaSockets | Where-Object { $_.Process -eq 'krida-agent' })
Assert-True ($agentSockets.Count -eq 0) 'krida-agent has no listening socket' `
    ("count=$($agentSockets.Count)")
$serverListeners = @($kridaSockets | Where-Object { $_.Process -eq 'krida-server' })
$otherServerPorts = @($serverListeners | Where-Object { $_.Port -ne $ServerPort })
Assert-True ($otherServerPorts.Count -eq 0) 'krida-server opens only the HTTPS port' `
    ("ports=" + (($otherServerPorts | ForEach-Object { $_.Port }) -join ','))

Step "inbound firewall allow rules covering TCP $ServerPort or krida-server.exe"
# One bulk read of each filter table is much faster than one CIM query per
# rule, and the InstanceID joins back to the rule's Name.
$portFilters = @{}
Get-NetFirewallPortFilter -ErrorAction Stop | ForEach-Object { $portFilters[$_.InstanceID] = $_ }
$addressFilters = @{}
Get-NetFirewallAddressFilter -ErrorAction Stop | ForEach-Object { $addressFilters[$_.InstanceID] = $_ }
$appFilters = @{}
Get-NetFirewallApplicationFilter -ErrorAction Stop | ForEach-Object { $appFilters[$_.InstanceID] = $_ }
$normalizedExe = $ServerExe.ToLowerInvariant()
$allAllow = @(Get-NetFirewallRule -Direction Inbound -Action Allow -Enabled True -ErrorAction Stop)
$serverRules = @()
$dbRules = @()
foreach ($rule in $allAllow) {
    $pf = $portFilters[$rule.Name]
    $af = $addressFilters[$rule.Name]
    $app = [string]($appFilters[$rule.Name].Program)
    if ($null -eq $pf) { continue }
    $isTcpServerPort = ($pf.Protocol -eq 'TCP' -and (Test-PortFilterCovers $pf $ServerPort))
    $isServerApp = ($app.Length -gt 0 -and $app.ToLowerInvariant() -eq $normalizedExe)
    if ($isTcpServerPort -or $isServerApp) {
        $serverRules += [pscustomobject]@{
            Name = $rule.Name
            DisplayName = $rule.DisplayName
            LocalPort = (@($pf.LocalPort) -join ',')
            RemoteAddress = (@($af.RemoteAddress) -join ',')
            Program = $app
            Profile = [string]$rule.Profile
            IsServerApp = $isServerApp
        }
    }
    $isTcpDbPort = ($pf.Protocol -eq 'TCP' -and (Test-PortFilterCovers $pf $DatabasePort))
    if ($isTcpDbPort) {
        $dbRules += [pscustomobject]@{
            Name = $rule.Name
            DisplayName = $rule.DisplayName
            RemoteAddress = (@($af.RemoteAddress) -join ',')
            Program = $app
        }
    }
}
foreach ($entry in $serverRules) {
    Write-Report ("  rule={0} display={1} port={2} remote={3} app={4} profile={5}" -f
        $entry.Name, $entry.DisplayName, $entry.LocalPort, $entry.RemoteAddress,
        $entry.Program, $entry.Profile)
}
Assert-True ($serverRules.Count -ge 1) "an enabled inbound allow rule exists for TCP $ServerPort"
$wideRemote = @($serverRules | Where-Object {
    $remotes = @($_.RemoteAddress -split ',')
    ($remotes -contains 'Any') -or ($remotes -contains '*') -or ($remotes -contains '')
})
Assert-True ($wideRemote.Count -eq 0) "every TCP $ServerPort / krida-server rule is limited to a remote scope" `
    ("rules=" + (($wideRemote | ForEach-Object { $_.DisplayName }) -join ','))
$wrongProgram = @($serverRules | Where-Object { -not $_.IsServerApp })
Assert-True ($wrongProgram.Count -eq 0) "every rule for TCP $ServerPort names $ServerExe" `
    ("rules=" + (($wrongProgram | ForEach-Object { $_.DisplayName }) -join ','))

Step "inbound firewall allow rules covering TCP $DatabasePort"
foreach ($entry in $dbRules) {
    Write-Report ("  rule={0} display={1} remote={2} app={3}" -f
        $entry.Name, $entry.DisplayName, $entry.RemoteAddress, $entry.Program)
}
Assert-True ($dbRules.Count -eq 0) "no enabled inbound allow rule opens PostgreSQL TCP $DatabasePort"

Write-Report ''
if ($script:failures.Count -gt 0) {
    Write-Report ("RESULT FAILED ({0} failure(s))" -f $script:failures.Count)
    foreach ($failure in $script:failures) { Write-Report "  - $failure" }
    exit 1
}
Write-Report 'RESULT PASSED'
exit 0
