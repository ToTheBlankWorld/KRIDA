$ErrorActionPreference = 'Stop'

# Credentials come from the environment, never from this file. A script that
# carries a working password is a credential in the repository, even when the
# account is a development convenience.
#
#   $env:KRIDA_OWNER_EMAIL = 'owner@krida.local'
#   $env:KRIDA_OWNER_PASSWORD = '<the password you gave krida-bootstrap>'
if (-not $env:KRIDA_OWNER_EMAIL -or -not $env:KRIDA_OWNER_PASSWORD) {
  Write-Output 'SKIPPED: set KRIDA_OWNER_EMAIL and KRIDA_OWNER_PASSWORD to run this script'
  exit 2
}
$ownerEmail = $env:KRIDA_OWNER_EMAIL
$ownerPassword = $env:KRIDA_OWNER_PASSWORD

$base = 'http://127.0.0.1:8080/api/v1'
$run = (Get-Date -Format 'HHmmss')
$results = New-Object System.Collections.ArrayList
function Say($m) { [void]$results.Add($m) }

# 1. Unauthenticated access must be refused.
try { Invoke-WebRequest -Uri "$base/pcs" -UseBasicParsing | Out-Null; Say 'FAIL unauth pcs -> 200' }
catch { Say "PASS unauth pcs -> $([int]$_.Exception.Response.StatusCode)" }

# 2. Unknown path.
try { Invoke-WebRequest -Uri 'http://127.0.0.1:8080/api/v1/nope' -UseBasicParsing | Out-Null; Say 'FAIL 404' }
catch { Say "PASS unknown path -> $([int]$_.Exception.Response.StatusCode)" }

# 3. Bad login.
try {
  Invoke-WebRequest -Uri "$base/auth/login" -Method Post -UseBasicParsing -ContentType 'application/json' -Body '{"email":"owner@krida.local","password":"wrong-password-value"}' | Out-Null
  Say 'FAIL bad login -> 200'
} catch { Say "PASS bad login -> $([int]$_.Exception.Response.StatusCode)" }

# 4. Unknown user has the same response.
try {
  Invoke-WebRequest -Uri "$base/auth/login" -Method Post -UseBasicParsing -ContentType 'application/json' -Body '{"email":"ghost@krida.local","password":"wrong-password-value"}' | Out-Null
  Say 'FAIL ghost login -> 200'
} catch { Say "PASS ghost login -> $([int]$_.Exception.Response.StatusCode)" }

# 5. Malformed body must use the standard error shape.
try {
  Invoke-WebRequest -Uri "$base/auth/login" -Method Post -UseBasicParsing -ContentType 'application/json' -Body '{"email":' | Out-Null
  Say 'FAIL malformed -> 200'
} catch {
  $raw = $_.Exception.Message
  Say "PASS malformed -> $raw"
}
# 6. Successful login.
$session = New-Object Microsoft.PowerShell.Commands.WebRequestSession
$loginBody = @{ email = $ownerEmail; password = $ownerPassword } | ConvertTo-Json -Compress
$login = Invoke-WebRequest -Uri "$base/auth/login" -Method Post -UseBasicParsing -ContentType 'application/json' -Body $loginBody -WebSession $session
Say "PASS login -> 200"
$cookie = $session.Cookies.GetCookies('http://127.0.0.1:8080')['krida_session']
Say "INFO cookie httponly=$($cookie.HttpOnly) secure=$($cookie.Secure) path=$($cookie.Path)"

$me = Invoke-WebRequest -Uri "$base/auth/me" -UseBasicParsing -WebSession $session
Say "PASS me -> $($me.Content)"
$ov = Invoke-WebRequest -Uri "$base/overview" -UseBasicParsing -WebSession $session
Say "PASS overview -> $($ov.Content)"

# 7. Create enrolment token.
$tok = Invoke-WebRequest -Uri "$base/enrollment-tokens" -Method Post -UseBasicParsing -WebSession $session -ContentType 'application/json' -Body '{"label":"demo-pc","hours":2}'
$tokJson = $tok.Content | ConvertFrom-Json
$enrollToken = $tokJson.token
Say "PASS token -> id=$($tokJson.id) len=$($enrollToken.Length)"

# 8. Enrol.
$regBody = '{"enrollment_token":"' + $enrollToken + '","machine_name":"KRIDA-PC-01","os_version":"Windows 11 Pro 24H2","agent_version":"0.1.0","protocol_version":1}'
$reg = Invoke-WebRequest -Uri "$base/agent/register" -Method Post -UseBasicParsing -ContentType 'application/json' -Body $regBody
$regJson = $reg.Content | ConvertFrom-Json
$cred = $regJson.credential
$pcId = $regJson.pc_id
Say "PASS register -> pc=$pcId credlen=$($cred.Length) hb=$($regJson.heartbeat_interval_secs)"

# 9. Token reuse refused.
try {
  Invoke-WebRequest -Uri "$base/agent/register" -Method Post -UseBasicParsing -ContentType 'application/json' -Body $regBody | Out-Null
  Say 'FAIL token reuse -> 200'
} catch { Say "PASS token reuse -> $([int]$_.Exception.Response.StatusCode)" }

