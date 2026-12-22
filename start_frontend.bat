@echo off
chcp 65001 >nul
setlocal
TITLE Tadpole Dashboard [Frontend]
echo 🎨 [UI] Starting Tadpole Dashboard...
cd /d "%~dp0"

where node >nul 2>nul || (echo ❌ [ERROR] Node.js not found in PATH. Install Node.js 22+ and retry. & pause & exit /b 1)
if not exist "node_modules" (
    echo [Setup] Installing frontend dependencies via npm install...
    call npm install || (echo ❌ [ERROR] npm install failed. & pause & exit /b 1)
)

call npm run dev
set "EXIT_CODE=%ERRORLEVEL%"

if %EXIT_CODE% neq 0 (
    echo ❌ [UI] Frontend terminated with error code %EXIT_CODE%.
)
pause
exit /b %EXIT_CODE%
