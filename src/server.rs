use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;

use russh::server::{Auth, ChannelOpenHandle, Msg, Server, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, Pty};
use tokio::io::copy_bidirectional;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::config::AppState;
use crate::exec::{StdinMsg, bridge_child_to_channel, spawn_exec_command, spawn_shell_command};
use crate::sftp::LocalSftpHandler;

#[derive(Clone)]
pub struct RustSshServer {
    pub state: Arc<AppState>,
}

impl Server for RustSshServer {
    type Handler = SshClientHandler;

    fn new_client(&mut self, peer_addr: Option<SocketAddr>) -> Self::Handler {
        info!("New SSH connection from {:?}", peer_addr);
        SshClientHandler {
            peer_addr,
            state: Arc::clone(&self.state),
            channels: HashMap::new(),
            stdin_senders: HashMap::new(),
            pty_channels: HashMap::new(),
            sftp_channels: HashSet::new(),
            env_vars: HashMap::new(),
        }
    }
}

pub struct SshClientHandler {
    peer_addr: Option<SocketAddr>,
    state: Arc<AppState>,
    channels: HashMap<ChannelId, Channel<Msg>>,
    stdin_senders: HashMap<ChannelId, mpsc::Sender<StdinMsg>>,
    pty_channels: HashMap<ChannelId, bool>,
    sftp_channels: HashSet<ChannelId>,
    env_vars: HashMap<String, String>,
}

impl russh::server::Handler for SshClientHandler {
    type Error = anyhow::Error;

    async fn auth_none(&mut self, user: &str) -> Result<Auth, Self::Error> {
        if self.state.allows_none_auth(user) {
            info!("Auth (none) accepted for user '{user}' from {:?}", self.peer_addr);
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if self.state.verify_password(user, password) {
            info!("Auth (password) accepted for user '{user}' from {:?}", self.peer_addr);
            Ok(Auth::Accept)
        } else {
            warn!("Auth (password) rejected for user '{user}' from {:?}", self.peer_addr);
            Ok(Auth::reject())
        }
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if self.state.verify_public_key(user, key.public_key) {
            info!("Auth (publickey) accepted for user '{user}' from {:?}", self.peer_addr);
            Ok(Auth::Accept)
        } else {
            warn!("Auth (publickey) rejected for user '{user}' from {:?}", self.peer_addr);
            Ok(Auth::reject())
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

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        _col_width: u32,
        _row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        debug!("PTY request on channel {channel:?}: TERM={term}");
        self.env_vars.insert("TERM".to_string(), term.to_string());
        self.pty_channels.insert(channel, true);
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

        match spawn_exec_command(&command, &self.env_vars, self.state.shell.as_deref()) {
            Ok(child) => {
                session.channel_success(channel)?;
                let (tx, rx) = mpsc::channel(64);
                self.stdin_senders.insert(channel, tx);
                let pty_mode = self.pty_channels.get(&channel).copied().unwrap_or(false);
                let handle = session.handle();
                tokio::spawn(bridge_child_to_channel(child, channel, handle, rx, pty_mode));
            }
            Err(e) => {
                warn!("Exec failed: {e}");
                session.channel_failure(channel)?;
                let _ = session.close(channel);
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
        match spawn_shell_command(&self.env_vars, self.state.shell.as_deref()) {
            Ok(child) => {
                session.channel_success(channel)?;
                let (tx, rx) = mpsc::channel(64);
                self.stdin_senders.insert(channel, tx);
                let pty_mode = self.pty_channels.get(&channel).copied().unwrap_or(false);
                let handle = session.handle();
                tokio::spawn(bridge_child_to_channel(child, channel, handle, rx, pty_mode));
            }
            Err(e) => {
                warn!("Shell spawn failed: {e}");
                session.channel_failure(channel)?;
                let _ = session.close(channel);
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
        self.pty_channels.remove(&channel);
        self.sftp_channels.remove(&channel);
        Ok(())
    }
}
