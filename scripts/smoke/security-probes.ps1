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

# --- Stage 11: HSTS is only truthful over TLS ---
# This probe runs against a plaintext listener. Advertising HSTS there would
# tell the browser to refuse the only address the venue has.
if ($h['Strict-Transport-Security']) {
  Say "FAIL HSTS advertised on a plaintext listener: $($h['Strict-Transport-Security'])"
} else {
  Say 'PASS no HSTS on a plaintext listener'
}

# --- Stage 11: a cookie is not a live-socket ticket ---
# curl is used because PowerShell refuses to set the upgrade headers.
$code = curl.exe -s -o NUL -w "%{http_code}" -H "Connection: Upgrade" -H "Upgrade: websocket" `
  -H "Sec-WebSocket-Version: 13" -H "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==" `
  'http://127.0.0.1:8080/api/v1/ws'
if ($code -eq '401') { Say 'PASS websocket handshake without a ticket -> 401' } else { Say "FAIL websocket handshake without a ticket -> $code" }

# --- Stage 11: the body cap refuses before reading ---
$big = Join-Path $env:TEMP "krida-oversized-$run.json"
Set-Content -Path $big -Value ('{"email":"' + ('x' * (600 * 1024)) + '","password":"irrelevant"}') -Encoding ascii -NoNewline
$code = curl.exe -s -o NUL -w "%{http_code}" -H "Content-Type: application/json" --data-binary "@$big" `
  'http://127.0.0.1:8080/api/v1/auth/login'
Remove-Item $big -ErrorAction SilentlyContinue
if ($code -eq '413') { Say 'PASS oversized body -> 413' } else { Say "FAIL oversized body -> $code" }

# --- Stage 11: one address cannot spend the API budget in a burst ---
# The limiter is per address and the budget is 10 logins a minute, so a plain
# loop of 12 attempts on one address must end in 429 regardless of the account.
$limitedAt = 0
for ($i = 1; $i -le 12; $i++) {
  $code = Status 'POST' "$base/auth/login" $null ('{"email":"flood-probe-$run@krida.local","password":"bad-password-value"}') $null
  if ($code -eq 429) { $limitedAt = $i; break }
}
if ($limitedAt -gt 0) { Say "PASS per-address login budget engaged at attempt $limitedAt" } else { Say 'FAIL per-address login budget never engaged in 12 attempts' }

# --- Stage 11: the liveness probe is outside every budget ---
for ($i = 1; $i -le 5; $i++) {
  $code = Status 'GET' 'http://127.0.0.1:8080/healthz' $null $null $null
  if ($code -ne 200) { Say "FAIL /healthz answered $code while the login budget was spent"; break }
}
if ($i -gt 5) { Say 'PASS /healthz still answers after the budget is spent' }

$results -join "`n"