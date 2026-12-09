# Provisions a throwaway agent and prints the values the load generator needs.
#
# Credentials come from the environment, never from this file: a script that
# carries a working password is a credential in the repository.
#
#   $env:KRIDA_OWNER_EMAIL = 'owner@krida.local'
#   $env:KRIDA_OWNER_PASSWORD = '<the password you gave krida-bootstrap>'
if (-not $env:KRIDA_OWNER_EMAIL -or -not $env:KRIDA_OWNER_PASSWORD) {
  Write-Output 'SKIPPED: set KRIDA_OWNER_EMAIL and KRIDA_OWNER_PASSWORD to run this script'
  exit 2
}

$base = 'http://127.0.0.1:8080/api/v1'
$s = New-Object Microsoft.PowerShell.Commands.WebRequestSession
$loginBody = @{ email = $env:KRIDA_OWNER_EMAIL; password = $env:KRIDA_OWNER_PASSWORD } | ConvertTo-Json -Compress
Invoke-WebRequest -Uri "$base/auth/login" -Method Post -UseBasicParsing -ContentType 'application/json' -Body $loginBody -WebSession $s | Out-Null
$tok = (Invoke-WebRequest -Uri "$base/enrollment-tokens" -Method Post -UseBasicParsing -WebSession $s -ContentType 'application/json' -Body '{"label":"load","hours":1}').Content | ConvertFrom-Json
$registerBody = @{
  protocol_version = 1
  enrollment_token = $tok.token
  machine_name     = 'LOAD-PC'
  os_version       = 'Windows 11'
  agent_version    = '0.1.0'
} | ConvertTo-Json -Compress
$reg = (Invoke-WebRequest -Uri "$base/agent/register" -Method Post -UseBasicParsing -ContentType 'application/json' -Body $registerBody).Content | ConvertFrom-Json
$cookie = $s.Cookies.GetCookies('http://127.0.0.1:8080')['krida_session'].Value
Write-Output ("CRED=" + $reg.credential)
Write-Output ("PC=" + $reg.pc_id)
Write-Output ("COOKIE=krida_session=" + $cookie)