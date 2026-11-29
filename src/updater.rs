use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Clean up leftover `.old` executable left after a Windows self-update.
pub fn cleanup_old_binary() {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("exe.old");
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

/// Returns the `bin/<os>-<arch>/<bin>` entry path inside `ssh-realese.zip` for this build target.
pub fn platform_zip_entry() -> Option<&'static str> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Some("bin/windows-amd64/rust-sshd.exe");
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return Some("bin/windows-arm64/rust-sshd.exe");
    #[cfg(all(target_os = "windows", target_arch = "x86"))]
    return Some("bin/windows-386/rust-sshd.exe");

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Some("bin/linux-amd64/rust-sshd");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Some("bin/linux-arm64/rust-sshd");
    #[cfg(all(target_os = "linux", target_arch = "arm", target_env = "musl"))]
    {
        #[cfg(target_feature = "v7")]
        return Some("bin/linux-armv7/rust-sshd");
        #[cfg(not(target_feature = "v7"))]
        return Some("bin/linux-arm/rust-sshd");
    }
    #[cfg(all(target_os = "linux", target_arch = "x86"))]
    return Some("bin/linux-386/rust-sshd");
    #[cfg(all(target_os = "linux", target_arch = "riscv64"))]
    return Some("bin/linux-riscv64/rust-sshd");

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Some("bin/macos-amd64/rust-sshd");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Some("bin/macos-arm64/rust-sshd");

    #[cfg(all(target_os = "freebsd", target_arch = "x86_64"))]
    return Some("bin/freebsd-amd64/rust-sshd");

    #[allow(unreachable_code)]
    None
}

struct ReleaseInfo {
    tag_name: String,
    version: String,
    zip_url: String,
    html_url: String,
}

fn parse_semver(s: &str) -> (u64, u64, u64) {
    let clean = s.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|x| x.split('-').next())
        .and_then(|x| x.parse().ok())
        .unwrap_or(0);
    (major, minor, patch)
}

fn fetch_url_text(url: &str) -> Result<String> {
    let ua = format!("rust-sshd/{CURRENT_VERSION}");

    // Try `curl` first (built-in on Windows 10/11, macOS, and most Linux/Termux)
    if let Ok(out) = Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: {ua}"),
            url,
        ])
        .output()
        && out.status.success()
    {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }

    // Fallback to `wget` (BusyBox / Alpine / minimal Linux)
    if let Ok(out) = Command::new("wget")
        .args(["-qO-", &format!("--header=User-Agent: {ua}"), url])
        .output()
        && out.status.success()
    {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }

    bail!("gagal mengambil data dari {url} (pastikan koneksi internet aktif dan `curl` atau `wget` tersedia)")
}

fn download_file(url: &str, dest: &Path) -> Result<()> {
    let ua = format!("rust-sshd/{CURRENT_VERSION}");
    let dest_str = dest.to_string_lossy().into_owned();

    if let Ok(status) = Command::new("curl")
        .args(["-fL", "--progress-bar", "-H", &format!("User-Agent: {ua}"), "-o", &dest_str, url])
        .status()
        && status.success()
    {
        return Ok(());
    }

    if let Ok(status) = Command::new("wget")
        .args(["-O", &dest_str, &format!("--header=User-Agent: {ua}"), url])
        .status()
        && status.success()
    {
        return Ok(());
    }

    bail!("gagal mengunduh file rilis dari {url}")
}

fn fetch_latest_release(repo: &str) -> Result<ReleaseInfo> {
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let body = fetch_url_text(&api_url)?;
    let json: Value =
        serde_json::from_str(&body).context("gagal mem-parse JSON GitHub Releases API")?;

    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("tag_name tidak ditemukan pada GitHub Release terbaru"))?
        .to_string();
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("daftar assets tidak ditemukan pada rilis {tag_name}"))?;

    let zip_url = assets
        .iter()
        .find_map(|a| {
            let name = a.get("name")?.as_str()?;
            if name.ends_with(".zip") {
                a.get("browser_download_url")?.as_str().map(String::from)
            } else {
                None
            }
        })
        .ok_or_else(|| anyhow!("file .zip portable tidak ditemukan di assets rilis {tag_name}"))?;

    let version = tag_name.trim_start_matches('v').to_string();
    Ok(ReleaseInfo {
        tag_name,
        version,
        zip_url,
        html_url,
    })
}

