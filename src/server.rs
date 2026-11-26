use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;

use russh::server::{
    Auth, ChannelOpenHandle, Msg, PublicKeyOffer, Session, VerifiedPublicKey,
};
use russh::{Channel, ChannelId, MethodKind, Pty};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::config::AppState;
use crate::exec::{
    PtySessionControl, PtySpec, StdinMsg, bridge_child_to_channel, spawn_exec_command,
    spawn_pty_session, spawn_shell_command,
};
use crate::sftp::LocalSftpHandler;

pub struct SshClientHandler {
    peer_addr: Option<SocketAddr>,
    state: Arc<AppState>,
    channels: HashMap<ChannelId, Channel<Msg>>,
    stdin_senders: HashMap<ChannelId, mpsc::Sender<StdinMsg>>,
    pty_specs: HashMap<ChannelId, PtySpec>,
    pty_controls: HashMap<ChannelId, PtySessionControl>,
    sftp_channels: HashSet<ChannelId>,
    env_vars: HashMap<String, String>,
    forward_tasks: HashMap<(String, u32), JoinHandle<()>>,
    password_failures: usize,
}

impl SshClientHandler {
    pub fn new(peer_addr: Option<SocketAddr>, state: Arc<AppState>) -> Self {
        Self {
            peer_addr,
            state,
            channels: HashMap::new(),
            stdin_senders: HashMap::new(),
            pty_specs: HashMap::new(),
            pty_controls: HashMap::new(),
            sftp_channels: HashSet::new(),
            env_vars: HashMap::new(),
            forward_tasks: HashMap::new(),
            password_failures: 0,
        }
    }

    fn reject_keeping_supported_methods(&self, allow_password: bool) -> Auth {
        let mut methods = self.state.allowed_auth_methods();
        if !allow_password {
            methods.remove(MethodKind::Password);
        }
        Auth::Reject {
            proceed_with_methods: Some(methods),
            partial_success: false,
        }
    }
}

impl Drop for SshClientHandler {
    fn drop(&mut self) {
        // Cancel any active reverse port forwards (-R) when the SSH session disconnects.
        for (_, task) in self.forward_tasks.drain() {
            task.abort();
        }
        // Dropping pty_controls kills any remaining PTY child processes cleanly.
        self.pty_controls.clear();
        self.stdin_senders.clear();
    }
}

impl russh::server::Handler for SshClientHandler {
    type Error = anyhow::Error;

    async fn auth_none(&mut self, user: &str) -> Result<Auth, Self::Error> {
        if self.state.allows_none_auth(user) {
            info!(
                "Auth (none) accepted for user '{user}' from {:?}",
                self.peer_addr
            );
            Ok(Auth::Accept)
        } else {
            Ok(self.reject_keeping_supported_methods(true))
        }
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if self.state.verify_password(user, password) {
            info!(
                "Auth (password) accepted for user '{user}' from {:?}",
                self.peer_addr
            );
            Ok(Auth::Accept)
        } else {
            self.password_failures += 1;
            let allow_retry = self.password_failures < self.state.max_auth_tries;
            warn!(
                "Auth (password) rejected for user '{user}' from {:?} (attempt {}/{})",
                self.peer_addr, self.password_failures, self.state.max_auth_tries
            );
            Ok(self.reject_keeping_supported_methods(allow_retry))
        }
    }

    async fn auth_publickey_offered(
        &mut self,
        user: &str,
        offer: PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        // Only send PK_OK if the offered public key is actually in authorized_keys!
        if self.state.verify_public_key(user, offer.public_key) {
            debug!(
                "Auth (publickey offer) matched authorized_keys for '{user}' from {:?}",
                self.peer_addr
            );
            Ok(Auth::Accept)
        } else {
            debug!(
                "Auth (publickey offer) rejected unknown key for '{user}' from {:?}",
                self.peer_addr
            );
            let allow_password = self.password_failures < self.state.max_auth_tries;
            Ok(self.reject_keeping_supported_methods(allow_password))
        }
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if self.state.verify_public_key(user, key.public_key) {
            info!(
                "Auth (publickey) accepted for user '{user}' from {:?}",
                self.peer_addr
            );
            Ok(Auth::Accept)
        } else {
            warn!(
                "Auth (publickey) rejected for user '{user}' from {:?}",
                self.peer_addr
            );
            let allow_password = self.password_failures < self.state.max_auth_tries;
            Ok(self.reject_keeping_supported_methods(allow_password))
        }
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host_to_connect: &str,
        port_to_connect: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let target = format!("{host_to_connect}:{port_to_connect}");
        info!("Direct TCP/IP forwarding request to {target}");
        match TcpStream::connect(&target).await {
            Ok(mut tcp) => {
                let _ = tcp.set_nodelay(true);
                reply.accept().await;
                let mut stream = channel.into_stream();
                tokio::spawn(async move {
                    if let Err(e) = copy_bidirectional(&mut stream, &mut tcp).await {
                        debug!("TCP forwarding {target} closed: {e}");
                    }
                });
            }
            Err(e) => {
                warn!("Direct TCP/IP connect to {target} failed: {e}");
                // Dropping `reply` rejects the channel open
            }
        }
        Ok(())
    }

