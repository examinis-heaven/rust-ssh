#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "Building rust-sshd (native release)..."
cargo build --release

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS" in
  Linux*)  OS_DIR="linux" ;;
  Darwin*) OS_DIR="macos" ;;
  *)       OS_DIR="unknown" ;;
esac
case "$ARCH" in
  x86_64|amd64)  ARCH_DIR="amd64" ;;
  aarch64|arm64) ARCH_DIR="arm64" ;;
  *)             ARCH_DIR="unknown" ;;
esac

if [ "$OS_DIR" != "unknown" ] && [ "$ARCH_DIR" != "unknown" ]; then
  mkdir -p "bin/${OS_DIR}-${ARCH_DIR}"
  cp "target/release/rust-sshd" "bin/${OS_DIR}-${ARCH_DIR}/rust-sshd"
  chmod +x "bin/${OS_DIR}-${ARCH_DIR}/rust-sshd"
  echo "[OK] Binary copied to bin/${OS_DIR}-${ARCH_DIR}/rust-sshd"
fi

if command -v cargo-zigbuild >/dev/null 2>&1; then
  build_target() {
    local triple="$1"
    local outdir="$2"
    local binname="$3"
    echo "Cross-compiling $triple..."
    rustup target add "$triple" >/dev/null 2>&1 || true
    cargo zigbuild --release --target "$triple"
    mkdir -p "bin/$outdir"
    cp "target/$triple/release/$binname" "bin/$outdir/$binname"
  }

  build_target x86_64-unknown-linux-musl      linux-amd64   rust-sshd
  build_target aarch64-unknown-linux-musl     linux-arm64   rust-sshd
  build_target armv7-unknown-linux-musleabihf linux-armv7   rust-sshd
  build_target arm-unknown-linux-musleabi     linux-arm     rust-sshd
  build_target i686-unknown-linux-musl        linux-386     rust-sshd
  build_target riscv64gc-unknown-linux-musl   linux-riscv64 rust-sshd
  build_target x86_64-apple-darwin            macos-amd64   rust-sshd
  build_target aarch64-apple-darwin           macos-arm64   rust-sshd
  build_target x86_64-pc-windows-gnu          windows-amd64 rust-sshd.exe
  build_target aarch64-pc-windows-gnullvm     windows-arm64 rust-sshd.exe
  build_target i686-pc-windows-gnu            windows-386   rust-sshd.exe
  build_target x86_64-unknown-freebsd         freebsd-amd64 rust-sshd
else
  echo "Tip: Install 'zig' + 'cargo install cargo-zigbuild' (or use GitHub Actions) to build all 6 platform binaries."
fi

echo "=== Syncing portable bundle to ssh-realese/ ==="
mkdir -p "$SCRIPT_DIR/ssh-realese"
cp -rf "$SCRIPT_DIR/bin" "$SCRIPT_DIR/ssh-realese/"
for f in config.env setup-1click.cmd setup-macos.command start-unix.sh start-windows.bat install-service.cmd uninstall-service.cmd update.cmd README.md LICENSE-MIT LICENSE-APACHE; do
  [ -f "$SCRIPT_DIR/$f" ] && cp -f "$SCRIPT_DIR/$f" "$SCRIPT_DIR/ssh-realese/$f"
done
chmod +x "$SCRIPT_DIR/ssh-realese/"*.cmd "$SCRIPT_DIR/ssh-realese/"*.sh "$SCRIPT_DIR/ssh-realese/"*.command 2>/dev/null || true
echo "[OK] ssh-realese/ updated."
