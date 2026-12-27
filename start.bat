@echo off
setlocal EnableExtensions EnableDelayedExpansion
title KRIDA - Local Development Stack
cd /d "%~dp0"

rem ============================================================================
rem  KRIDA one-click local stack for Windows development
rem
rem  Double-click start.bat to:
rem    1. check prerequisites (Docker Desktop, cargo, Node.js 22+, pnpm, curl)
rem    2. start PostgreSQL 16 via deploy\dev\docker-compose.yml
rem    3. build release binaries (cargo build --workspace --release) if needed
rem    4. install/build the web dashboard (pnpm) if needed
rem    5. start krida-server (HTTP loopback + built dashboard at web\dist)
rem    6. create a local owner account on first run and start a local agent
rem       (krida-agent console) that enrols with a one-time token and reports
rem       this PC to the dashboard (disable with: set KRIDA_START_AGENT=0)
rem    7. open the dashboard in the default browser and print status
rem
rem  Stop while the launcher window is open: press any key.
rem  Stop later: run "start.bat stop" from this folder.
rem ============================================================================

set "ROOT=%CD%"
set "RUNTIME=%ROOT%\target\dev-run"
set "COMPOSE_FILE=%ROOT%\deploy\dev\docker-compose.yml"
set "PG_CONTAINER=krida-postgres-dev"
set "LOCAL_DB=krida_local"
set "DB_USER=krida"
set "DB_URL=postgres://krida:krida_dev_only@127.0.0.1:5432/%LOCAL_DB%"
set "OWNER_EMAIL=owner@krida.local"
set "OWNER_NAME=Venue Owner"
if "%KRIDA_START_PORT%"=="" set "KRIDA_START_PORT=8080"
set "PORT=%KRIDA_START_PORT%"
set "BASE_URL=http://127.0.0.1:%PORT%"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

rem Environment inherited by the PowerShell helper snippets.
set "KRIDA_ROOT=%ROOT%"
set "KRIDA_RUNTIME=%RUNTIME%"
set "KRIDA_START_PORT=%PORT%"
set "PG_CONTAINER=%PG_CONTAINER%"
set "BASE_URL=%BASE_URL%"
set "OWNER_EMAIL=%OWNER_EMAIL%"

if /i "%~1"=="stop" goto :stop_only
if /i "%~1"=="help" goto :usage

call :banner
call :check_running
if errorlevel 1 goto :fail_running
call :check_prereqs
if errorlevel 1 goto :fail
call :prepare_runtime
call :start_database
if errorlevel 1 goto :fail
call :build_project
if errorlevel 1 goto :fail
call :wait_database
if errorlevel 1 goto :fail
call :start_server
if errorlevel 1 goto :fail
call :prepare_owner
if errorlevel 1 goto :fail
call :start_agent
call :print_summary
start "" "%BASE_URL%/"
echo.
echo Press any key to STOP KRIDA ^(server, local agent and PostgreSQL^)...
pause >nul
echo.
echo Stopping KRIDA...
call :stop_stack
echo KRIDA stopped. This window can be closed.
exit /b 0

rem ============================================================================
rem  Entry modes
rem ============================================================================
:banner
echo ============================================================================
echo   KRIDA - Local Development Stack
echo   Server + PostgreSQL + Dashboard + Local Agent
echo ============================================================================
exit /b 0

:usage
call :banner
echo.
echo Usage:
echo   start.bat          Start the full local stack and open the dashboard
echo   start.bat stop     Stop the local server, local agent and PostgreSQL
echo   start.bat help     Show this text
echo.
echo Optional environment variables:
echo   KRIDA_START_PORT   Loopback port for the server and dashboard ^(default 8080^)
echo   KRIDA_START_AGENT  Set to 0 to skip the local agent process
exit /b 0

:stop_only
call :banner
echo Stopping KRIDA...
call :stop_stack
echo KRIDA stopped.
call :pause_if_double_clicked
exit /b 0