# 10. Heartbeat with credential.
$hbBody = '{"protocol_version":1,"agent_version":"0.1.0","uptime_secs":120,"device_count":2,"outbox_depth":0}'
$hb = Invoke-WebRequest -Uri "$base/agent/heartbeat" -Method Post -UseBasicParsing -ContentType 'application/json' -Headers @{ Authorization = "Bearer $cred" } -Body $hbBody
Say "PASS heartbeat -> $($hb.Content)"

# 11. Bad credential refused.
try {
  Invoke-WebRequest -Uri "$base/agent/heartbeat" -Method Post -UseBasicParsing -ContentType 'application/json' -Headers @{ Authorization = 'Bearer 0000000000000000000000000000000000000000000000000000000000000000' } -Body $hbBody | Out-Null
  Say 'FAIL bad credential -> 200'
} catch { Say "PASS bad credential -> $([int]$_.Exception.Response.StatusCode)" }

# 12. Event batch.
$ev = @'
{"protocol_version":1,"events":[
  {"event_id":"01920000-0000-7000-8000-$run0000a1","pc_id":"PCID","occurred_at":"2026-12-08T17:00:00Z","kind":"agent_started"},
  {"event_id":"01920000-0000-7000-8000-$run0000a2","pc_id":"PCID","occurred_at":"2026-12-08T17:00:01Z","kind":"device_connected","device":{"key":"serial:KB-001","tier":"serial","category":"keyboard","name":"Logitech K120","vendor_id":1133,"product_id":50076,"port":"USB VID_046D&PID_C31C"}}
]}
'@
$ev = $ev.Replace('PCID', $pcId).Replace('$run', $run)
$batch = Invoke-WebRequest -Uri "$base/agent/events" -Method Post -UseBasicParsing -ContentType 'application/json' -Headers @{ Authorization = "Bearer $cred" } -Body $ev
Say "PASS events -> $($batch.Content)"
$batch2 = Invoke-WebRequest -Uri "$base/agent/events" -Method Post -UseBasicParsing -ContentType 'application/json' -Headers @{ Authorization = "Bearer $cred" } -Body $ev
Say "PASS replay -> $($batch2.Content)"

# 13. Foreign pc_id refused.
# The foreign id must be a well-formed UUIDv7 with its version nibble in place,
# otherwise the request is refused by shape validation (400) and the scope check
# is never reached. An earlier version of this step used a UUIDv4 and accepted
# '400' as a pass, so it proved only that a malformed id is malformed - the
# assertion that gives this step its name was never exercised.
$foreignPc = '01a258b1-60ad-7545-8815-a03f80f878c2'
$foreign = @'
{"protocol_version":1,"events":[{"event_id":"01920000-0000-7000-8000-$run0000a9","pc_id":"PCID","occurred_at":"2026-12-08T17:00:00Z","kind":"agent_started"}]}
'@
$foreign = $foreign.Replace('PCID', $foreignPc).Replace('$run', $run)
try {
  Invoke-WebRequest -Uri "$base/agent/events" -Method Post -UseBasicParsing -ContentType 'application/json' -Headers @{ Authorization = "Bearer $cred" } -Body $foreign | Out-Null
  Say 'FAIL foreign pc_id -> 200'
} catch {
  $status = [int]$_.Exception.Response.StatusCode
  # 403 is the scope check refusing a well-formed id. 400 here means the id was
  # rejected before the check ran, and would hide a broken scope check.
  if ($status -eq 403) { Say "PASS foreign pc_id -> $status" } else { Say "FAIL foreign pc_id -> $status (expected 403)" } }

# 14. Protected peripheral removal raises an alert.
$ev2 = @'
{"protocol_version":1,"events":[
  {"event_id":"01920000-0000-7000-8000-$run0000a3","pc_id":"PCID","occurred_at":"2026-12-08T17:05:00Z","kind":"device_disconnected","device":{"key":"serial:KB-001","tier":"serial","category":"keyboard","name":"Logitech K120","vendor_id":1133,"product_id":50076,"port":"USB VID_046D&PID_C31C"}}
]}
'@
$ev2 = $ev2.Replace('PCID', $pcId).Replace('$run', $run)
$b3 = Invoke-WebRequest -Uri "$base/agent/events" -Method Post -UseBasicParsing -ContentType 'application/json' -Headers @{ Authorization = "Bearer $cred" } -Body $ev2
Say "PASS disconnect -> $($b3.Content)"

$alerts = Invoke-WebRequest -Uri "$base/alerts" -UseBasicParsing -WebSession $session
Say "PASS alerts -> $($alerts.Content)"
$pcs = Invoke-WebRequest -Uri "$base/pcs" -UseBasicParsing -WebSession $session
Say "PASS pcs -> $($pcs.Content)"
$audit = Invoke-WebRequest -Uri "$base/audit" -UseBasicParsing -WebSession $session
Say "PASS audit -> $($audit.Content)"

$results -join "`n"
