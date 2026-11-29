:<<"::CMDLITERAL"
@echo off
goto :WIN_MAIN
::CMDLITERAL
set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS" in
  Linux*)  OS_DIR="linux" ;;
  Darwin*) OS_DIR="macos" ;;
  *) echo "[ERROR] OS tidak didukung: $OS"; exit 1 ;;
esac
case "$ARCH" in
  x86_64|amd64)        ARCH_DIR="amd64" ;;
  aarch64|arm64)       ARCH_DIR="arm64" ;;
  armv7l|armv7*)       ARCH_DIR="armv7" ;;
  armv6l|armv6*|arm)   ARCH_DIR="arm" ;;
  i386|i486|i586|i686) ARCH_DIR="386" ;;
  riscv64)             ARCH_DIR="riscv64" ;;
  *) echo "[ERROR] Arsitektur tidak didukung: $ARCH"; exit 1 ;;
esac

BIN="$SCRIPT_DIR/bin/${OS_DIR}-${ARCH_DIR}/rust-sshd"
[ ! -f "$BIN" ] && [ -f "$SCRIPT_DIR/target/release/rust-sshd" ] && BIN="$SCRIPT_DIR/target/release/rust-sshd"
[ ! -f "$BIN" ] && [ -f "/usr/local/bin/rust-sshd" ] && BIN="/usr/local/bin/rust-sshd"

if [ "$(id -u)" -ne 0 ]; then
  exec sudo "$BIN" --uninstall-service
else
  exec "$BIN" --uninstall-service
fi
exit 0
:<<"::WIN_END"

:WIN_MAIN
setlocal enabledelayedexpansion
chcp 65001 >nul 2>&1
cd /d "%~dp0"

set "ARCH_DIR=windows-amd64"
if /i "%PROCESSOR_ARCHITECTURE%"=="x86" if "%PROCESSOR_ARCHITEW6432%"=="" set "ARCH_DIR=windows-386"
if /i "%PROCESSOR_ARCHITECTURE%"=="ARM64" set "ARCH_DIR=windows-arm64"
if /i "%PROCESSOR_ARCHITEW6432%"=="ARM64" set "ARCH_DIR=windows-arm64"

set "BIN=%~dp0bin\%ARCH_DIR%\rust-sshd.exe"
if not exist "%BIN%" if exist "%~dp0target\release\rust-sshd.exe" (
    set "BIN=%~dp0target\release\rust-sshd.exe"
)
if not exist "%BIN%" if exist "%ProgramData%\rust-sshd\rust-sshd.exe" (
    set "BIN=%ProgramData%\rust-sshd\rust-sshd.exe"
)

if not exist "%BIN%" (
    echo [ERROR] Binary rust-sshd.exe tidak ditemukan.
    pause
    exit /b 1
)

net session >nul 2>&1
if not %errorlevel%==0 (
    echo [ERROR] Klik kanan uninstall-service.cmd lalu pilih "Run as administrator"!
    pause
    exit /b 1
)

"%BIN%" --uninstall-service
pause
exit /b 0
::WIN_END