:fail_running
echo.
call :pause_if_double_clicked
exit /b 1

:fail
echo.
echo Stopping anything this run started...
call :stop_stack
echo KRIDA failed to start. Read the messages above and the logs in target\dev-run.
call :pause_if_double_clicked
exit /b 1

:pause_if_double_clicked
echo !CMDCMDLINE! | find /i "/c" >nul
if not errorlevel 1 pause
exit /b 0

rem ============================================================================
rem  Checks and preparation
rem ============================================================================
:check_running
if exist "%RUNTIME%\server.pid" (
  set "OLD_PID="
  set /p OLD_PID=<"%RUNTIME%\server.pid"
  if defined OLD_PID (
    tasklist /FI "PID eq !OLD_PID!" /NH 2>nul | findstr /C:" !OLD_PID! " >nul
    if not errorlevel 1 (
      echo KRIDA already appears to be running ^(server PID !OLD_PID!^).
      echo Run "start.bat stop" first to stop it, then run start.bat again.
      exit /b 1
    )
    del /q "%RUNTIME%\server.pid" >nul 2>&1
  )
)
exit /b 0

:check_prereqs
echo [1/7] Checking prerequisites...
set "MISSING="
for %%T in (docker cargo node pnpm curl.exe powershell.exe) do (
  where %%T >nul 2>&1 || set "MISSING=!MISSING! %%T"
)
if defined MISSING (
  echo   ERROR: missing required command^(s^):!MISSING!
  echo   Install them, make sure they are on PATH, then run start.bat again.
  exit /b 1
)
docker info >nul 2>&1
if errorlevel 1 (
  echo   ERROR: Docker Desktop is not running.
  echo   Start Docker Desktop, wait until it is ready, then run start.bat again.
  exit /b 1
)
docker compose version >nul 2>&1
if errorlevel 1 (
  echo   ERROR: "docker compose" is not available. Update Docker Desktop.
  exit /b 1
)
set "NODE_MAJOR=0"
for /f "delims=" %%A in ('node -p "process.versions.node.split('.')[0]"') do set "NODE_MAJOR=%%A"
if !NODE_MAJOR! LSS 22 (
  echo   ERROR: Node.js 22 or newer is required ^(found major version !NODE_MAJOR!^).
  exit /b 1
)
if not exist "%COMPOSE_FILE%" (
  echo   ERROR: %COMPOSE_FILE% is missing. Run start.bat from the KRIDA project root.
  exit /b 1
)
if not exist "%ROOT%\web\package.json" (
  echo   ERROR: web\package.json is missing. Run start.bat from the KRIDA project root.
  exit /b 1
)
if not exist "%ROOT%\Cargo.toml" (
  echo   ERROR: Cargo.toml is missing. Run start.bat from the KRIDA project root.
  exit /b 1
)
echo   Prerequisites OK ^(Docker, cargo, Node.js !NODE_MAJOR!+, pnpm, curl^).
exit /b 0

:prepare_runtime
if not exist "%RUNTIME%" mkdir "%RUNTIME%" >nul 2>&1
if not exist "%RUNTIME%\agent" mkdir "%RUNTIME%\agent" >nul 2>&1
rem Stop a stale local agent from an interrupted earlier run.
powershell -NoProfile -ExecutionPolicy Bypass -Command "$run=Join-Path $env:KRIDA_ROOT 'target\dev-run'; Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'krida-agent.exe' -and $_.CommandLine -like ('*' + $run + '*') } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }" >nul 2>&1
del /q "%RUNTIME%\server.pid" "%RUNTIME%\agent.pid" "%RUNTIME%\enrollment-token.txt" >nul 2>&1
exit /b 0

:start_database
echo [2/7] Starting PostgreSQL container ^(deploy\dev\docker-compose.yml^)...
docker compose -f "%COMPOSE_FILE%" up -d
if errorlevel 1 (
  echo   ERROR: docker compose up failed. See the Docker output above.
  exit /b 1
)
exit /b 0

