use anyhow::Result;

use crate::config::Cli;

#[allow(dead_code)]
pub const SERVICE_NAME: &str = "rust-sshd";
#[cfg(windows)]
const SERVICE_DISPLAY_NAME: &str = "Rust Portable SSH Server (rust-sshd)";
#[cfg(windows)]
const SERVICE_DESCRIPTION: &str =
    "OpenSSH-compatible portable SSH & SFTP server written in Rust (auto-start background service).";

pub fn install_service(cli: &Cli) -> Result<()> {
    #[cfg(windows)]
    return windows_impl::install_service(cli);

    #[cfg(target_os = "linux")]
    return linux_impl::install_service(cli);

    #[cfg(target_os = "macos")]
    return macos_impl::install_service(cli);

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = cli;
        anyhow::bail!(
            "Mode --install-service belum didukung otomatis di OS ini; gunakan mode portable langsung."
        );
    }
}

pub fn uninstall_service() -> Result<()> {
    #[cfg(windows)]
    return windows_impl::uninstall_service();

    #[cfg(target_os = "linux")]
    return linux_impl::uninstall_service();

    #[cfg(target_os = "macos")]
    return macos_impl::uninstall_service();

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        anyhow::bail!("Mode --uninstall-service belum didukung otomatis di OS ini.");
    }
}

pub fn service_status() -> Result<()> {
    #[cfg(windows)]
    return windows_impl::service_status();

    #[cfg(target_os = "linux")]
    return linux_impl::service_status();

    #[cfg(target_os = "macos")]
    return macos_impl::service_status();

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        println!("Service status tidak tersedia di OS ini (gunakan mode portable).");
        Ok(())
    }
}

