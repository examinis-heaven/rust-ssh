mod config;
mod exec;
mod firewall;
mod server;
mod service;
mod sftp;
mod updater;
mod wifi;

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use russh::SshId;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing::{debug, info, warn};
use tracing_subscriber::EnvFilter;

use crate::config::{AppState, Cli, load_or_generate_host_key};
use crate::server::SshClientHandler;

struct ActiveConnGuard(Arc<AtomicUsize>);

impl ActiveConnGuard {
    fn new(counter: Arc<AtomicUsize>) -> (Self, usize) {
        let count = counter.fetch_add(1, Ordering::Relaxed) + 1;
        (Self(counter), count)
    }
}

impl Drop for ActiveConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn main() -> Result<()> {
    updater::cleanup_old_binary();
    let cli = Cli::parse();

    // Self-updater commands (GitHub Releases)
    if cli.check_update {
        return updater::check_update(&cli.update_repo);
    }
    if cli.update || cli.force_update {
        return updater::self_update(&cli.update_repo, cli.force_update);
    }

    // Service management subcommands (install / uninstall / status)
    if cli.install_service {
        return service::install_service(&cli);
    }
    if cli.uninstall_service {
        return service::uninstall_service();
    }
    if cli.service_status {
        return service::service_status();
    }

    // Windows Service Control Manager (SCM) entrypoint
    #[cfg(windows)]
    if cli.service_run {
        return service::run_windows_service(cli);
    }

    // Default: Portable foreground mode (100% preserved!)
    let default_level = if cli.verbose { "debug" } else { "info" };
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level)),
        )
        .with_target(false)
        .init();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    rt.block_on(async move {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                let _ = shutdown_tx.send(true);
            }
        });
        run_ssh_server(cli, shutdown_rx, false).await
    })
}

pub async fn run_ssh_server(
    cli: Cli,
    mut shutdown_rx: watch::Receiver<bool>,
    is_service_mode: bool,
) -> Result<()> {
    let state = Arc::new(AppState::from_cli(&cli)?);
    let host_key = load_or_generate_host_key(cli.host_key.as_deref())?;

    let ssh_config = Arc::new(russh::server::Config {
        server_id: SshId::Standard(Cow::Borrowed(concat!(
            "SSH-2.0-rust-sshd_",
            env!("CARGO_PKG_VERSION")
        ))),
        methods: state.allowed_auth_methods(),
        auth_rejection_time: Duration::from_millis(300),
        auth_rejection_time_initial: Some(Duration::ZERO),
        max_auth_attempts: (state.max_auth_tries + 6).max(10),
        inactivity_timeout: Some(Duration::from_secs(300)),
        keepalive_interval: Some(Duration::from_secs(30)),
        keepalive_max: 3,
        nodelay: true,
        keys: vec![host_key],
        ..Default::default()
    });

    let addr = format!("{}:{}", cli.host, cli.port);
    if !cli.no_firewall {
        firewall::ensure_firewall_rules(cli.port);
    }
    let listener = TcpListener::bind(&addr).await?;
    if !is_service_mode {
        wifi::print_wifi_banner(!cli.no_qr);
    }

    info!(
        "rust-sshd v{} listening on {} [mode={}] (users: {}, PTY/ConPTY, SFTP/SCP, -L/-R forwarding enabled)",
        env!("CARGO_PKG_VERSION"),
        addr,
        if is_service_mode { "service" } else { "portable" },
        state
            .users
            .iter()
            .map(|u| u.username.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );

    let active_conns = Arc::new(AtomicUsize::new(0));

    loop {
        tokio::select! {
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((socket, peer_addr)) => {
                        let _ = socket.set_nodelay(true);
                        let cfg = Arc::clone(&ssh_config);
                        let st = Arc::clone(&state);
                        let conns = Arc::clone(&active_conns);

                        tokio::spawn(async move {
                            let (_guard, active) = ActiveConnGuard::new(conns);
                            info!("New SSH connection from {peer_addr} (active={active})");

                            let handler = SshClientHandler::new(Some(peer_addr), st);
                            // Enforce strict 15s banner/handshake timeout so stalled TCP
                            // connections never block or linger for minutes.
                            let session = match tokio::time::timeout(
                                Duration::from_secs(15),
                                russh::server::run_stream(cfg, socket, handler),
                            )
                            .await
                            {
                                Ok(Ok(session)) => session,
                                Ok(Err(e)) => {
                                    debug!("Handshake failed for {peer_addr}: {e}");
                                    return;
                                }
                                Err(_) => {
                                    warn!("Banner/handshake timed out for {peer_addr}");
                                    return;
                                }
                            };

                            if let Err(e) = session.await {
                                debug!("Session ended for {peer_addr}: {e}");
                            } else {
                                debug!("Session closed cleanly for {peer_addr}");
                            }
                        });
                    }
                    Err(e) => {
                        // Never exit the server on transient accept errors (e.g. EMFILE / WSAECONNRESET)
                        warn!("TCP accept error (continuing): {e}");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    info!("Shutting down rust-sshd...");
                    break;
                }
            }
        }
    }

    Ok(())
}