rem ============================================================================
rem  Builds
rem ============================================================================
:build_project
echo [3/7] Building KRIDA release binaries ^(cargo build --workspace --release^)...
echo       This is incremental and takes a few seconds when already built.
cargo build --workspace --release
if errorlevel 1 (
  echo   ERROR: cargo build failed. Fix the Rust errors above and run start.bat again.
  exit /b 1
)
set "SERVER_EXE=%ROOT%\target\release\krida-server.exe"
set "BOOTSTRAP_EXE=%ROOT%\target\release\krida-bootstrap.exe"
set "AGENT_EXE=%ROOT%\target\release\krida-agent.exe"
set "MISSING_BIN="
for %%B in ("%SERVER_EXE%" "%BOOTSTRAP_EXE%" "%AGENT_EXE%") do (
  if not exist %%B set "MISSING_BIN=!MISSING_BIN! %%~nxB"
)
if defined MISSING_BIN (
  echo   ERROR: expected release binary missing after build:!MISSING_BIN!
  exit /b 1
)
echo       Release binaries are ready.

if not exist "%ROOT%\web\node_modules" (
  echo       Installing dashboard dependencies ^(pnpm install --frozen-lockfile^)...
  pushd "%ROOT%\web"
  call pnpm install --frozen-lockfile
  set "WEB_EXIT=!errorlevel!"
  popd
  if not "!WEB_EXIT!"=="0" (
    echo   ERROR: pnpm install failed. See the output above.
    exit /b 1
  )
)
call :web_build_needed
if errorlevel 1 (
  echo       Building dashboard ^(pnpm build^)...
  pushd "%ROOT%\web"
  call pnpm build
  set "WEB_EXIT=!errorlevel!"
  popd
  if not "!WEB_EXIT!"=="0" (
    echo   ERROR: dashboard build failed. Fix the frontend errors above and run start.bat again.
    exit /b 1
  )
) else (
  echo       Dashboard build is up to date ^(web\dist^).
)
if not exist "%ROOT%\web\dist\index.html" (
  echo   ERROR: web\dist\index.html is missing after the dashboard build.
  exit /b 1
)
exit /b 0

:web_build_needed
powershell -NoProfile -ExecutionPolicy Bypass -Command "$root=$env:KRIDA_ROOT; $index=Join-Path $root 'web\dist\index.html'; if (-not (Test-Path -LiteralPath $index)) { exit 1 }; $built=(Get-Item -LiteralPath $index).LastWriteTimeUtc; $watch=@('web\src','web\public','web\package.json','web\pnpm-lock.yaml','web\webpack.config.cjs','web\index.html','web\tsconfig.json','web\tsconfig.app.json'); $newer=$false; foreach ($rel in $watch) { $p=Join-Path $root $rel; if (Test-Path -LiteralPath $p) { $item=Get-Item -LiteralPath $p; if ($item.PSIsContainer) { if (Get-ChildItem -LiteralPath $p -Recurse -File | Where-Object { $_.LastWriteTimeUtc -gt $built } | Select-Object -First 1) { $newer=$true; break } } elseif ($item.LastWriteTimeUtc -gt $built) { $newer=$true; break } } }; if ($newer) { exit 1 } else { exit 0 }"
exit /b %errorlevel%

