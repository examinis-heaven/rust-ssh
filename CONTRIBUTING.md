# Contributing to rust-ssh

Proyek ini adalah **100% Open Source** dan terbuka untuk siapa saja yang ingin ikut berkontribusi! / This project is **100% Open Source** and welcomes contributors from everywhere!

## Cara Berkontribusi / How to Contribute

1. **Fork** repository ini ke akun GitHub Anda.
2. **Clone** hasil fork Anda:
   ```bash
   git clone https://github.com/<username-anda>/rust-ssh.git
   cd rust-ssh
   ```
3. Buat **branch baru** untuk fitur atau perbaikan bug:
   ```bash
   git checkout -b feat/nama-fitur
   ```
4. Lakukan perubahan kode, lalu pastikan lolos pemeriksaan & build:
   ```bash
   cargo fmt --check
   cargo check
   cargo build --release
   ```
5. **Commit** dan **push** ke fork Anda, lalu buka **Pull Request (PR)** ke branch `main`.

## Ide Kontribusi yang Sangat Diterima
- Dukungan PTY native (`ConPTY` di Windows / `openpty` di Unix) untuk sesi terminal interaktif penuh (vim, htop, tmux).
- Dukungan target platform tambahan (misal OpenWrt MIPS, NetBSD, OpenBSD).
- Peningkatan keamanan (rate limiting, fail2ban/IP allowlist, host key rotation).
- Dokumentasi, pengujian otomatis (integration tests), dan perbaikan bug.

## Lisensi Kontribusi / Contribution Licensing

Kecuali dinyatakan lain secara eksplisit, setiap kontribusi yang Anda kirimkan untuk dimasukkan ke dalam proyek ini akan dilisensikan ganda di bawah **MIT OR Apache-2.0** (lihat [LICENSE-MIT](LICENSE-MIT) dan [LICENSE-APACHE](LICENSE-APACHE)), tanpa syarat tambahan apa pun.
