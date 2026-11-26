mod config;
mod exec;
mod server;
mod sftp;

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use russh::server::Server as _;
use russh::SshId;
use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::config::{AppState, Cli, load_or_generate_host_key};
use crate::server::RustSshServer;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    let default_level = if cli.verbose { "debug" } else { "info" };
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level)),
        )
        .with_target(false)
        .init();

    let state = Arc::new(AppState::from_cli(&cli)?);
    let host_key = load_or_generate_host_key(cli.host_key.as_deref())?;

    let ssh_config = Arc::new(russh::server::Config {
        server_id: SshId::Standard(Cow::Borrowed(concat!(
            "SSH-2.0-rust-sshd_",
            env!("CARGO_PKG_VERSION")
        ))),
        auth_rejection_time: Duration::from_millis(500),
        auth_rejection_time_initial: Some(Duration::ZERO),
        inactivity_timeout: Some(Duration::from_secs(3600)),
        keepalive_interval: Some(Duration::from_secs(30)),
        keys: vec![host_key],
        ..Default::default()
    });

    let addr = format!("{}:{}", cli.host, cli.port);
    let listener = TcpListener::bind(&addr).await?;
    info!(
        "rust-sshd v{} listening on {} (users: {}, SFTP/SCP & TCP forwarding enabled)",
        env!("CARGO_PKG_VERSION"),
        addr,
        state
            .users
            .iter()
            .map(|u| u.username.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut srv = RustSshServer { state };

    tokio::select! {
        res = srv.run_on_socket(ssh_config, &listener) => {
            res?;
        }
        _ = tokio::signal::ctrl_c() => {
            info!("Shutting down rust-sshd...");
        }
    }

    Ok(())
}