rem ============================================================================
rem  Database readiness
rem ============================================================================
:wait_database
echo [4/7] Waiting for PostgreSQL and preparing local database "%LOCAL_DB%"...
powershell -NoProfile -ExecutionPolicy Bypass -Command "$deadline=(Get-Date).AddSeconds(180); while((Get-Date) -lt $deadline){ $s = (& docker inspect --format '{{.State.Health.Status}}' $env:PG_CONTAINER 2>$null); if ($s -eq 'healthy') { exit 0 }; Start-Sleep -Seconds 2 }; exit 1"
if errorlevel 1 (
  echo   ERROR: PostgreSQL did not become healthy in time. Recent container log:
  docker logs %PG_CONTAINER% --tail 25
  exit /b 1
)
docker exec %PG_CONTAINER% psql -U %DB_USER% -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='%LOCAL_DB%'" | findstr /c:"1" >nul
if errorlevel 1 (
  echo       Creating database %LOCAL_DB%...
  docker exec %PG_CONTAINER% createdb -U %DB_USER% %LOCAL_DB%
  if errorlevel 1 (
    echo   ERROR: could not create database %LOCAL_DB% in %PG_CONTAINER%.
    exit /b 1
  )
) else (
  echo       Database %LOCAL_DB% already exists.
)
echo       PostgreSQL is healthy ^(127.0.0.1:5432, database %LOCAL_DB%^).
exit /b 0

rem ============================================================================
rem  Server
rem ============================================================================
:start_server
echo [5/7] Starting KRIDA server on %BASE_URL% ...
powershell -NoProfile -ExecutionPolicy Bypass -Command "if (Get-NetTCPConnection -LocalPort ([int]$env:KRIDA_START_PORT) -State Listen -ErrorAction SilentlyContinue) { exit 1 } else { exit 0 }"
if errorlevel 1 (
  echo   ERROR: port %PORT% is already in use. Stop that process or set KRIDA_START_PORT to a free port.
  exit /b 1
)
set "KRIDA_DATABASE_URL=%DB_URL%"
set "KRIDA_BIND=127.0.0.1:%PORT%"
set "KRIDA_COOKIE_SECURE=false"
set "KRIDA_WEB_DIR=%ROOT%\web\dist"
rem Shorter dev heartbeat keeps the local dashboard responsive; the server
rem advertises this interval to the local agent in its enrolment/heartbeat reply.
set "KRIDA_HEARTBEAT_SECS=5"
set "KRIDA_OFFLINE_AFTER_SECS=15"
set "RUST_LOG=krida_server=info,tower_http=info"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$out=Join-Path $env:KRIDA_RUNTIME 'server.out.log'; $err=Join-Path $env:KRIDA_RUNTIME 'server.err.log'; $p=Start-Process -FilePath (Join-Path $env:KRIDA_ROOT 'target\release\krida-server.exe') -WorkingDirectory $env:KRIDA_ROOT -PassThru -WindowStyle Hidden -RedirectStandardOutput $out -RedirectStandardError $err; Set-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'server.pid') -Value $p.Id -Encoding ASCII; Write-Host ('      server process started (PID ' + $p.Id + ')')"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$url='http://127.0.0.1:' + $env:KRIDA_START_PORT + '/healthz'; $deadline=(Get-Date).AddSeconds(60); while((Get-Date) -lt $deadline){ try { $r=Invoke-WebRequest -UseBasicParsing -Uri $url -TimeoutSec 2; if ($r.StatusCode -eq 200) { exit 0 } } catch {}; Start-Sleep -Milliseconds 500 }; exit 1"
if errorlevel 1 (
  echo   ERROR: the KRIDA server did not become healthy at %BASE_URL%/healthz.
  echo   Recent server logs:
  if exist "%RUNTIME%\server.err.log" powershell -NoProfile -Command "Get-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'server.err.log') -Tail 20 -ErrorAction SilentlyContinue"
  if exist "%RUNTIME%\server.out.log" powershell -NoProfile -Command "Get-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'server.out.log') -Tail 20 -ErrorAction SilentlyContinue"
  exit /b 1
)
echo       KRIDA server is healthy at %BASE_URL%/healthz.
exit /b 0

