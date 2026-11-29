use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Parser;
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::{MethodKind, MethodSet};
use subtle::ConstantTimeEq;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "rust-sshd",
    version,
    about = "Portable multi-platform OpenSSH-compatible SSH & SFTP server in Rust"
)]
pub struct Cli {
    /// Port to listen on
    #[arg(short = 'p', long = "port", default_value_t = 2222)]
    pub port: u16,

    /// Bind address / host
    #[arg(short = 'H', long = "host", default_value = "0.0.0.0")]
    pub host: String,

    /// Allowed user credentials in `user:pass` format (repeatable).
    /// Leave password empty (`admin:`) to allow passwordless login on trusted LANs.
    #[arg(short = 'u', long = "user", value_name = "USER:PASS")]
    pub users: Vec<String>,

    /// Path to persistent OpenSSH Ed25519 host private key (created if missing).
    /// If omitted, an ephemeral Ed25519 key is generated at startup.
    #[arg(short = 'k', long = "host-key", value_name = "PATH")]
    pub host_key: Option<PathBuf>,

    /// Path to OpenSSH authorized_keys file for public-key authentication
    /// (in addition to ~/.ssh/authorized_keys which is checked automatically)
    #[arg(long = "authorized-keys", value_name = "PATH")]
    pub authorized_keys: Option<PathBuf>,

    /// Maximum password retry attempts per SSH connection
    #[arg(long = "max-auth-tries", default_value_t = 3)]
    pub max_auth_tries: usize,

    /// Override default shell executable
    #[arg(long = "shell", value_name = "PATH")]
    pub shell: Option<String>,

    /// Disable Wi-Fi QR code display on startup
    #[arg(long = "no-qr")]
    pub no_qr: bool,

    /// Disable automatic OS firewall rule setup (inbound/outbound) on startup
    #[arg(long = "no-firewall")]
    pub no_firewall: bool,

    /// Install and start rust-sshd as a persistent OS background service (survives reboot)
    #[arg(long = "install-service")]
    pub install_service: bool,

    /// Stop and remove the installed OS background service
    #[arg(long = "uninstall-service")]
    pub uninstall_service: bool,

    /// Show current status of the installed OS background service
    #[arg(long = "service-status")]
    pub service_status: bool,

    /// Check GitHub Releases for a newer version of rust-sshd
    #[arg(long = "check-update")]
    pub check_update: bool,

    /// Self-update rust-sshd binary directly from GitHub Releases
    #[arg(long = "update")]
    pub update: bool,

    /// Force re-download & replace binary even if already on the latest version
    #[arg(long = "force-update")]
    pub force_update: bool,

    /// GitHub repository (`owner/repo`) used by --update / --check-update
    #[arg(long = "update-repo", default_value = "examinis-heaven/rust-ssh")]
    pub update_repo: String,

    /// Internal flag used by Windows Service Control Manager (SCM)
    #[arg(long = "service-run", hide = true)]
    pub service_run: bool,

    /// Enable verbose debug logging
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,
}

impl Cli {
    /// Builds CLI arguments for running `rust-sshd` inside a background OS service.
    pub fn service_launch_args(&self, host_key_path: &Path, include_win_service_run: bool) -> Vec<String> {
        let mut args = Vec::new();
        if include_win_service_run {
            args.push("--service-run".to_string());
        }
        args.push("-H".to_string());
        args.push(self.host.clone());
        args.push("-p".to_string());
        args.push(self.port.to_string());
        if self.users.is_empty() {
            args.push("-u".to_string());
            args.push("admin:".to_string());
        } else {
            for u in &self.users {
                args.push("-u".to_string());
                args.push(u.clone());
            }
        }
        args.push("-k".to_string());
        args.push(host_key_path.to_string_lossy().into_owned());
        args.push("--max-auth-tries".to_string());
        args.push(self.max_auth_tries.to_string());
        if let Some(ref ak) = self.authorized_keys {
            args.push("--authorized-keys".to_string());
            args.push(ak.to_string_lossy().into_owned());
        }
        if let Some(ref sh) = self.shell {
            args.push("--shell".to_string());
            args.push(sh.clone());
        }
        args.push("--no-qr".to_string());
        if self.no_firewall {
            args.push("--no-firewall".to_string());
        }
        if self.verbose {
            args.push("-v".to_string());
        }
        args
    }
}

