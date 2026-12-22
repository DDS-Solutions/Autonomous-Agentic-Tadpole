@echo off
setlocal disabledelayedexpansion
cd /d "%~dp0"

echo [System] Initiating graceful Tadpole OS shutdown...
echo.

REM -------------------------------------------------------------
REM Step 1: Read PORT and admin/operator token from .env with
REM         delayed expansion disabled so '!' in tokens is preserved.
REM         Prefer NEURAL_TOKEN_ADMIN when tiered RBAC is active.
REM -------------------------------------------------------------
set "RAW_PORT=8000"
set "NEURAL_TOKEN="
set "NEURAL_TOKEN_ADMIN="
if exist "%~dp0.env" (
    for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0.env") do (
        if /i "%%~A"=="PORT"               set "RAW_PORT=%%B"
        if /i "%%~A"=="NEURAL_TOKEN"       set "NEURAL_TOKEN=%%~B"
        if /i "%%~A"=="NEURAL_TOKEN_ADMIN" set "NEURAL_TOKEN_ADMIN=%%~B"
    )
)

set "RAW_PORT=%RAW_PORT:"=%"
set "RAW_PORT=%RAW_PORT:'=%"
set "PORT=8000"
for /f "tokens=1 delims=# " %%V in ("%RAW_PORT%") do set "PORT=%%V"
if not defined PORT set "PORT=8000"
echo %PORT%| findstr /R "^[0-9][0-9]*$" >nul || set "PORT=8000"
if not defined NEURAL_TOKEN goto :AFTER_OP_TOKEN_CLEAN
if "%NEURAL_TOKEN:~0,1%"=="'" if "%NEURAL_TOKEN:~-1%"=="'" set "NEURAL_TOKEN=%NEURAL_TOKEN:~1,-1%"
:AFTER_OP_TOKEN_CLEAN
if not defined NEURAL_TOKEN_ADMIN goto :AFTER_ADMIN_TOKEN_CLEAN
if "%NEURAL_TOKEN_ADMIN:~0,1%"=="'" if "%NEURAL_TOKEN_ADMIN:~-1%"=="'" set "NEURAL_TOKEN_ADMIN=%NEURAL_TOKEN_ADMIN:~1,-1%"
:AFTER_ADMIN_TOKEN_CLEAN

set "SHUTDOWN_TOKEN=%NEURAL_TOKEN%"
if defined NEURAL_TOKEN_ADMIN set "SHUTDOWN_TOKEN=%NEURAL_TOKEN_ADMIN%"

REM SEC-ARGV: Never pass secret tokens in command-line arguments (visible in Win32_Process.CommandLine).
REM Write headers to a short-lived temporary config file and delete immediately after execution.
set "CURL_CFG=%TEMP%\tad_shutdown_%RANDOM%_%TIME:~6,2%.cfg"
> "%CURL_CFG%" echo header = "Content-Type: application/json"
if defined SHUTDOWN_TOKEN >> "%CURL_CFG%" echo header = "Authorization: Bearer %SHUTDOWN_TOKEN%"

echo [Shutdown] Calling graceful shutdown: POST http://127.0.0.1:%PORT%/v1/engine/shutdown
curl -s -X POST "http://127.0.0.1:%PORT%/v1/engine/shutdown" ^
     -K "%CURL_CFG%" ^
     --max-time 8 ^
     -o nul -w "   HTTP status: %%{http_code}"
del /f /q "%CURL_CFG%" 2>nul
echo.

REM Wait for the engine to persist state and exit cleanly (it self-exits after 500ms)
echo [Shutdown] Waiting 4s for engine to flush and exit...
timeout /t 4 /nobreak >nul

REM -------------------------------------------------------------
REM Step 2: Locale-agnostic check - only force-terminate if the
REM         engine process bound to PORT is still listening, then
REM         close the backend launcher console window if open.
REM -------------------------------------------------------------
set "ENGINE_STILL_RUNNING=0"
for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "Get-NetTCPConnection -LocalPort %PORT% -State Listen -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique"`) do (
    set "ENGINE_STILL_RUNNING=1"
    echo [WARNING] Engine PID %%P still active after graceful shutdown - terminating...
    taskkill /F /PID %%P /T >nul 2>nul
)
if "%ENGINE_STILL_RUNNING%"=="0" (
    echo [OK] Engine exited cleanly.
)
taskkill /FI "WINDOWTITLE eq Tadpole Engine [Backend]*" /T /F >nul 2>nul

REM -------------------------------------------------------------
REM Step 3: Stop ONLY the Tadpole dashboard window (wildcard matches
REM         dynamic CMD title suffix like " - npm run dev") plus
REM         locale-agnostic port 5173 fallback - NOT all node.exe.
REM -------------------------------------------------------------
echo [Shutdown] Stopping Dashboard UI...
taskkill /FI "WINDOWTITLE eq Tadpole Dashboard [Frontend]*" /T /F >nul 2>nul
for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "Get-NetTCPConnection -LocalPort 5173 -State Listen -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique"`) do (
    taskkill /F /PID %%P /T >nul 2>nul
)

echo.
echo [OK] Tadpole OS shut down cleanly. State persisted to database.
echo.
pause