rem ============================================================================
rem  Owner account
rem ============================================================================
:prepare_owner
echo [6/7] Checking owner account and starting the local agent...
set "USER_COUNT="
for /f "usebackq delims=" %%C in (`docker exec %PG_CONTAINER% psql -U %DB_USER% -d %LOCAL_DB% -tAc "select count(*) from users"`) do set "USER_COUNT=%%C"
if defined USER_COUNT set "USER_COUNT=!USER_COUNT: =!"
if not defined USER_COUNT (
  echo   ERROR: could not read the users table in database %LOCAL_DB%.
  exit /b 1
)
if "!USER_COUNT!"=="0" (
  if not exist "%RUNTIME%\owner-password.txt" (
    powershell -NoProfile -ExecutionPolicy Bypass -Command "$b=New-Object byte[] 18; $rng=[Security.Cryptography.RandomNumberGenerator]::Create(); $rng.GetBytes($b); $pw=[Convert]::ToBase64String($b).Replace('+','').Replace('/','').Replace('=',''); Set-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'owner-password.txt') -Value $pw -Encoding ASCII"
  )
  set "OWNER_PASSWORD="
  set /p OWNER_PASSWORD=<"%RUNTIME%\owner-password.txt"
  set "KRIDA_BOOTSTRAP_EMAIL=%OWNER_EMAIL%"
  set "KRIDA_BOOTSTRAP_PASSWORD=!OWNER_PASSWORD!"
  set "KRIDA_BOOTSTRAP_NAME=%OWNER_NAME%"
  "%BOOTSTRAP_EXE%"
  set "BOOTSTRAP_EXIT=!errorlevel!"
  set "KRIDA_BOOTSTRAP_PASSWORD="
  if not "!BOOTSTRAP_EXIT!"=="0" (
    echo   ERROR: could not create the first owner account.
    exit /b 1
  )
  echo       Owner account created: %OWNER_EMAIL%
) else (
  echo       Owner account already exists in database %LOCAL_DB%.
)
set "OWNER_HAS_PASSWORD=0"
if exist "%RUNTIME%\owner-password.txt" (
  set "OWNER_PASSWORD="
  set /p OWNER_PASSWORD=<"%RUNTIME%\owner-password.txt"
  set "OWNER_HAS_PASSWORD=1"
)
set "OWNER_PASSWORD="
exit /b 0

