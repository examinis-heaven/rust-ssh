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
SSH_HOST_KEY="host_key_ed25519"

if [ -f "config.env" ]; then
  while IFS='=' read -r key val; do
    key="$(printf '%s' "$key" | tr -d '\r')"
    val="$(printf '%s' "$val" | tr -d '\r')"
    case "$key" in
      ""|\#*) continue ;;
      SSH_PORT) SSH_PORT="$val" ;;
      SSH_USER) SSH_USER="$val" ;;
      SSH_PASS) SSH_PASS="$val" ;;
      SSH_HOST_KEY) SSH_HOST_KEY="$val" ;;
    esac
  done < "config.env"
fi

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux*)   OS_DIR="linux" ;;
  Darwin*)  OS_DIR="macos" ;;
  FreeBSD*) OS_DIR="freebsd" ;;
  *)
    echo "[ERROR] OS tidak didukung: $OS"
    exit 1
    ;;
esac

case "$ARCH" in
  x86_64|amd64)      ARCH_DIR="amd64" ;;
  aarch64|arm64)     ARCH_DIR="arm64" ;;
  armv7l|armv7*)     ARCH_DIR="armv7" ;;
  armv6l|armv6*|arm) ARCH_DIR="arm" ;;
  i386|i486|i586|i686) ARCH_DIR="386" ;;
  riscv64)           ARCH_DIR="riscv64" ;;
  *)
    echo "[ERROR] Arsitektur CPU tidak didukung: $ARCH"
    exit 1
    ;;
esac

BIN="$SCRIPT_DIR/bin/${OS_DIR}-${ARCH_DIR}/rust-sshd"
if [ ! -f "$BIN" ] && [ -f "$SCRIPT_DIR/target/release/rust-sshd" ]; then
  BIN="$SCRIPT_DIR/target/release/rust-sshd"
fi

if [ ! -f "$BIN" ]; then
  echo "[ERROR] Binary tidak ditemukan: $BIN"
  echo "        Jalankan 'cargo build --release' atau './build-all.sh' terlebih dahulu."
  exit 1
fi

chmod +x "$BIN"

if [ "$OS_DIR" = "macos" ] && command -v xattr >/dev/null 2>&1; then
  xattr -dr com.apple.quarantine "$SCRIPT_DIR" 2>/dev/null || true
fi

if [ "$OS_DIR" = "linux" ] && [ "$(id -u)" -eq 0 ]; then
  if command -v ufw >/dev/null 2>&1; then
    ufw allow in "${SSH_PORT}/tcp" >/dev/null 2>&1 || true
    ufw allow out "${SSH_PORT}/tcp" >/dev/null 2>&1 || true
  elif command -v firewall-cmd >/dev/null 2>&1; then
    firewall-cmd --add-port="${SSH_PORT}/tcp" >/dev/null 2>&1 || true
    firewall-cmd --permanent --add-port="${SSH_PORT}/tcp" >/dev/null 2>&1 || true
  elif command -v iptables >/dev/null 2>&1; then
    iptables -C INPUT -p tcp --dport "$SSH_PORT" -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport "$SSH_PORT" -j ACCEPT 2>/dev/null || true
    iptables -C OUTPUT -p tcp --sport "$SSH_PORT" -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport "$SSH_PORT" -j ACCEPT 2>/dev/null || true
  fi
fi

echo "========================================================"
echo "  1-Click Portable Rust SSH Server (${OS_DIR}-${ARCH_DIR})"
echo "========================================================"
echo "  Port     : $SSH_PORT"
echo "  User     : $SSH_USER"
if [ -z "$SSH_PASS" ]; then
  echo "  Password : (kosong / tanpa password)"
else
  echo "  Password : (aktif sesuai config.env)"
fi
echo ""
echo "  Perintah SSH untuk mengakses perangkat ini:"
if [ "$OS_DIR" = "linux" ] && command -v hostname >/dev/null 2>&1; then
  for ip in $(hostname -I 2>/dev/null); do
    echo "    ssh -o StrictHostKeyChecking=no -p $SSH_PORT ${SSH_USER}@${ip}"
  done
elif [ "$OS_DIR" = "macos" ] && command -v ipconfig >/dev/null 2>&1; then
  for iface in en0 en1; do
    ip="$(ipconfig getifaddr "$iface" 2>/dev/null || true)"
    [ -n "$ip" ] && echo "    ssh -o StrictHostKeyChecking=no -p $SSH_PORT ${SSH_USER}@${ip}"
  done
elif command -v ip >/dev/null 2>&1; then
  ip -4 addr show | awk '/inet / && !/127.0.0.1/ {split($2,a,"/"); print "    ssh -o StrictHostKeyChecking=no -p '"$SSH_PORT"' '"$SSH_USER"'@" a[1]}'
elif command -v ifconfig >/dev/null 2>&1; then
  ifconfig 2>/dev/null | awk '/inet / && !/127.0.0.1/ {gsub(/addr:/,"",$2); print "    ssh -o StrictHostKeyChecking=no -p '"$SSH_PORT"' '"$SSH_USER"'@" $2}'
fi
echo ""
echo "  Tekan Ctrl+C untuk menghentikan server."
echo "========================================================"
echo ""

if [ -n "$SSH_HOST_KEY" ]; then
  exec "$BIN" -p "$SSH_PORT" -u "${SSH_USER}:${SSH_PASS}" -k "$SCRIPT_DIR/$SSH_HOST_KEY"
else
  exec "$BIN" -p "$SSH_PORT" -u "${SSH_USER}:${SSH_PASS}"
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

REM Coba buka port Windows Firewall (Inbound + Outbound, semua profile) otomatis jika dijalankan sebagai Administrator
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
echo   1-Click Portable Rust SSH Server (Windows - %ARCH_DIR%)
echo ========================================================
echo   Port     : %SSH_PORT%
echo   User     : %SSH_USER%
if "%SSH_PASS%"=="" (
    echo   Password : kosong / tanpa password
) else (
    echo   Password : aktif sesuai config.env
)
echo.
echo   Perintah SSH untuk mengakses laptop ini:
for /f "tokens=2 delims=:" %%I in ('ipconfig ^| findstr /i "IPv4"') do (
    for /f "tokens=* delims= " %%J in ("%%I") do (
        echo     ssh -o StrictHostKeyChecking=no -p %SSH_PORT% %SSH_USER%@%%J
    )
)
echo.
echo   Tips: Jika muncul popup Windows Firewall, klik "Allow access".
echo   Tekan Ctrl+C untuk menghentikan server.
echo ========================================================
echo.

if "%SSH_HOST_KEY%"=="" (
    "%BIN%" -p %SSH_PORT% -u "%SSH_USER%:%SSH_PASS%"
) else (
    "%BIN%" -p %SSH_PORT% -u "%SSH_USER%:%SSH_PASS%" -k "%~dp0%SSH_HOST_KEY%"
)
pause
exit /b 0
::WIN_END
