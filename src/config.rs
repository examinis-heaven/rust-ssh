use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Parser;
use russh::keys::{Algorithm, PrivateKey, PublicKey};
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
    #[arg(long = "authorized-keys", value_name = "PATH")]
    pub authorized_keys: Option<PathBuf>,

    /// Override default shell executable
    #[arg(long = "shell", value_name = "PATH")]
    pub shell: Option<String>,

    /// Enable verbose debug logging
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,
}

#[derive(Debug, Clone)]
pub struct UserCredential {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub users: Vec<UserCredential>,
    pub authorized_keys: Vec<PublicKey>,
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

        let authorized_keys = match &cli.authorized_keys {
            Some(path) => load_authorized_keys(path)?,
            None => Vec::new(),
        };

        Ok(Self {
            users,
            authorized_keys,
            shell: cli.shell.clone(),
        })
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

    pub fn verify_public_key(&self, username: &str, key: &PublicKey) -> bool {
        if self.authorized_keys.is_empty() {
            return false;
        }
        let user_known = self.users.iter().any(|u| u.username == username);
        if !user_known {
            return false;
        }
        self.authorized_keys
            .iter()
            .any(|allowed| allowed.key_data() == key.key_data())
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