#[derive(Debug, Clone)]
pub struct UserCredential {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub users: Vec<UserCredential>,
    pub authorized_keys_path: Option<PathBuf>,
    pub max_auth_tries: usize,
    pub shell: Option<String>,
}

impl AppState {
    pub fn from_cli(cli: &Cli) -> Result<Self> {
        let raw_users = if cli.users.is_empty() {
            vec!["admin:".to_string()]
        } else {
            cli.users.clone()
        };

        let mut users = Vec::with_capacity(raw_users.len());
        for entry in raw_users {
            let (username, password) = match entry.split_once(':') {
                Some((u, p)) => (u.to_string(), p.to_string()),
                None => (entry, String::new()),
            };
            if !username.is_empty() {
                users.push(UserCredential { username, password });
            }
        }

        // Validate explicit --authorized-keys file upfront if provided
        if let Some(ref path) = cli.authorized_keys {
            let _ = load_authorized_keys(path)?;
        }

        Ok(Self {
            users,
            authorized_keys_path: cli.authorized_keys.clone(),
            max_auth_tries: cli.max_auth_tries.max(1),
            shell: cli.shell.clone(),
        })
    }

    pub fn any_passwordless_user(&self) -> bool {
        self.users.iter().any(|u| u.password.is_empty())
    }

    /// Authentication methods advertised by this server (never advertises unsupported
    /// methods like `hostbased` or `keyboard-interactive`).
    pub fn allowed_auth_methods(&self) -> MethodSet {
        let mut methods = MethodSet::empty();
        if self.any_passwordless_user() {
            methods.push(MethodKind::None);
        }
        methods.push(MethodKind::PublicKey);
        methods.push(MethodKind::Password);
        methods
    }

    pub fn allows_none_auth(&self, username: &str) -> bool {
        self.users
            .iter()
            .any(|u| u.username == username && u.password.is_empty())
    }

    pub fn verify_password(&self, username: &str, password: &str) -> bool {
        self.users.iter().any(|u| {
            u.username == username && bool::from(u.password.as_bytes().ct_eq(password.as_bytes()))
        })
    }

    /// Checks explicit `--authorized-keys` AND `~/.ssh/authorized_keys` dynamically
    /// so newly added keys work immediately without restarting the server.
    pub fn verify_public_key(&self, username: &str, key: &PublicKey) -> bool {
        let user_known = self.users.iter().any(|u| u.username == username);
        if !user_known {
            return false;
        }

        let mut candidate_paths = Vec::new();
        if let Some(ref p) = self.authorized_keys_path {
            candidate_paths.push(p.clone());
        }
        if let Some(home) = dirs::home_dir() {
            let default_ak = home.join(".ssh").join("authorized_keys");
            if !candidate_paths.contains(&default_ak) {
                candidate_paths.push(default_ak);
            }
        }

        for path in candidate_paths {
            if let Ok(keys) = load_authorized_keys(&path)
                && keys
                    .iter()
                    .any(|allowed| allowed.key_data() == key.key_data())
            {
                return true;
            }
        }
        false
    }
}

pub fn load_or_generate_host_key(path: Option<&Path>) -> Result<PrivateKey> {
    if let Some(p) = path {
        if p.exists() {
            let pem = fs::read_to_string(p)
                .with_context(|| format!("failed to read host key from {}", p.display()))?;
            let key = PrivateKey::from_openssh(pem)
                .with_context(|| format!("failed to parse OpenSSH host key {}", p.display()))?;
            return Ok(key);
        }

        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
            .context("failed to generate Ed25519 host key")?;
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let openssh_pem = key
            .to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .context("failed to encode Ed25519 host key")?;
        fs::write(p, openssh_pem.as_bytes())
            .with_context(|| format!("failed to write host key to {}", p.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o600));
        }
        return Ok(key);
    }

    PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
        .context("failed to generate ephemeral Ed25519 host key")
}

fn load_authorized_keys(path: &Path) -> Result<Vec<PublicKey>> {
    let content = fs::read_to_string(path)
        .with_context(|| format!("failed to read authorized_keys from {}", path.display()))?;
    let mut keys = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Ok(pk) = PublicKey::from_openssh(trimmed) {
            keys.push(pk);
        }
    }
    Ok(keys)
}