pub fn check_update(repo: &str) -> Result<()> {
    println!("Memeriksa pembaruan dari GitHub Releases ({repo})...");
    let rel = fetch_latest_release(repo)?;
    let cur = parse_semver(CURRENT_VERSION);
    let latest = parse_semver(&rel.version);

    println!("  Versi saat ini : v{CURRENT_VERSION}");
    println!("  Versi terbaru  : {}", rel.tag_name);
    if latest > cur {
        println!("  Status         : UPDATE TERSEDIA!");
        println!("  Rilis          : {}", rel.html_url);
        println!("  Jalankan       : rust-sshd --update");
    } else {
        println!("  Status         : Sudah versi terbaru.");
    }
    Ok(())
}

pub fn self_update(repo: &str, force: bool) -> Result<()> {
    let entry_path = platform_zip_entry()
        .ok_or_else(|| anyhow!("Platform ini belum memiliki pemetaan auto-update otomatis."))?;

    println!("Memeriksa pembaruan dari GitHub Releases ({repo})...");
    let rel = fetch_latest_release(repo)?;
    let cur = parse_semver(CURRENT_VERSION);
    let latest = parse_semver(&rel.version);

    println!("  Versi saat ini : v{CURRENT_VERSION}");
    println!("  Versi terbaru  : {}", rel.tag_name);

    if latest <= cur && !force {
        println!("[OK] rust-sshd sudah menggunakan versi terbaru (v{CURRENT_VERSION}).");
        return Ok(());
    }

    let tmp_zip = std::env::temp_dir().join(format!("rust-sshd-update-{}.zip", rel.tag_name));
    println!("Mengunduh {} ...", rel.zip_url);
    download_file(&rel.zip_url, &tmp_zip)?;

    println!("Mengekstrak binary target ({entry_path})...");
    let zip_file = File::open(&tmp_zip).context("gagal membuka arsip zip hasil unduhan")?;
    let mut archive =
        zip::ZipArchive::new(zip_file).context("file unduhan bukan arsip zip yang valid")?;

    // Match both forward-slash and backslash zip entry names
    let alt_entry = entry_path.replace('/', "\\");
    let member_idx = archive
        .index_for_name(entry_path)
        .or_else(|| archive.index_for_name(&alt_entry))
        .ok_or_else(|| anyhow!("binary '{entry_path}' tidak ditemukan di dalam arsip rilis"))?;
    let mut member = archive.by_index(member_idx)?;

    let current_exe = std::env::current_exe().context("gagal membaca lokasi binary saat ini")?;
    let staging_path = make_staging_path(&current_exe);

    {
        let mut out = File::create(&staging_path)
            .with_context(|| format!("gagal membuat file sementara {}", staging_path.display()))?;
        io::copy(&mut member, &mut out).context("gagal menyalin binary dari zip")?;
    }
    drop(member);
    drop(archive);
    let _ = fs::remove_file(&tmp_zip);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staging_path, fs::Permissions::from_mode(0o755))?;
    }

    replace_executable(&current_exe, &staging_path)?;

    println!("========================================================");
    println!("  [OK] Update berhasil: v{CURRENT_VERSION} -> {}", rel.tag_name);
    println!("  Binary : {}", current_exe.display());
    println!("========================================================");
    Ok(())
}

fn make_staging_path(exe: &Path) -> PathBuf {
    let mut name = exe
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "rust-sshd".into());
    name.push(".new");
    exe.with_file_name(name)
}

fn replace_executable(current_exe: &Path, staging_path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let backup = current_exe.with_extension("exe.old");
        let _ = fs::remove_file(&backup);
        fs::rename(current_exe, &backup).with_context(|| {
            format!(
                "gagal memindahkan binary lama {} -> {}",
                current_exe.display(),
                backup.display()
            )
        })?;
        if let Err(e) = fs::rename(staging_path, current_exe) {
            // Rollback on failure
            let _ = fs::rename(&backup, current_exe);
            return Err(e).context("gagal mengganti binary baru (rollback dilakukan)");
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        fs::rename(staging_path, current_exe).with_context(|| {
            format!(
                "gagal mengganti binary {} -> {}",
                staging_path.display(),
                current_exe.display()
            )
        })?;
        Ok(())
    }
}
