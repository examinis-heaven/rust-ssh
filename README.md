# rust-ssh (`rust-sshd`) — Portable Multi-Platform OpenSSH-Compatible SSH & SFTP Server (+ Android/TV APK)

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#lisensi--license)
[![Open Source](https://img.shields.io/badge/Open%20Source-Welcome%20Contributors-brightgreen.svg)](CONTRIBUTING.md)
[![Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![Android & TV APK](https://img.shields.io/badge/Android%20%26%20TV-APK%20Included-3DDC84.svg)](#aplikasi-android--android-tv-rust-ssh-androidapk)

Server **SSH-2 & SFTP portable** yang ditulis 100% dengan **Rust** (`russh` + `russh-sftp` + `portable-pty` + `tokio`), kompatibel penuh dengan client **OpenSSH** (`ssh`, `scp`, `sftp`, tunneling `-L`/`-R`/`-D`/`-W`/`-J`), lengkap dengan **wrapper APK Android & Android TV**, **Mode Background Service (Survive Reboot)**, **Auto-Firewall**, **Wi-Fi QR Code**, dan **GitHub Releases Self-Updater** — tanpa perlu install Rust, OpenSSL, atau library tambahan di perangkat tujuan.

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
- **Mode Portable (Default) + Mode Background Service (`--install-service`)**:
  - **Mode Portable:** Klik ganda langsung jalan tanpa instalasi (`setup-1click.cmd`).
  - **Mode Service (Survive Reboot):** `--install-service` / `--uninstall-service` / `--service-status` (Windows Service `NT AUTHORITY\SYSTEM`, Linux `systemd`, macOS `launchd`) plus shortcut `install-service.cmd` & `uninstall-service.cmd`.
- **Auto-Firewall Inbound & Outbound**: Otomatis membuka rule firewall saat dijalankan dengan hak Administrator/`root` (Windows `netsh`, Linux `ufw`/`firewalld`/`iptables`, macOS `socketfilterfw`; opsional `--no-firewall`).
- **Info Wi-Fi & QR Code Otomatis di CLI**: Menampilkan **SSID**, **password Wi-Fi aktif**, dan **QR Code Wi-Fi** di terminal saat startup (opsional `--no-qr`).
- **Self-Updater GitHub Releases (`--update`)**: Cek & perbarui binary langsung dari GitHub Releases (`rust-sshd --update` / `--check-update` / `update.cmd`).
- **Aplikasi Android & Android TV (`rust-ssh-android.apk`)**: Wrapper APK native universal (tanpa Termux, tanpa ADB, tanpa root) lengkap dengan kontrol **ADB Wireless (port 5555)** & opsi **Mode Root (`su`)**.

---

## Aplikasi Android & Android TV (`rust-ssh-android.apk`)

Tersedia file APK universal di halaman [GitHub Releases](https://github.com/examinis-heaven/rust-ssh/releases) (`rust-ssh-android.apk`, ~7,85 MB) dengan source code di folder [`android-app/`](android-app/).

### Fitur di Dalam APK
- **Universal 4 ABI dalam 1 APK:** `arm64-v8a`, `armeabi-v7a`, `x86_64`, dan `x86` (membungkus `rust-sshd` sebagai `jniLibs/librust_sshd.so` dengan `useLegacyPackaging = true` agar lolos SELinux Android 7–15+ tanpa root & tanpa Termux).
- **1-Klik START / STOP:** Ramah layar sentuh HP/Tablet sekaligus navigasi remote **D-Pad Android TV / Google TV / STB** (`LEANBACK_LAUNCHER`).
- **SSH + ADB Wireless (Port 5555) Sekaligus:**
  - Checkbox **"Aktifkan ADB Wireless otomatis saat START"** menjalankan `setprop service.adb.tcp.port 5555`, `setprop persist.adb.tcp.port 5555`, dan `setprop ctl.restart adbd` (berjalan langsung pada TV Box `userdebug`/SELinux Permissive seperti Amlogic `p291`, atau lewat `su` jika perangkat sudah root).
  - Dilengkapi status live (`AKTIF / MATI`) serta tombol 1-klik **Aktifkan ADB** dan **Matikan ADB**.
- **Foreground Service & Auto-Start saat Reboot:** Tetap hidup di background saat layar mati (dengan WakeLock/WifiLock + notifikasi permanen & tombol STOP) serta opsi auto-start saat perangkat dinyalakan ulang (`BootReceiver`).
- **Mode Root (`su`) Opsional:** Otomatis mendeteksi binary `su` di perangkat; jika tersedia, dapat menjalankan `rust-sshd` sebagai `uid=0` (`root`).
- **Deteksi IP Android 7–15:** Menampilkan alamat IP Wi-Fi, LAN, dan VPN lewat `ConnectivityManager.getLinkProperties()` + tombol **Copy SSH Command**, shortcut **Izin File (`/sdcard`)** untuk SFTP/SCP, shortcut **Anti-Sleep Baterai**, dan **Live Log**.

### Cara Pakai di HP / Android TV
1. Unduh **`rust-ssh-android.apk`** dari [GitHub Releases](https://github.com/examinis-heaven/rust-ssh/releases) lalu install (atau `adb install -r rust-ssh-android.apk`).
2. Buka aplikasi **Rust SSH Server** → atur Port/User/Password sesuai kebutuhan → klik **START SSH SERVER**.
3. Konek dari PC/HP lain memakai perintah yang tampil di layar:
   ```bash
   ssh -o StrictHostKeyChecking=no -p 2222 admin@<IP-ANDROID>
   # Jika ADB Wireless aktif:
   adb connect <IP-ANDROID>:5555
   ```

### Build APK dari Source (`android-app/`)
```powershell
# 1. Pastikan binary linux-* sudah dibuild (.\build-all.ps1) lalu salin ke jniLibs:
#    bin/linux-arm64/rust-sshd -> android-app/app/src/main/jniLibs/arm64-v8a/librust_sshd.so
#    bin/linux-armv7/rust-sshd -> android-app/app/src/main/jniLibs/armeabi-v7a/librust_sshd.so
#    bin/linux-amd64/rust-sshd -> android-app/app/src/main/jniLibs/x86_64/librust_sshd.so
#    bin/linux-386/rust-sshd   -> android-app/app/src/main/jniLibs/x86/librust_sshd.so
# 2. Build APK release:
cd android-app
.\gradlew.bat assembleRelease
```

---

## Cakupan Pengujian / Tested Scenarios (50+ Skenario)

Server telah diaudit dan diuji menggunakan OpenSSH client (`OpenSSH 9.5` & `OpenSSH 10.5`) serta emulator Android 15 (MuMuPlayer) & TV Box Android 9 (`Amlogic p291`) lintas 9 kategori fitur utama:

| Kategori Pengujian | Cakupan yang Sudah Diuji | Status |
|---|---|---|
| **1. Protokol, Kripto & Rekeying** | Raw TCP banner (RFC 4253 CRLF), `ssh-keyscan` Ed25519, Post-Quantum KEX (`mlkem768x25519-sha256`), Strict KEX (anti-Terrapin), AEAD (`chacha20-poly1305`, `aes256-gcm`), 0 weak algorithms, kompresi `-C` (`zlib@openssh.com`), mid-session rekeying (`RekeyLimit=256K` pada 2 MB / 3x `NEWKEYS`). | **PASS** |
| **2. Autentikasi** | Password valid/invalid, wrong username, empty password rejection, `publickey` via `~/.ssh/authorized_keys` & `--authorized-keys`, verifikasi tanpa false `PK_OK`, iklan metode bersih (`publickey,password`), retry password 3x (`MaxAuthTries`), persistensi `host_key_ed25519` antar restart. | **PASS** |
| **3. Non-Interactive `exec`** | Eksekusi dasar, double-quote (`echo "HELLO WORLD"`, `cmd /c "..."`, PowerShell one-liner), propagasi exit code (`0`, `1`, `42`), pemisahan stdout vs stderr, stdin piping & EOF, transfer stdout 2 MB, stdin biner 512 KB & stdout biner 64 KB (SHA256 100% cocok), UTF-8/Unicode, `SetEnv`, 6x sesi concurrent & 8x sequential cepat. | **PASS** |
| **4. Interactive Shell & PTY** | Windows **ConPTY** (`IsInput/Output/ErrorRedirected=False`), VT100/ANSI, terminal resize real-time (`80x24 -> 115x42`), `Ctrl+C` (`0x03`) menghentikan proses berjalan (`ping -n 30`), mode PTY (`-t`/`-tt`) vs No-PTY (`-T`), escape sequence (`~?`/`~.`). | **PASS** |
| **5. SFTP (`subsystem sftp`)** | Connect, `pwd`, `ls`, `ls -la`, `mkdir`, `cd`, `put`/`get` teks & file biner 512 KB (SHA256 100% cocok), nama file berspasi, `rename`, `rm`, `rmdir`, error recovery. | **PASS** |
| **6. SCP (Modern & Legacy)** | `scp` default (SFTP mode) 128 KB, `scp -O` (legacy protocol), `scp -r` direktori bersarang — semua SHA256 100% cocok. | **PASS** |
| **7. Port Forwarding & Tunneling** | Tunnel-only (`-N`), Local Forwarding (`-L`) + unreachable target EOF bersih, Remote Forwarding (`-R` / `tcpip-forward`) dua arah, Dynamic SOCKS5 (`-D`), Stdio Forwarding (`-W`), ProxyJump (`-J`). | **PASS** |
| **8. Fitur Lanjutan & Android APK** | `ControlMaster` multiplexing (`-O check`, 3 channel paralel di 1 TCP, `-O exit`), Idle Keepalive, Wi-Fi QR Code CLI, `--check-update`, `--service-status`, serta APK Android (`rust-ssh-android.apk`) teruji di Android 9 TV Box & Android 15 (deteksi IP `ConnectivityManager` + ekstraksi `librust_sshd.so`). | **PASS** |
| **9. Ketahanan & Multi-Platform** | Abrupt `SIGKILL` & cleanup proses orphan, 5+ half-open TCP socket + stress 10/10 koneksi berturut-turut tanpa hang banner (handshake timeout 15s), serta cross-compile penuh **12 target platform**. | **PASS** |

---

## Dukungan 12 Target Multi-Platform (+ Android APK)

| Target Folder | Perangkat Elektronik yang Didukung |
|---|---|
| `rust-ssh-android.apk` | HP Android, Tablet, Android TV, Google TV, STB (4 ABI universal, 1-klik) |
| `windows-amd64` | PC / Laptop Windows 64-bit |
| `windows-arm64` | Laptop Windows ARM (Snapdragon / Surface) |
| `windows-386` | PC / Laptop / POS Windows 32-bit lama |
| `linux-amd64` | PC/Server Linux, Chromebook x64, NAS (Synology/QNAP), Steam Deck |
| `linux-arm64` | HP Android 64-bit (Termux/ADB), Android TV / Fire TV, STB modern, Raspberry Pi 3/4/5 |
| `linux-armv7` | Android TV / STB 32-bit, HP Android lama, Raspberry Pi 2/3/4 (32-bit OS) |
| `linux-arm` | Raspberry Pi Zero / Pi 1, embedded ARMv6 |
| `linux-386` | Netbook/PC Linux 32-bit lama, iPhone/iPad via app iSH |
| `linux-riscv64` | Board RISC-V (VisionFive, Milk-V, Orange Pi RV) |
| `macos-amd64` | Mac Intel |
| `macos-arm64` | Mac Apple Silicon (M1 / M2 / M3 / M4) |
| `freebsd-amd64` | TrueNAS, pfSense / OPNsense, FreeBSD Server |

---

## Cara Pakai 1-Click (Tanpa Install Rust)

Unduh paket **`ssh-realese.zip`** (atau langsung **`rust-ssh-android.apk`** untuk Android/TV) dari halaman [GitHub Releases](https://github.com/examinis-heaven/rust-ssh/releases), ekstrak ke flashdisk atau perangkat tujuan, lalu:

- **Windows (Portable):** Klik ganda **`setup-1click.cmd`** *(atau klik kanan → **Run as administrator** agar rule firewall Inbound/Outbound otomatis dibuat).*
- **Windows (Background Service / Survive Reboot):** Klik kanan **`install-service.cmd`** → **Run as administrator** *(untuk mencopot: `uninstall-service.cmd`)*.
- **macOS:** Klik ganda **`setup-macos.command`** di Finder *(otomatis hapus blokir Gatekeeper & jalankan SSH server)*.
- **Linux / FreeBSD / Termux:**
  ```bash
  sh setup-1click.cmd
  # Atau pasang sebagai systemd service (Linux):
  sh install-service.cmd
  ```
- **Android / Android TV:** Install **`rust-ssh-android.apk`** → klik **START SSH SERVER**.
- **Auto-Update dari GitHub Releases:** Jalankan **`update.cmd`** (atau `rust-sshd --update`).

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
# Windows (otomatis menyinkronkan ke ssh-realese/)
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