    async fn tcpip_forward(
        &mut self,
        address: &str,
        port: &mut u32,
        session: &mut Session,
    ) -> Result<bool, Self::Error> {
        let bind_host = match address {
            "" | "localhost" => "127.0.0.1",
            "*" => "0.0.0.0",
            other => other,
        };
        let requested_port = (*port).min(u16::MAX as u32) as u16;
        let bind_addr = format!("{bind_host}:{requested_port}");

        match TcpListener::bind(&bind_addr).await {
            Ok(listener) => {
                let actual_port = listener.local_addr()?.port() as u32;
                if *port == 0 {
                    *port = actual_port;
                }
                let advertised_addr = address.to_string();
                let key = (advertised_addr.clone(), actual_port);
                if let Some(old) = self.forward_tasks.remove(&key) {
                    old.abort();
                }

                info!(
                    "Remote port forwarding (-R) listening on {}:{} for {:?}",
                    bind_host, actual_port, self.peer_addr
                );

                let handle = session.handle();
                let task = tokio::spawn(async move {
                    loop {
                        match listener.accept().await {
                            Ok((mut tcp, peer)) => {
                                let _ = tcp.set_nodelay(true);
                                let h = handle.clone();
                                let addr_clone = advertised_addr.clone();
                                tokio::spawn(async move {
                                    match h
                                        .channel_open_forwarded_tcpip(
                                            addr_clone,
                                            actual_port,
                                            peer.ip().to_string(),
                                            peer.port() as u32,
                                        )
                                        .await
                                    {
                                        Ok(channel) => {
                                            let mut ssh_stream = channel.into_stream();
                                            let _ =
                                                copy_bidirectional(&mut ssh_stream, &mut tcp).await;
                                        }
                                        Err(e) => {
                                            debug!(
                                                "Failed opening forwarded-tcpip channel: {e:?}"
                                            );
                                        }
                                    }
                                });
                            }
                            Err(e) => {
                                debug!("tcpip_forward accept loop ended: {e}");
                                break;
                            }
                        }
                    }
                });

                self.forward_tasks.insert(key, task);
                Ok(true)
            }
            Err(e) => {
                warn!("Remote port forwarding bind on {bind_addr} failed: {e}");
                Ok(false)
            }
        }
    }

    async fn cancel_tcpip_forward(
        &mut self,
        address: &str,
        port: u32,
        _session: &mut Session,
    ) -> Result<bool, Self::Error> {
        let key = (address.to_string(), port);
        if let Some(task) = self.forward_tasks.remove(&key) {
            task.abort();
            info!("Cancelled remote port forwarding on {address}:{port}");
            Ok(true)
        } else {
            Ok(false)
        }
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        col_width: u32,
        row_height: u32,
        pix_width: u32,
        pix_height: u32,
        _modes: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        debug!("PTY request on channel {channel:?}: TERM={term} {col_width}x{row_height}");
        self.env_vars.insert("TERM".to_string(), term.to_string());
        self.pty_specs.insert(
            channel,
            PtySpec {
                term: term.to_string(),
                cols: if col_width == 0 {
                    80
                } else {
                    col_width.min(u16::MAX as u32) as u16
                },
                rows: if row_height == 0 {
                    24
                } else {
                    row_height.min(u16::MAX as u32) as u16
                },
                pixel_width: pix_width.min(u16::MAX as u32) as u16,
                pixel_height: pix_height.min(u16::MAX as u32) as u16,
            },
        );
        session.channel_success(channel)?;
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        col_width: u32,
        row_height: u32,
        pix_width: u32,
        pix_height: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        debug!("Window resize on channel {channel:?}: {col_width}x{row_height}");
        if col_width > 0 && row_height > 0 {
            if let Some(spec) = self.pty_specs.get_mut(&channel) {
                spec.cols = col_width.min(u16::MAX as u32) as u16;
                spec.rows = row_height.min(u16::MAX as u32) as u16;
                spec.pixel_width = pix_width.min(u16::MAX as u32) as u16;
                spec.pixel_height = pix_height.min(u16::MAX as u32) as u16;
            }
            if let Some(ctrl) = self.pty_controls.get(&channel) {
                if let Err(e) = ctrl.resize(col_width, row_height, pix_width, pix_height) {
                    warn!("PTY resize failed on channel {channel:?}: {e}");
                }
            }
        }
        session.channel_success(channel)?;
        Ok(())
    }

