#[allow(unused_imports)]
use tracing::{debug, info};

/// Best-effort automatic firewall configuration (Inbound + Outbound, all profiles)
/// across Windows, Linux (ufw / firewalld / iptables), and macOS (Application Firewall).
/// Uses standard OS firewall CLIs and requires Administrator/root privileges to modify rules.
pub fn ensure_firewall_rules(port: u16) {
    #[cfg(windows)]
    configure_windows_firewall(port);

    #[cfg(target_os = "linux")]
    configure_linux_firewall(port);

    #[cfg(target_os = "macos")]
    configure_macos_firewall(port);

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        debug!("Firewall auto-configuration is not needed/implemented on this OS (port {port})");
    }
}

#[cfg(windows)]
fn configure_windows_firewall(port: u16) {
    use std::process::Command;

    // Quick check for Administrator privileges via `net session`
    let is_admin = Command::new("net")
        .arg("session")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !is_admin {
        info!(
            "Firewall: tidak berjalan sebagai Administrator — lewati auto-rule (klik 'Allow access' jika popup muncul, atau jalankan sebagai Administrator untuk auto inbound/outbound)."
        );
        return;
    }

    let port_str = port.to_string();
    let rule_in = format!("Portable-RustSSH-In-{port}");
    let rule_out = format!("Portable-RustSSH-Out-{port}");

    let mut applied = 0usize;

    // 1. Inbound TCP port rule (Domain, Private, Public)
    if ensure_netsh_rule(
        &rule_in,
        &[
            "advfirewall",
            "firewall",
            "add",
            "rule",
            &format!("name={rule_in}"),
            "dir=in",
            "action=allow",
            "protocol=TCP",
            &format!("localport={port_str}"),
            "profile=any",
            "enable=yes",
        ],
    ) {
        applied += 1;
    }

    // 2. Outbound TCP port rule (Domain, Private, Public)
    if ensure_netsh_rule(
        &rule_out,
        &[
            "advfirewall",
            "firewall",
            "add",
            "rule",
            &format!("name={rule_out}"),
            "dir=out",
            "action=allow",
            "protocol=TCP",
            &format!("localport={port_str}"),
            "profile=any",
            "enable=yes",
        ],
    ) {
        applied += 1;
    }

    // 3. Program-level Inbound + Outbound rules so -L/-D/-R port forwarding also gets full access
    if let Ok(exe_path) = std::env::current_exe() {
        let exe_str = exe_path.to_string_lossy().into_owned();
        let app_in = "Portable-RustSSH-App-In";
        let app_out = "Portable-RustSSH-App-Out";

        // Refresh program rule in case the portable folder moved to a new path/drive
        let _ = Command::new("netsh")
            .args(["advfirewall", "firewall", "delete", "rule", &format!("name={app_in}")])
            .output();
        let _ = Command::new("netsh")
            .args(["advfirewall", "firewall", "delete", "rule", &format!("name={app_out}")])
            .output();

        if Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={app_in}"),
                "dir=in",
                "action=allow",
                &format!("program={exe_str}"),
                "profile=any",
                "enable=yes",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            applied += 1;
        }

        if Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={app_out}"),
                "dir=out",
                "action=allow",
                &format!("program={exe_str}"),
                "profile=any",
                "enable=yes",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            applied += 1;
        }
    }

    if applied > 0 {
        info!(
            "Firewall: Windows Defender Firewall Inbound & Outbound aktif (port {port} + binary, all profiles)."
        );
    }
}

#[cfg(windows)]
fn ensure_netsh_rule(rule_name: &str, add_args: &[&str]) -> bool {
    use std::process::Command;

    let exists = Command::new("netsh")
        .args(["advfirewall", "firewall", "show", "rule", &format!("name={rule_name}")])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if exists {
        return true;
    }

    Command::new("netsh")
        .args(add_args)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn configure_linux_firewall(port: u16) {
    use std::process::Command;

    let is_root = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim() == "0")
        .unwrap_or(false);

    if !is_root {
        debug!("Firewall: not running as root on Linux; skipping auto firewall rules.");
        return;
    }

    let port_tcp = format!("{port}/tcp");
    let port_str = port.to_string();

    // 1. UFW (Ubuntu / Debian)
    if Command::new("ufw")
        .args(["allow", "in", &port_tcp])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        let _ = Command::new("ufw").args(["allow", "out", &port_tcp]).output();
        info!("Firewall: UFW Inbound & Outbound diizinkan untuk port {port_tcp}.");
        return;
    }

    // 2. firewalld (RHEL / CentOS / Fedora / Rocky)
    if Command::new("firewall-cmd")
        .args(["--add-port", &port_tcp])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        let _ = Command::new("firewall-cmd")
            .args(["--permanent", "--add-port", &port_tcp])
            .output();
        info!("Firewall: firewalld diizinkan untuk port {port_tcp}.");
        return;
    }

    // 3. iptables fallback (Alpine / OpenWrt / minimal Linux)
    let in_exists = Command::new("iptables")
        .args(["-C", "INPUT", "-p", "tcp", "--dport", &port_str, "-j", "ACCEPT"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !in_exists {
        let _ = Command::new("iptables")
            .args(["-I", "INPUT", "-p", "tcp", "--dport", &port_str, "-j", "ACCEPT"])
            .output();
    }

    let out_exists = Command::new("iptables")
        .args(["-C", "OUTPUT", "-p", "tcp", "--sport", &port_str, "-j", "ACCEPT"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !out_exists {
        let _ = Command::new("iptables")
            .args(["-I", "OUTPUT", "-p", "tcp", "--sport", &port_str, "-j", "ACCEPT"])
            .output();
    }
    info!("Firewall: iptables INPUT & OUTPUT diizinkan untuk port {port_tcp}.");
}

#[cfg(target_os = "macos")]
fn configure_macos_firewall(_port: u16) {
    use std::process::Command;

    let is_root = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim() == "0")
        .unwrap_or(false);

    if !is_root {
        debug!("Firewall: not running as root on macOS; skipping socketfilterfw auto-allow.");
        return;
    }

    if let Ok(exe_path) = std::env::current_exe() {
        let exe_str = exe_path.to_string_lossy().into_owned();
        let fw = "/usr/libexec/ApplicationFirewall/socketfilterfw";
        let _ = Command::new(fw).args(["--add", &exe_str]).output();
        if Command::new(fw)
            .args(["--unblockapp", &exe_str])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            info!("Firewall: macOS Application Firewall diizinkan untuk {exe_str}.");
        }
    }
}