rem ============================================================================
rem  Local agent (optional; set KRIDA_START_AGENT=0 to skip)
rem ============================================================================
:start_agent
set "AGENT_STATUS=not started"
if "%KRIDA_START_AGENT%"=="0" (
  set "AGENT_STATUS=skipped - KRIDA_START_AGENT=0"
  echo       Local agent skipped ^(KRIDA_START_AGENT=0^).
  exit /b 0
)
if not exist "%AGENT_EXE%" (
  set "AGENT_STATUS=skipped - agent binary missing"
  echo       WARN: krida-agent.exe not found; skipping the local agent.
  exit /b 0
)
if not "!OWNER_HAS_PASSWORD!"=="1" (
  set "AGENT_STATUS=skipped - owner credentials unavailable"
  echo       WARN: owner password unavailable; skipping the local agent.
  exit /b 0
)
set "AGENT_DIR=%RUNTIME%\agent"
set "AGENT_CA=%RUNTIME%\pki\venue-ca.pem"
if not exist "%AGENT_CA%" (
  echo       Generating a local venue CA for the local agent ^(krida-server init^)...
  "%SERVER_EXE%" init "%RUNTIME%\pki" > "%RUNTIME%\pki-init.log" 2>&1
  if errorlevel 1 (
    set "AGENT_STATUS=skipped - PKI init failed"
    echo       WARN: could not generate the local CA; skipping the local agent.
    exit /b 0
  )
)
set "KRIDA_AGENT_HAS_TOKEN=0"
if not exist "%AGENT_DIR%\credential.bin" (
  echo       Issuing a one-time enrolment token for the local agent...
  set "OWNER_PASSWORD="
  set /p OWNER_PASSWORD=<"%RUNTIME%\owner-password.txt"
  powershell -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; try { $base=$env:BASE_URL; $body=@{ email=$env:OWNER_EMAIL; password=$env:OWNER_PASSWORD } | ConvertTo-Json -Compress; $s=Invoke-RestMethod -Method Post -Uri ($base + '/api/v1/auth/login') -ContentType 'application/json' -Body $body -SessionVariable sess; $tok=Invoke-RestMethod -Method Post -Uri ($base + '/api/v1/enrollment-tokens') -ContentType 'application/json' -Body (@{ label='Local dev agent'; hours=24 } | ConvertTo-Json -Compress) -WebSession $sess; Set-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'enrollment-token.txt') -Value $tok.token -Encoding ASCII; exit 0 } catch { Write-Host ('      WARN: ' + $_.Exception.Message); exit 1 }"
  set "OWNER_PASSWORD="
  if errorlevel 1 (
    set "AGENT_STATUS=skipped - enrolment token request failed"
    echo       WARN: could not issue an enrolment token; skipping the local agent.
    exit /b 0
  )
  set "KRIDA_AGENT_HAS_TOKEN=1"
)
set "KRIDA_AGENT_DIR=%AGENT_DIR%"
set "KRIDA_AGENT_CA=%AGENT_CA%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$q=[char]39; $d=($env:KRIDA_AGENT_DIR -replace '\\','/'); $ca=($env:KRIDA_AGENT_CA -replace '\\','/'); $tok=''; if ($env:KRIDA_AGENT_HAS_TOKEN -eq '1') { $tok=(Get-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'enrollment-token.txt') -Raw).Trim() }; if ($tok) { $tl='enrollment_token = ' + $q + $tok + $q } else { $tl='# enrollment_token removed after first enrolment' }; $u=$q + $env:BASE_URL + $q; $lines=@(('data_dir = ' + $q + $d + $q), '', '[presence]', 'arrival_settle_ms = 1500', 'removal_settle_ms = 1500', 'silent_disappearance_grace_ms = 15000', '', '[outbox]', 'max_events = 5000', 'max_age_days = 30', '', '[health]', 'sample_secs = 60', 'disk_warn_free_percent = 10', '', '[logging]', ('level = ' + $q + 'info' + $q), ('directory = ' + $q + 'logs' + $q), 'max_files = 14', '', '[service]', 'reload_secs = 10', '', '[server]', ('url = ' + $u), ('ca_cert = ' + $q + $ca + $q), $tl, 'heartbeat_secs = 5', 'request_timeout_secs = 3', 'batch_size = 50', 'retry_base_secs = 1', 'retry_max_secs = 4', 'rotate_after_hours = 720'); Set-Content -LiteralPath (Join-Path $env:KRIDA_AGENT_DIR 'agent.toml') -Value $lines -Encoding ASCII"
if errorlevel 1 (
  set "AGENT_STATUS=skipped ^(agent config write failed^)"
  echo       WARN: could not write agent.toml; skipping the local agent.
  exit /b 0
)
if exist "%RUNTIME%\agent.pid" del /q "%RUNTIME%\agent.pid" >nul 2>&1
powershell -NoProfile -ExecutionPolicy Bypass -Command "$dq=[char]34; $out=Join-Path $env:KRIDA_RUNTIME 'agent.out.log'; $err=Join-Path $env:KRIDA_RUNTIME 'agent.err.log'; $a=@('console','--data-dir',($dq + $env:KRIDA_AGENT_DIR + $dq)); $p=Start-Process -FilePath (Join-Path $env:KRIDA_ROOT 'target\release\krida-agent.exe') -ArgumentList $a -WorkingDirectory $env:KRIDA_ROOT -PassThru -WindowStyle Hidden -RedirectStandardOutput $out -RedirectStandardError $err; Set-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'agent.pid') -Value $p.Id -Encoding ASCII; Write-Host ('      local agent process started (PID ' + $p.Id + ')')"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$agentPid=[int](Get-Content -LiteralPath (Join-Path $env:KRIDA_RUNTIME 'agent.pid') -Raw).Trim(); $deadline=(Get-Date).AddSeconds(30); while((Get-Date) -lt $deadline){ $p=Get-Process -Id $agentPid -ErrorAction SilentlyContinue; if (-not $p) { exit 1 }; if (Test-Path -LiteralPath (Join-Path $env:KRIDA_AGENT_DIR 'credential.bin')) { exit 0 }; Start-Sleep -Milliseconds 500 }; exit 1"
if errorlevel 1 (
  set "AGENT_STATUS=started but not enrolled - check logs"
  echo       WARN: the local agent did not report an enrolment credential in time.
  echo             See %RUNTIME%\agent.out.log and %RUNTIME%\agent.err.log
  exit /b 0
)
set "AGENT_STATUS=running"
echo       Local agent is enrolled and reporting this PC to the server.
exit /b 0

