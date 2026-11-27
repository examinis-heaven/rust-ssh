@echo off
setlocal enabledelayedexpansion
chcp 65001 >nul 2>&1

cd /d "%~dp0"

set "SSH_PORT=2222"
set "SSH_USER=admin"
set "SSH_PASS="
set "SSH_HOST_KEY=host_key_ed25519"

if exist "config.env" (
    for /f "usebackq tokens=1,* delims==" %%A in ("config.env") do (
        set "KEY=%%A"
        set "VAL=%%B"
        if not "!KEY!"=="" if not "!KEY:~0,1!"=="#" (
            set "!KEY!=!VAL!"
        )
    )
)

set "ARCH_DIR=windows-amd64"
if /i "%PROCESSOR_ARCHITECTURE%"=="x86" if "%PROCESSOR_ARCHITEW6432%"=="" set "ARCH_DIR=windows-386"
if /i "%PROCESSOR_ARCHITECTURE%"=="ARM64" set "ARCH_DIR=windows-arm64"
if /i "%PROCESSOR_ARCHITEW6432%"=="ARM64" set "ARCH_DIR=windows-arm64"

set "BIN=%~dp0bin\%ARCH_DIR%\rust-sshd.exe"
if not exist "%BIN%" if exist "%~dp0target\release\rust-sshd.exe" (
    set "BIN=%~dp0target\release\rust-sshd.exe"
)

if not exist "%BIN%" (
    echo [ERROR] Binary tidak ditemukan: %BIN%
    echo         Jalankan "cargo build --release" atau ".\build-all.ps1" terlebih dahulu.
    pause
    exit /b 1
)

REM Coba buka Windows Firewall Inbound & Outbound otomatis jika dijalankan sebagai Administrator
net session >nul 2>&1
if %errorlevel%==0 (
    netsh advfirewall firewall show rule name="Portable-RustSSH-In-%SSH_PORT%" >nul 2>&1
    if errorlevel 1 (
        netsh advfirewall firewall add rule name="Portable-RustSSH-In-%SSH_PORT%" dir=in action=allow protocol=TCP localport=%SSH_PORT% profile=any enable=yes >nul 2>&1
    )
    netsh advfirewall firewall show rule name="Portable-RustSSH-Out-%SSH_PORT%" >nul 2>&1
    if errorlevel 1 (
        netsh advfirewall firewall add rule name="Portable-RustSSH-Out-%SSH_PORT%" dir=out action=allow protocol=TCP localport=%SSH_PORT% profile=any enable=yes >nul 2>&1
    )
    netsh advfirewall firewall delete rule name="Portable-RustSSH-App-In" >nul 2>&1
    netsh advfirewall firewall delete rule name="Portable-RustSSH-App-Out" >nul 2>&1
    netsh advfirewall firewall add rule name="Portable-RustSSH-App-In" dir=in action=allow program="%BIN%" profile=any enable=yes >nul 2>&1
    netsh advfirewall firewall add rule name="Portable-RustSSH-App-Out" dir=out action=allow program="%BIN%" profile=any enable=yes >nul 2>&1
    echo [OK] Rule Windows Firewall Inbound ^& Outbound ^(port %SSH_PORT% + binary, all profiles^) aktif.
)

echo ========================================================
echo   Portable Rust SSH Server (rust-sshd) - Windows (%ARCH_DIR%)
echo ========================================================
echo   Port     : %SSH_PORT%
echo   User     : %SSH_USER%
if "%SSH_PASS%"=="" (
    echo   Password : kosong / tanpa password
) else (
    echo   Password : aktif sesuai config.env
)
echo.
echo   IP Lokal perangkat ini:
for /f "tokens=2 delims=:" %%I in ('ipconfig ^| findstr /i "IPv4"') do (
    for /f "tokens=* delims= " %%J in ("%%I") do (
        echo     ssh -p %SSH_PORT% %SSH_USER%@%%J
    )
)
echo.
echo   Tekan Ctrl+C untuk menghentikan server.
echo ========================================================
echo.

if "%SSH_HOST_KEY%"=="" (
    "%BIN%" -p %SSH_PORT% -u "%SSH_USER%:%SSH_PASS%"
) else (
    "%BIN%" -p %SSH_PORT% -u "%SSH_USER%:%SSH_PASS%" -k "%~dp0%SSH_HOST_KEY%"
)
pause
