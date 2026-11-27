# rust-ssh (`rust-sshd`) — Portable Multi-Platform OpenSSH-Compatible SSH & SFTP Server

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#lisensi--license)
[![Open Source](https://img.shields.io/badge/Open%20Source-Welcome%20Contributors-brightgreen.svg)](CONTRIBUTING.md)
[![Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)

Server **SSH-2 & SFTP portable** yang ditulis 100% dengan **Rust** (`russh` + `russh-sftp` + `portable-pty` + `tokio`), kompatibel penuh dengan client **OpenSSH** (`ssh`, `scp`, `sftp`, tunneling `-L`/`-R`/`-D`/`-W`/`-J`), tanpa perlu install Rust, OpenSSL, atau library tambahan di perangkat tujuan.

> **Open Source & Terbuka untuk Kontributor!**
> Proyek ini bersifat **Open Source** di bawah lisensi ganda **MIT OR Apache-2.0**. Siapa saja bebas menggunakan, memodifikasi, mendistribusikan, dan ikut berkontribusi mengembangkan proyek ini — silakan baca [CONTRIBUTING.md](CONTRIBUTING.md).

---

## Fitur Utama
- **SSH-2 Protocol & Kriptografi Modern (RFC 4251–4254)**:
  - Post-Quantum KEX (`mlkem768x25519-sha256`), Curve25519, Strict KEX (anti-Terrapin), Ed25519 host key, ChaCha20-Poly1305 / AES-256-GCM, EtM MACs, kompresi `zlib@openssh.com`, dan mid-session rekeying.
  - **Host Key Persisten Default** (`host_key_ed25519`) agar fingerprint server tetap konsisten antar restart.
- **Exec Channel Akurat**: Eksekusi perintah langsung (`ssh -p 2222 admin@<IP> 'echo "HELLO"'`, `cmd /c`, PowerShell one-liner, stream biner, UTF-8) lengkap dengan pemisahan stdout/stderr (`CHANNEL_EXTENDED_DATA`), stdin piping, `SetEnv`, dan exit code akurat.
- **Native Interactive Shell & PTY**:
  - **Windows ConPTY** (`CreatePseudoConsole` / `ResizePseudoConsole` + auto-reply DSR) dan **Unix `openpty` / `TIOCSWINSZ`**.
  - Mendukung `Ctrl+C` (`0x03`), terminal resize real-time, VT100/ANSI, serta deteksi shell otomatis lintas perangkat (`cmd.exe` di Windows, `$SHELL` / `/bin/sh` di Linux/macOS/FreeBSD, `$PREFIX/bin/sh` di Termux, `/system/bin/sh` di Android/Android TV/STB, `/bin/ash` di OpenWrt/BusyBox).
- **SFTP & SCP Subsystem**: Mendukung `sftp` (CRUD lengkap) serta `scp` modern (SFTP mode), legacy (`scp -O`), dan rekursif (`scp -r`).
- **Tunneling & Port Forwarding Lengkap**: Local (`-L`), Remote (`-R`), Dynamic SOCKS5 (`-D`), Stdio (`-W` / `ProxyCommand`), ProxyJump (`-J`), dan Tunnel-Only (`-N`).
- **Autentikasi Fleksibel**:
  - **Public Key (`publickey`)**: Otomatis membaca `~/.ssh/authorized_keys` dan/atau `--authorized-keys <PATH>` secara dinamis tanpa restart.
  - **Password (`password`)**: Constant-time comparison dengan retry default 3x (`--max-auth-tries`).
  - **Passwordless (`none`)**: Opsional jika `SSH_PASS=` dikosongkan untuk LAN tepercaya.
- **Info Wi-Fi & QR Code Otomatis di CLI**:
  - Saat server dijalankan, otomatis menampilkan **SSID**, **password Wi-Fi aktif** (Windows/Linux; SSID di macOS), serta **QR Code Wi-Fi** langsung di terminal yang bisa di-scan dari kamera HP (Android/iPhone).
  - Tetap berjalan mulus saat memakai kabel LAN (tanpa Wi-Fi), dan dapat dinonaktifkan dengan `--no-qr`.
- **Zero Runtime Dependencies**: Satu file binary mandiri (~2,3–3,2 MB) yang langsung jalan tanpa install apa pun.

---

## Cakupan Pengujian / Tested Scenarios (50+ Skenario)

Server telah diaudit dan diuji menggunakan OpenSSH client (termasuk `OpenSSH 9.5` & `OpenSSH 10.5`) lintas 9 kategori fitur utama:

| Kategori Pengujian | Cakupan yang Sudah Diuji | Status |
|---|---|---|
| **1. Protokol, Kripto & Rekeying** | Raw TCP banner (RFC 4253 CRLF), `ssh-keyscan` Ed25519, Post-Quantum KEX (`mlkem768x25519-sha256`), Strict KEX (anti-Terrapin), AEAD (`chacha20-poly1305`, `aes256-gcm`), 0 weak algorithms, kompresi `-C` (`zlib@openssh.com`), mid-session rekeying (`RekeyLimit=256K` pada 2 MB / 3x `NEWKEYS`). | **PASS** |
| **2. Autentikasi** | Password valid/invalid, wrong username, empty password rejection, `publickey` via `~/.ssh/authorized_keys` & `--authorized-keys`, verifikasi tanpa false `PK_OK`, iklan metode bersih (`publickey,password`), retry password 3x (`MaxAuthTries`), persistensi `host_key_ed25519` antar restart. | **PASS** |
| **3. Non-Interactive `exec`** | Eksekusi dasar, double-quote (`echo "HELLO WORLD"`, `cmd /c "..."`, PowerShell one-liner), propagasi exit code (`0`, `1`, `42`), pemisahan stdout vs stderr, stdin piping & EOF, transfer stdout 2 MB, stdin biner 512 KB & stdout biner 64 KB (SHA256 100% cocok), UTF-8/Unicode, `SetEnv`, 6x sesi concurrent & 8x sequential cepat. | **PASS** |
| **4. Interactive Shell & PTY** | Windows **ConPTY** (`IsInput/Output/ErrorRedirected=False`), VT100/ANSI, terminal resize real-time (`80x24 -> 115x42`), `Ctrl+C` (`0x03`) menghentikan proses berjalan (`ping -n 30`), mode PTY (`-t`/`-tt`) vs No-PTY (`-T`), escape sequence (`~?`/`~.`). | **PASS** |
| **5. SFTP (`subsystem sftp`)** | Connect, `pwd`, `ls`, `ls -la`, `mkdir`, `cd`, `put`/`get` teks & file biner 512 KB (SHA256 100% cocok), nama file berspasi, `rename`, `rm`, `rmdir`, error recovery. | **PASS** |
| **6. SCP (Modern & Legacy)** | `scp` default (SFTP mode) 128 KB, `scp -O` (legacy protocol), `scp -r` direktori bersarang — semua SHA256 100% cocok. | **PASS** |
| **7. Port Forwarding & Tunneling** | Tunnel-only (`-N`), Local Forwarding (`-L`) + unreachable target EOF bersih, Remote Forwarding (`-R` / `tcpip-forward`) dua arah, Dynamic SOCKS5 (`-D`), Stdio Forwarding (`-W`), ProxyJump (`-J`). | **PASS** |
| **8. Fitur Lanjutan OpenSSH** | `ControlMaster` multiplexing (`-O check`, 3 channel paralel di 1 TCP, `-O exit`), Idle Keepalive (`ServerAliveInterval`), tampilan SSID/Password & QR Code Wi-Fi di terminal. | **PASS** |
| **9. Ketahanan & Multi-Platform** | Abrupt `SIGKILL` & cleanup proses orphan, 5+ half-open TCP socket + stress 10/10 koneksi berturut-turut tanpa hang banner (handshake timeout 15s), serta verifikasi cross-compile seluruh **12 target platform**. | **PASS** |

---

## Dukungan 12 Target Multi-Platform

| Target Folder | Perangkat Elektronik yang Didukung |
|---|---|
| `windows-amd64` | PC / Laptop Windows 64-bit |
| `windows-arm64` | Laptop Windows ARM (Snapdragon / Surface) |
| `windows-386` | PC / Laptop / POS Windows 32-bit lama |
| `linux-amd64` | PC/Server Linux, Chromebook x64, NAS (Synology/QNAP), Steam Deck |
| `linux-arm64` | HP Android 64-bit, Android TV / Google TV / Fire TV, STB modern, Raspberry Pi 3/4/5 |
| `linux-armv7` | Android TV / STB 32-bit, HP Android lama, Raspberry Pi 2/3/4 (32-bit OS) |
| `linux-arm` | Raspberry Pi Zero / Pi 1, embedded ARMv6 |
| `linux-386` | Netbook/PC Linux 32-bit lama, iPhone/iPad via app iSH |
| `linux-riscv64` | Board RISC-V (VisionFive, Milk-V, Orange Pi RV) |
| `macos-amd64` | Mac Intel |
| `macos-arm64` | Mac Apple Silicon (M1 / M2 / M3 / M4) |
| `freebsd-amd64` | TrueNAS, pfSense / OPNsense, FreeBSD Server |

---

## Cara Pakai 1-Click (Tanpa Install Rust)

Unduh paket **`ssh-realese.zip`** dari halaman [GitHub Releases](https://github.com/examinis-heaven/rust-ssh/releases), ekstrak ke flashdisk atau perangkat tujuan, lalu:

- **Windows:** Klik ganda **`setup-1click.cmd`** *(jika muncul popup Windows Firewall, klik **Allow access**; atau klik kanan → **Run as administrator** agar rule firewall otomatis dibuat).*
- **macOS:** Klik ganda **`setup-macos.command`** di Finder *(otomatis hapus blokir Gatekeeper & jalankan SSH server)*.
- **Linux / Android (Termux / ADB) / Android TV / FreeBSD:**
  ```bash
  sh setup-1click.cmd
  ```

---

## Cara Akses (OpenSSH Client)

```bash
# Eksekusi perintah langsung
ssh -o StrictHostKeyChecking=no -p 2222 admin@<IP-LOKAL> "ls -la"
ssh -o StrictHostKeyChecking=no -p 2222 admin@<IP-LOKAL> 'echo "HELLO WORLD"'

# Transfer file (SCP / SFTP)
scp -o StrictHostKeyChecking=no -P 2222 file.zip admin@<IP-LOKAL>:~/
sftp -o StrictHostKeyChecking=no -P 2222 admin@<IP-LOKAL>

# Local Port Forwarding (-L) & Remote Port Forwarding (-R)
ssh -o StrictHostKeyChecking=no -p 2222 -L 8080:127.0.0.1:3000 admin@<IP-LOKAL>
ssh -o StrictHostKeyChecking=no -p 2222 -R 127.0.0.1:9000:127.0.0.1:8000 admin@<IP-LOKAL>
```

---

## Build dari Source

### Build Native (OS Saat Ini)
```bash
cargo build --release
```

### Build Semua 12 Platform Sekaligus
Install Zig (`pip install ziglang`) + `cargo install cargo-zigbuild`, lalu jalankan:
```powershell
# Windows
.\build-all.ps1
```
```bash
# Linux / macOS
./build-all.sh
```
Atau jalankan workflow CI [.github/workflows/release.yml](.github/workflows/release.yml) di GitHub Actions.

---

## Mengubah Port, Password, atau Host Key
Edit file `config.env`:
```ini
SSH_PORT=2222
SSH_USER=admin
SSH_PASS=passwordanda
SSH_HOST_KEY=host_key_ed25519
```
> **Keamanan:** Kosongkan `SSH_PASS=` hanya di jaringan LAN lokal tepercaya. Jika digunakan di Wi-Fi publik/bersama, **wajib isi `SSH_PASS`** atau gunakan `~/.ssh/authorized_keys`.

---

## Kontribusi / Contributing

Semua orang bisa menjadi kontributor! Lihat [CONTRIBUTING.md](CONTRIBUTING.md) untuk panduan fork, build, dan Pull Request.

## Lisensi / License

Proyek ini dilisensikan ganda di bawah salah satu dari lisensi berikut sesuai pilihan Anda:
- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))