rem ============================================================================
rem  Summary
rem ============================================================================
:print_summary
set "SERVER_PID="
if exist "%RUNTIME%\server.pid" set /p SERVER_PID=<"%RUNTIME%\server.pid"
set "AGENT_PID="
if exist "%RUNTIME%\agent.pid" set /p AGENT_PID=<"%RUNTIME%\agent.pid"
echo.
echo ============================================================================
echo   KRIDA is running
echo ============================================================================
echo   Dashboard : %BASE_URL%/   ^(served by the KRIDA server from web\dist^)
echo   Server    : krida-server.exe PID %SERVER_PID%
echo               health %BASE_URL%/healthz
echo               logs   target\dev-run\server.out.log, server.err.log
echo   Database  : Docker container %PG_CONTAINER% on 127.0.0.1:5432
echo               database "%LOCAL_DB%"
if "!AGENT_STATUS!"=="running" (
  echo   Local agent: krida-agent.exe PID !AGENT_PID! ^(monitors this PC^)
  echo               data target\dev-run\agent, logs agent.out.log / agent.err.log
  echo               disable on future runs with: set KRIDA_START_AGENT=0
) else (
  echo   Local agent: not started - !AGENT_STATUS!
)
if "!OWNER_HAS_PASSWORD!"=="1" (
  set "OWNER_PASSWORD="
  set /p OWNER_PASSWORD=<"%RUNTIME%\owner-password.txt"
  echo   Login     : !OWNER_EMAIL! / !OWNER_PASSWORD!
  echo               ^(saved in target\dev-run\owner-password.txt^)
) else (
  echo   Login     : an owner already exists in database %LOCAL_DB%;
  echo               use your existing owner credentials.
)
echo.
echo   HOW TO STOP EVERYTHING
echo     - Keep this window open and press any key below: it stops the local
echo       agent, the KRIDA server and the PostgreSQL container.
echo     - If this window was already closed, open a terminal in this folder and run:
echo         start.bat stop
echo       Manual fallback:
echo         taskkill /IM krida-agent.exe /F
echo         taskkill /IM krida-server.exe /F
echo         docker compose -f deploy\dev\docker-compose.yml stop
echo ============================================================================
exit /b 0

rem ============================================================================
rem  Stop helper
rem ============================================================================
:stop_stack
powershell -NoProfile -ExecutionPolicy Bypass -Command "$root=$env:KRIDA_ROOT; $run=Join-Path $root 'target\dev-run'; $server=Join-Path $root 'target\release\krida-server.exe'; Get-CimInstance Win32_Process | Where-Object { ($_.Name -eq 'krida-server.exe' -and $_.ExecutablePath -eq $server) -or ($_.Name -eq 'krida-agent.exe' -and $_.CommandLine -like ('*' + $run + '*')) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }" >nul 2>&1
if exist "%RUNTIME%\server.pid" del /q "%RUNTIME%\server.pid" >nul 2>&1
if exist "%RUNTIME%\agent.pid" del /q "%RUNTIME%\agent.pid" >nul 2>&1
docker compose -f "%COMPOSE_FILE%" stop >nul 2>&1
exit /b 0
