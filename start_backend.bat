@echo off
chcp 65001 >nul
setlocal
TITLE Tadpole Engine [Backend]
echo 🚀 [Kernel] Starting Autonomous Tadpole Engine...
cd /d "%~dp0"

where node >nul 2>nul || (echo ❌ [ERROR] Node.js not found in PATH. Install Node.js 22+ and retry. & pause & exit /b 1)
where cargo >nul 2>nul || (echo ❌ [ERROR] Rust cargo not found in PATH. Install rustup/cargo and retry. & pause & exit /b 1)

if not exist ".env" (
    echo ⚠️ [.env] Warning: .env file not found in root. Using default environment.
)

call npm run engine
set "EXIT_CODE=%ERRORLEVEL%"

if %EXIT_CODE% neq 0 (
    echo ❌ [Kernel] Backend terminated with error code %EXIT_CODE%.
    pause
    exit /b %EXIT_CODE%
)