    async fn env_request(
        &mut self,
        channel: ChannelId,
        variable_name: &str,
        variable_value: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.env_vars
            .insert(variable_name.to_string(), variable_value.to_string());
        session.channel_success(channel)?;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(data).to_string();
        info!("Exec on {:?}: {}", self.peer_addr, command);

        if let Some(pty_spec) = self.pty_specs.get(&channel).cloned() {
            let (tx, rx) = mpsc::channel(64);
            let handle = session.handle();
            match spawn_pty_session(
                Some(&command),
                &pty_spec,
                &self.env_vars,
                self.state.shell.as_deref(),
                channel,
                handle,
                rx,
            ) {
                Ok(ctrl) => {
                    session.channel_success(channel)?;
                    self.stdin_senders.insert(channel, tx);
                    self.pty_controls.insert(channel, ctrl);
                }
                Err(e) => {
                    warn!("PTY exec failed: {e}");
                    session.channel_failure(channel)?;
                    let _ = session.close(channel);
                }
            }
        } else {
            match spawn_exec_command(&command, &self.env_vars, self.state.shell.as_deref()) {
                Ok(child) => {
                    session.channel_success(channel)?;
                    let (tx, rx) = mpsc::channel(64);
                    self.stdin_senders.insert(channel, tx);
                    let handle = session.handle();
                    tokio::spawn(bridge_child_to_channel(child, channel, handle, rx));
                }
                Err(e) => {
                    warn!("Exec failed: {e}");
                    session.channel_failure(channel)?;
                    let _ = session.close(channel);
                }
            }
        }
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        info!("Shell requested from {:?}", self.peer_addr);
        if let Some(pty_spec) = self.pty_specs.get(&channel).cloned() {
            let (tx, rx) = mpsc::channel(64);
            let handle = session.handle();
            match spawn_pty_session(
                None,
                &pty_spec,
                &self.env_vars,
                self.state.shell.as_deref(),
                channel,
                handle,
                rx,
            ) {
                Ok(ctrl) => {
                    session.channel_success(channel)?;
                    self.stdin_senders.insert(channel, tx);
                    self.pty_controls.insert(channel, ctrl);
                }
                Err(e) => {
                    warn!("PTY shell spawn failed: {e}");
                    session.channel_failure(channel)?;
                    let _ = session.close(channel);
                }
            }
        } else {
            match spawn_shell_command(&self.env_vars, self.state.shell.as_deref()) {
                Ok(child) => {
                    session.channel_success(channel)?;
                    let (tx, rx) = mpsc::channel(64);
                    self.stdin_senders.insert(channel, tx);
                    let handle = session.handle();
                    tokio::spawn(bridge_child_to_channel(child, channel, handle, rx));
                }
                Err(e) => {
                    warn!("Shell spawn failed: {e}");
                    session.channel_failure(channel)?;
                    let _ = session.close(channel);
                }
            }
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel_id: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        info!("Subsystem request '{name}' from {:?}", self.peer_addr);
        if name == "sftp" {
            if let Some(channel) = self.channels.remove(&channel_id) {
                self.sftp_channels.insert(channel_id);
                session.channel_success(channel_id)?;
                let sftp = LocalSftpHandler::new();
                russh_sftp::server::run(channel.into_stream(), sftp).await;
            } else {
                session.channel_failure(channel_id)?;
            }
        } else {
            session.channel_failure(channel_id)?;
        }
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(tx) = self.stdin_senders.get(&channel) {
            let _ = tx.send(StdinMsg::Data(data.to_vec())).await;
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(tx) = self.stdin_senders.remove(&channel) {
            let _ = tx.send(StdinMsg::Eof).await;
        }
        if self.sftp_channels.remove(&channel) {
            let _ = session.exit_status_request(channel, 0);
        }
        Ok(())
    }

    async fn channel_close(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.remove(&channel);
        self.stdin_senders.remove(&channel);
        self.pty_specs.remove(&channel);
        self.pty_controls.remove(&channel);
        self.sftp_channels.remove(&channel);
        Ok(())
    }
}
