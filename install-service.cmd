:<<"::CMDLITERAL"
@echo off
goto :WIN_MAIN
::CMDLITERAL
set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

SSH_PORT="2222"
SSH_USER="admin"
SSH_PASS=""

if [ -f "config.env" ]; then
  while IFS='=' read -r key val; do
    key="$(printf '%s' "$key" | tr -d '\r')"
    val="$(printf '%s' "$val" | tr -d '\r')"
    case "$key" in
      ""|\#*) continue ;;
      SSH_PORT) SSH_PORT="$val" ;;
      SSH_USER) SSH_USER="$val" ;;
      SSH_PASS) SSH_PASS="$val" ;;
    esac
  done < "config.env"
fi

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS" in
  Linux*)  OS_DIR="linux" ;;
  Darwin*) OS_DIR="macos" ;;
  *) echo "[ERROR] --install-service hanya didukung di Windows, Linux (systemd), dan macOS (launchd)."; exit 1 ;;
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
if [ ! -f "$BIN" ]; then
  echo "[ERROR] Binary tidak ditemukan: $BIN"
  exit 1
fi
chmod +x "$BIN"

if [ "$(id -u)" -ne 0 ]; then
  echo "[INFO] Meminta izin sudo untuk memasang service..."
  exec sudo "$BIN" --install-service -p "$SSH_PORT" -u "${SSH_USER}:${SSH_PASS}"
else
  exec "$BIN" --install-service -p "$SSH_PORT" -u "${SSH_USER}:${SSH_PASS}"
fi
exit 0
:<<"::WIN_END"

:WIN_MAIN
setlocal enabledelayedexpansion
chcp 65001 >nul 2>&1
cd /d "%~dp0"

set "SSH_PORT=2222"
set "SSH_USER=admin"
set "SSH_PASS="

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
    pause
    exit /b 1
)

net session >nul 2>&1
if not %errorlevel%==0 (
    echo [ERROR] Klik kanan install-service.cmd lalu pilih "Run as administrator"!
    pause
    exit /b 1
)

"%BIN%" --install-service -p %SSH_PORT% -u "%SSH_USER%:%SSH_PASS%"
pause
exit /b 0
::WIN_END
