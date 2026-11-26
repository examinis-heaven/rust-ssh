# rust-ssh (`rust-sshd`) — Portable Multi-Platform OpenSSH-Compatible SSH & SFTP Server

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#lisensi--license)
[![Open Source](https://img.shields.io/badge/Open%20Source-Welcome%20Contributors-brightgreen.svg)](CONTRIBUTING.md)
[![Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)

Server **SSH-2 & SFTP portable** yang ditulis 100% dengan **Rust** (`russh` + `russh-sftp` + `tokio`), kompatibel penuh dengan client **OpenSSH** (`ssh`, `scp`, `sftp`, port forwarding `-L`), tanpa perlu install Rust, OpenSSL, atau library tambahan di perangkat tujuan.

> **Open Source & Terbuka untuk Kontributor!**
> Proyek ini bersifat **Open Source** di bawah lisensi ganda **MIT OR Apache-2.0**. Siapa saja bebas menggunakan, memodifikasi, mendistribusikan, dan ikut berkontribusi mengembangkan proyek ini — silakan baca [CONTRIBUTING.md](CONTRIBUTING.md).

---

## Fitur Utama
- **SSH-2 Protocol (RFC 4251–4254)**: Ed25519 host key, Curve25519 KEX, ChaCha20-Poly1305 / AES-GCM.
- **Exec Channel**: Eksekusi perintah langsung (`ssh -p 2222 admin@<IP> "dir"` / `"ls -la"`) lengkap dengan stdout, stderr, dan exit code.
- **Interactive Shell**: Deteksi shell otomatis lintas perangkat (`cmd.exe` di Windows, `$SHELL` / `/bin/sh` di Linux/macOS/FreeBSD, `$PREFIX/bin/sh` di Termux, `/system/bin/sh` di Android/Android TV/STB, `/bin/ash` di OpenWrt/BusyBox).
- **SFTP & SCP Subsystem**: Mendukung `sftp` dan OpenSSH 9+ `scp` secara penuh (upload, download, list dir, mkdir, rename, remove).
- **Local TCP Port Forwarding (`-L`)**: Mendukung tunneling TCP (`ssh -L 8080:127.0.0.1:80 ...`).
- **Autentikasi Fleksibel**:
  - Password (`-u admin:rahasia123`) dengan perbandingan constant-time.
  - Passwordless (`-u admin:`) untuk jaringan LAN tepercaya / AI CLI.
  - Public Key (`--authorized-keys ~/.ssh/authorized_keys`) format OpenSSH.
  - Persistent Host Key opsional (`-k host_key_ed25519`).
- **Zero Runtime Dependencies**: Satu file binary mandiri (~2,3–3,1 MB) yang langsung jalan.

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
ssh -o StrictHostKeyChecking=no -p 2222 admin@<IP-LOKAL> "dir"

# Transfer file (SCP / SFTP)
scp -o StrictHostKeyChecking=no -P 2222 file.zip admin@<IP-LOKAL>:~/
sftp -o StrictHostKeyChecking=no -P 2222 admin@<IP-LOKAL>

# Port Forwarding (-L)
ssh -o StrictHostKeyChecking=no -p 2222 -L 8080:127.0.0.1:3000 admin@<IP-LOKAL>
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

## Mengubah Port atau Password
Edit file `config.env`:
```ini
SSH_PORT=2222
SSH_USER=admin
SSH_PASS=passwordanda
```
> **Keamanan:** Kosongkan `SSH_PASS=` hanya di jaringan LAN lokal tepercaya. Jika digunakan di Wi-Fi publik/bersama, **wajib isi `SSH_PASS`** atau gunakan `--authorized-keys`.

---

## Kontribusi / Contributing

Semua orang bisa menjadi kontributor! Lihat [CONTRIBUTING.md](CONTRIBUTING.md) untuk panduan fork, build, dan Pull Request.

## Lisensi / License

Proyek ini dilisensikan ganda di bawah salah satu dari lisensi berikut sesuai pilihan Anda:
- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))