#[cfg(windows)]
pub fn run_windows_service(cli: Cli) -> Result<()> {
    windows_impl::run_service(cli)
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::OnceLock;
    use std::time::Duration;

    use anyhow::{Context, Result, bail};
    use tokio::sync::watch;
    use windows_service::service::{
        ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
        ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
    use windows_service::{define_windows_service, service_dispatcher};

    use super::{SERVICE_DESCRIPTION, SERVICE_DISPLAY_NAME, SERVICE_NAME};
    use crate::config::Cli;
    use crate::firewall;

    static SERVICE_CLI: OnceLock<Cli> = OnceLock::new();

    fn install_dir() -> PathBuf {
        let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
        PathBuf::from(base).join("rust-sshd")
    }

    fn is_admin() -> bool {
        Command::new("net")
            .arg("session")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn install_service(cli: &Cli) -> Result<()> {
        if !is_admin() {
            bail!(
                "Hak Administrator diperlukan untuk --install-service. Klik kanan lalu pilih 'Run as administrator'."
            );
        }

        let dir = install_dir();
        fs::create_dir_all(&dir)
            .with_context(|| format!("gagal membuat direktori {}", dir.display()))?;

        let target_exe = dir.join("rust-sshd.exe");
        let current_exe =
            std::env::current_exe().context("gagal membaca path binary saat ini")?;

        // Stop & remove existing service if already installed (clean upgrade)
        let manager = ServiceManager::local_computer(
            None::<&str>,
            ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
        )
        .context("gagal terhubung ke Windows Service Control Manager")?;

        if let Ok(existing) = manager.open_service(
            SERVICE_NAME,
            ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS,
        ) {
            let _ = existing.stop();
            for _ in 0..20 {
                if let Ok(st) = existing.query_status()
                    && st.current_state == ServiceState::Stopped
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            let _ = existing.delete();
            drop(existing);
            std::thread::sleep(Duration::from_millis(500));
        }

        // Copy portable binary into %ProgramData%\rust-sshd so the service survives USB removal & reboot
        if current_exe != target_exe {
            fs::copy(&current_exe, &target_exe).with_context(|| {
                format!(
                    "gagal menyalin binary dari {} ke {}",
                    current_exe.display(),
                    target_exe.display()
                )
            })?;
        }

        let host_key_path = cli
            .host_key
            .clone()
            .unwrap_or_else(|| dir.join("host_key_ed25519"));

        // Ensure Windows Firewall inbound & outbound rules for port & installed binary
        if !cli.no_firewall {
            firewall::ensure_firewall_rules(cli.port);
            let exe_str = target_exe.to_string_lossy().into_owned();
            let _ = Command::new("netsh")
                .args(["advfirewall", "firewall", "delete", "rule", "name=Portable-RustSSH-App-In"])
                .output();
            let _ = Command::new("netsh")
                .args(["advfirewall", "firewall", "delete", "rule", "name=Portable-RustSSH-App-Out"])
                .output();
            let _ = Command::new("netsh")
                .args([
                    "advfirewall",
                    "firewall",
                    "add",
                    "rule",
                    "name=Portable-RustSSH-App-In",
                    "dir=in",
                    "action=allow",
                    &format!("program={exe_str}"),
                    "profile=any",
                    "enable=yes",
                ])
                .output();
            let _ = Command::new("netsh")
                .args([
                    "advfirewall",
                    "firewall",
                    "add",
                    "rule",
                    "name=Portable-RustSSH-App-Out",
                    "dir=out",
                    "action=allow",
                    &format!("program={exe_str}"),
                    "profile=any",
                    "enable=yes",
                ])
                .output();
        }

        let launch_arguments: Vec<OsString> = cli
            .service_launch_args(&host_key_path, true)
            .into_iter()
            .map(OsString::from)
            .collect();

        let service_info = ServiceInfo {
            name: OsString::from(SERVICE_NAME),
            display_name: OsString::from(SERVICE_DISPLAY_NAME),
            service_type: ServiceType::OWN_PROCESS,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: target_exe.clone(),
            launch_arguments,
            dependencies: vec![],
            account_name: None, // NT AUTHORITY\SYSTEM
            account_password: None,
        };

        let service = manager
            .create_service(
                &service_info,
                ServiceAccess::CHANGE_CONFIG | ServiceAccess::START | ServiceAccess::QUERY_STATUS,
            )
            .context("gagal mendaftarkan Windows Service rust-sshd")?;

        let _ = service.set_description(SERVICE_DESCRIPTION);

        // Configure automatic recovery on unexpected failure
        let _ = Command::new("sc.exe")
            .args([
                "failure",
                SERVICE_NAME,
                "reset=",
                "86400",
                "actions=",
                "restart/5000/restart/10000/restart/30000",
            ])
            .output();

        service
            .start(&[] as &[OsString])
            .context("service terdaftar tetapi gagal dijalankan")?;

        println!("========================================================");
        println!("  [OK] Windows Service '{SERVICE_NAME}' berhasil dipasang!");
        println!("========================================================");
        println!("  Binary   : {}", target_exe.display());
        println!("  Host Key : {}", host_key_path.display());
        println!("  Akun     : NT AUTHORITY\\SYSTEM (Auto-Start / Survive Reboot)");
        println!("  Port     : {}", cli.port);
        println!("  Status   : RUNNING");
        println!("  Hapus    : rust-sshd.exe --uninstall-service");
        println!("========================================================");
        Ok(())
    }

    pub fn uninstall_service() -> Result<()> {
        if !is_admin() {
            bail!(
                "Hak Administrator diperlukan untuk --uninstall-service. Klik kanan lalu pilih 'Run as administrator'."
            );
        }

        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .context("gagal terhubung ke Windows Service Control Manager")?;

        match manager.open_service(
            SERVICE_NAME,
            ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS,
        ) {
            Ok(service) => {
                let _ = service.stop();
                for _ in 0..20 {
                    if let Ok(st) = service.query_status()
                        && st.current_state == ServiceState::Stopped
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                service
                    .delete()
                    .context("gagal menghapus Windows Service rust-sshd")?;
                println!("[OK] Windows Service '{SERVICE_NAME}' berhasil dihentikan dan dihapus.");
            }
            Err(_) => {
                println!("[INFO] Windows Service '{SERVICE_NAME}' tidak ditemukan (sudah dihapus).");
            }
        }

        let target_exe = install_dir().join("rust-sshd.exe");
        if target_exe.exists() {
            let _ = fs::remove_file(&target_exe);
        }
        Ok(())
    }

    pub fn service_status() -> Result<()> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .context("gagal terhubung ke Windows Service Control Manager")?;

        match manager.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS) {
            Ok(service) => {
                let st = service.query_status()?;
                println!("Service '{SERVICE_NAME}': {:?}", st.current_state);
            }
            Err(_) => {
                println!("Service '{SERVICE_NAME}': NOT INSTALLED (hanya mode portable)");
            }
        }
        Ok(())
    }

    pub fn run_service(cli: Cli) -> Result<()> {
        let _ = SERVICE_CLI.set(cli);
        service_dispatcher::start(SERVICE_NAME, ffi_service_main)
            .context("gagal menjalankan Windows Service dispatcher")?;
        Ok(())
    }

    define_windows_service!(ffi_service_main, my_service_main);

    fn my_service_main(_arguments: Vec<OsString>) {
        let _ = run_service_inner();
    }

    fn run_service_inner() -> Result<()> {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let event_handler = move |control_event| -> ServiceControlHandlerResult {
            match control_event {
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                ServiceControl::Stop | ServiceControl::Shutdown => {
                    let _ = shutdown_tx.send(true);
                    ServiceControlHandlerResult::NoError
                }
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        };

        let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)?;

        status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })?;

        let cli = SERVICE_CLI
            .get()
            .cloned()
            .unwrap_or_else(|| clap::Parser::parse());

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let run_res = rt.block_on(crate::run_ssh_server(cli, shutdown_rx, true));

        let exit_code = if run_res.is_ok() {
            ServiceExitCode::Win32(0)
        } else {
            ServiceExitCode::Win32(1)
        };

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Stopped,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code,
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });

        run_res
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::process::Command;

    use anyhow::{Context, Result, bail};

    use super::SERVICE_NAME;
    use crate::config::Cli;

    const BIN_PATH: &str = "/usr/local/bin/rust-sshd";
    const UNIT_PATH: &str = "/etc/systemd/system/rust-sshd.service";
    const ETC_DIR: &str = "/etc/rust-sshd";

    fn ensure_root() -> Result<()> {
        let is_root = Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim() == "0")
            .unwrap_or(false);
        if !is_root {
            bail!("Hak root diperlukan. Jalankan dengan 'sudo rust-sshd --install-service ...'");
        }
        Ok(())
    }

    fn shell_quote(s: &str) -> String {
        if s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '='))
        {
            s.to_string()
        } else {
            format!("'{}'", s.replace('\'', "'\\''"))
        }
    }

    pub fn install_service(cli: &Cli) -> Result<()> {
        ensure_root()?;

        let current_exe = std::env::current_exe()?;
        let target_exe = PathBuf::from(BIN_PATH);
        fs::create_dir_all(ETC_DIR)?;

        if current_exe != target_exe {
            let _ = Command::new("systemctl").args(["stop", SERVICE_NAME]).output();
            fs::copy(&current_exe, &target_exe)
                .with_context(|| format!("gagal menyalin binary ke {BIN_PATH}"))?;
            fs::set_permissions(&target_exe, fs::Permissions::from_mode(0o755))?;
        }

        let host_key_path = cli
            .host_key
            .clone()
            .unwrap_or_else(|| PathBuf::from(ETC_DIR).join("host_key_ed25519"));

        let args = cli
            .service_launch_args(&host_key_path, false)
            .into_iter()
            .map(|a| shell_quote(&a))
            .collect::<Vec<_>>()
            .join(" ");

        let unit = format!(
            "[Unit]\n\
             Description=Rust Portable SSH & SFTP Server (rust-sshd)\n\
             After=network-online.target\n\
             Wants=network-online.target\n\n\
             [Service]\n\
             Type=simple\n\
             ExecStart={BIN_PATH} {args}\n\
             Restart=always\n\
             RestartSec=3\n\n\
             [Install]\n\
             WantedBy=multi-user.target\n"
        );

        fs::write(UNIT_PATH, unit).with_context(|| format!("gagal menulis {UNIT_PATH}"))?;

        let status = Command::new("systemctl").arg("daemon-reload").status()?;
        if !status.success() {
            bail!("systemctl daemon-reload gagal");
        }
        let status = Command::new("systemctl")
            .args(["enable", "--now", SERVICE_NAME])
            .status()?;
        if !status.success() {
            bail!("systemctl enable --now {SERVICE_NAME} gagal");
        }

        println!("[OK] systemd service '{SERVICE_NAME}' berhasil dipasang & aktif (survive reboot).");
        println!("     Binary   : {BIN_PATH}");
        println!("     Unit     : {UNIT_PATH}");
        println!("     Host Key : {}", host_key_path.display());
        Ok(())
    }

    pub fn uninstall_service() -> Result<()> {
        ensure_root()?;
        let _ = Command::new("systemctl")
            .args(["disable", "--now", SERVICE_NAME])
            .status();
        let _ = fs::remove_file(UNIT_PATH);
        let _ = Command::new("systemctl").arg("daemon-reload").status();
        let _ = fs::remove_file(BIN_PATH);
        println!("[OK] systemd service '{SERVICE_NAME}' berhasil dihapus.");
        Ok(())
    }

    pub fn service_status() -> Result<()> {
        let _ = Command::new("systemctl")
            .args(["status", SERVICE_NAME, "--no-pager"])
            .status();
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos_impl {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::process::Command;

    use anyhow::{Context, Result, bail};

    use crate::config::Cli;

    const BIN_PATH: &str = "/usr/local/bin/rust-sshd";
    const LABEL: &str = "com.rust-sshd";
    const PLIST_PATH: &str = "/Library/LaunchDaemons/com.rust-sshd.plist";
    const ETC_DIR: &str = "/etc/rust-sshd";

    fn ensure_root() -> Result<()> {
        let is_root = Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim() == "0")
            .unwrap_or(false);
        if !is_root {
            bail!("Hak root diperlukan. Jalankan dengan 'sudo rust-sshd --install-service ...'");
        }
        Ok(())
    }

    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    pub fn install_service(cli: &Cli) -> Result<()> {
        ensure_root()?;

        let current_exe = std::env::current_exe()?;
        let target_exe = PathBuf::from(BIN_PATH);
        fs::create_dir_all("/usr/local/bin")?;
        fs::create_dir_all(ETC_DIR)?;

        let _ = Command::new("launchctl")
            .args(["unload", "-w", PLIST_PATH])
            .output();

        if current_exe != target_exe {
            fs::copy(&current_exe, &target_exe)
                .with_context(|| format!("gagal menyalin binary ke {BIN_PATH}"))?;
            fs::set_permissions(&target_exe, fs::Permissions::from_mode(0o755))?;
        }

        let host_key_path = cli
            .host_key
            .clone()
            .unwrap_or_else(|| PathBuf::from(ETC_DIR).join("host_key_ed25519"));

        let mut arg_xml = format!("    <string>{BIN_PATH}</string>\n");
        for arg in cli.service_launch_args(&host_key_path, false) {
            arg_xml.push_str(&format!("    <string>{}</string>\n", xml_escape(&arg)));
        }

        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
               <key>Label</key>\n\
               <string>{LABEL}</string>\n\
               <key>ProgramArguments</key>\n\
               <array>\n\
             {arg_xml}  </array>\n\
               <key>RunAtLoad</key>\n\
               <true/>\n\
               <key>KeepAlive</key>\n\
               <true/>\n\
             </dict>\n\
             </plist>\n"
        );

        fs::write(PLIST_PATH, plist).with_context(|| format!("gagal menulis {PLIST_PATH}"))?;

        let status = Command::new("launchctl")
            .args(["load", "-w", PLIST_PATH])
            .status()?;
        if !status.success() {
            bail!("launchctl load gagal");
        }

        println!("[OK] macOS LaunchDaemon '{LABEL}' berhasil dipasang & aktif (survive reboot).");
        println!("     Binary   : {BIN_PATH}");
        println!("     Plist    : {PLIST_PATH}");
        Ok(())
    }

    pub fn uninstall_service() -> Result<()> {
        ensure_root()?;
        let _ = Command::new("launchctl")
            .args(["unload", "-w", PLIST_PATH])
            .status();
        let _ = fs::remove_file(PLIST_PATH);
        let _ = fs::remove_file(BIN_PATH);
        println!("[OK] macOS LaunchDaemon '{LABEL}' berhasil dihapus.");
        Ok(())
    }

    pub fn service_status() -> Result<()> {
        let _ = Command::new("launchctl").args(["list", LABEL]).status();
        Ok(())
    }
}
