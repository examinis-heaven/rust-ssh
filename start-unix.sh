#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

SSH_PORT="2222"
SSH_USER="admin"
SSH_PASS=""
SSH_HOST_KEY="host_key_ed25519"

if [ -f "config.env" ]; then
  while IFS='=' read -r key val; do
    key="${key//$'\r'/}"
    val="${val//$'\r'/}"
    [[ -z "$key" || "$key" =~ ^# ]] && continue
    case "$key" in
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
  x86_64|amd64)        ARCH_DIR="amd64" ;;
  aarch64|arm64)       ARCH_DIR="arm64" ;;
  armv7l|armv7*)       ARCH_DIR="armv7" ;;
  armv6l|armv6*|arm)   ARCH_DIR="arm" ;;
  i386|i486|i586|i686) ARCH_DIR="386" ;;
  riscv64)             ARCH_DIR="riscv64" ;;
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

echo "========================================================"
echo "  Portable Rust SSH Server (rust-sshd) - ${OS_DIR}-${ARCH_DIR}"
echo "========================================================"
echo "  Port     : $SSH_PORT"
echo "  User     : $SSH_USER"
if [ -z "$SSH_PASS" ]; then
  echo "  Password : (kosong / tanpa password)"
else
  echo "  Password : (aktif sesuai config.env)"
fi
echo ""
echo "  IP Lokal perangkat ini:"
if command -v hostname >/dev/null 2>&1 && [ "$OS_DIR" = "linux" ]; then
  for ip in $(hostname -I 2>/dev/null); do
    echo "    ssh -p $SSH_PORT ${SSH_USER}@${ip}"
  done
elif command -v ipconfig >/dev/null 2>&1 && [ "$OS_DIR" = "macos" ]; then
  for iface in en0 en1; do
    ip="$(ipconfig getifaddr "$iface" 2>/dev/null || true)"
    [ -n "$ip" ] && echo "    ssh -p $SSH_PORT ${SSH_USER}@${ip}"
  done
elif command -v ip >/dev/null 2>&1; then
  ip -4 addr show | awk '/inet / && !/127.0.0.1/ {split($2,a,"/"); print "    ssh -p '"$SSH_PORT"' '"$SSH_USER"'@" a[1]}'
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
