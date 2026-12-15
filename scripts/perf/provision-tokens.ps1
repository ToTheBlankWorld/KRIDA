# Provisions single-use enrolment tokens for the load simulator.
#
# Credentials come from the environment, never from this file:
#   $env:KRIDA_OWNER_EMAIL = 'owner@krida.local'
#   $env:KRIDA_OWNER_PASSWORD = '<password>'
#
# -Insecure disables TLS verification for curl.exe and exists only for a
# throwaway loopback server with a self-signed certificate. On a real venue LAN
# the certificate is signed by the venue CA and -Insecure is omitted.
param(
  [string]$Base = 'https://127.0.0.1:18443',
  [int]$Agents = 10,
  [Parameter(Mandatory = $true)][string]$Output,
  [string]$Label = 'load',
  [int]$Hours = 1,
  [switch]$Insecure
)

if (-not $env:KRIDA_OWNER_EMAIL -or -not $env:KRIDA_OWNER_PASSWORD) {
  Write-Output 'SKIPPED: set KRIDA_OWNER_EMAIL and KRIDA_OWNER_PASSWORD'
  exit 2
}

$curl = (Get-Command curl.exe -ErrorAction SilentlyContinue).Source
if (-not $curl) {
  Write-Output 'FAILED: curl.exe is required for the TLS login helper'
  exit 2
}

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("krida-provision-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $work | Out-Null
$utf8 = [System.Text.UTF8Encoding]::new($false)
$common = @('-s', '--fail-with-body', '-H', 'Content-Type: application/json')
if ($Insecure) { $common = @('-k') + $common }

try {
  $jar = Join-Path $work 'cookies.txt'
  $loginFile = Join-Path $work 'login.json'
  $loginBody = @{ email = $env:KRIDA_OWNER_EMAIL; password = $env:KRIDA_OWNER_PASSWORD } | ConvertTo-Json -Compress
  [System.IO.File]::WriteAllText($loginFile, $loginBody, $utf8)
  $login = & $curl @common -c $jar --data-binary "@$loginFile" "$Base/api/v1/auth/login"
  if ($LASTEXITCODE -ne 0) {
    Write-Output "FAILED: login returned exit $LASTEXITCODE"
    exit 1
  }

  $tokenFile = Join-Path $work 'token.json'
  $tokenBody = @{ label = $Label; hours = $Hours } | ConvertTo-Json -Compress
  [System.IO.File]::WriteAllText($tokenFile, $tokenBody, $utf8)

  $lines = New-Object System.Collections.Generic.List[string]
  for ($i = 0; $i -lt $Agents; $i++) {
    $response = & $curl @common -b $jar --data-binary "@$tokenFile" "$Base/api/v1/enrollment-tokens"
    if ($LASTEXITCODE -ne 0) {
      Write-Output "FAILED: token $i returned exit $LASTEXITCODE"
      exit 1
    }
    $token = ($response | ConvertFrom-Json).token
    if (-not $token) {
      Write-Output "FAILED: token $i response had no token"
      exit 1
    }
    $lines.Add($token)
  }
  $parent = Split-Path -Parent $Output
  if ($parent -and -not (Test-Path $parent)) {
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
  }
  [System.IO.File]::WriteAllText($Output, (($lines -join "`n") + "`n"), $utf8)
  Write-Output "provisioned $Agents token(s) to $Output"
}
finally {
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
