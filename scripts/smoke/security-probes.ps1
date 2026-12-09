$ErrorActionPreference = 'Stop'
$base = 'http://127.0.0.1:8080/api/v1'
$run = (Get-Date -Format 'HHmmss')
$results = New-Object System.Collections.ArrayList
function Say($m) { [void]$results.Add($m); Write-Output $m }
function Status([string]$method, [string]$uri, $headers, $body, $session) {
  $p = @{ Uri = $uri; Method = $method; UseBasicParsing = $true }
  if ($headers) { $p.Headers = $headers }
  if ($body) { $p.Body = $body; $p.ContentType = 'application/json' }
  if ($session) { $p.WebSession = $session }
  try { $r = Invoke-WebRequest @p; return [int]$r.StatusCode } catch { return [int]$_.Exception.Response.StatusCode }
}

# --- Login throttle ---
# The throttle is per-account and this bucket outlives the process, so the
# probe uses an address that has never logged in. Probing the real owner here
# would lock the owner out of the next functional run.
$victim = "throttle-probe-$run@krida.local"
$blocked = 0
for ($i = 1; $i -le 7; $i++) {
  $code = Status 'POST' "$base/auth/login" $null ('{"email":"' + $victim + '","password":"bad-password-value"}') $null
  # 401 is 'wrong password' and 429 is 'too many attempts'. The probe asserts
  # that the throttle eventually engages, not which attempt crosses it.
  if ($code -eq 429) { $blocked = $i; break }
}
if ($blocked -gt 0) { Say "PASS login throttle engaged at attempt $blocked" } else { Say 'FAIL login throttle never engaged in 7 attempts' }

# --- CSRF-ish: cross-site request without a session cookie ---
$cross = Status 'POST' "$base/enrollment-tokens" @{ Origin = 'http://evil.test' } '{"label":"x"}' $null
if ($cross -eq 401) { Say 'PASS cross-site POST without cookie -> 401' } else { Say "FAIL cross-site POST without cookie -> $cross" }

# --- Security headers ---
$h = (Invoke-WebRequest -Uri 'http://127.0.0.1:8080/healthz' -UseBasicParsing).Headers
$csp = $h['Content-Security-Policy']; $xcto = $h['X-Content-Type-Options']; $xfo = $h['X-Frame-Options']
$rp = $h['Referrer-Policy']; $cc = $h['Cache-Control']
if ($xcto -eq 'nosniff' -and $xfo -eq 'DENY' -and $csp -and $rp -eq 'no-referrer' -and $cc -eq 'no-store') {
  Say 'PASS security headers on /healthz'
} else {
  Say ("FAIL security headers -> CSP=[$csp] XCTO=[$xcto] XFO=[$xfo] RP=[$rp] Cache=[$cc]")
}

$results -join "`n"