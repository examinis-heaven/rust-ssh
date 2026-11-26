use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use russh::ChannelId;
use russh::server::Handle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tracing::{debug, warn};

#[derive(Debug, Clone)]
pub struct PtySpec {
    pub term: String,
    pub cols: u16,
    pub rows: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}

impl PtySpec {
    pub fn to_pty_size(&self) -> PtySize {
        PtySize {
            rows: self.rows.max(1),
            cols: self.cols.max(1),
            pixel_width: self.pixel_width,
            pixel_height: self.pixel_height,
        }
    }
}

pub struct PtySessionControl {
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    killer: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>>,
}

impl PtySessionControl {
    pub fn resize(&self, cols: u32, rows: u32, pixel_width: u32, pixel_height: u32) -> Result<()> {
        let size = PtySize {
            rows: (rows.clamp(1, u16::MAX as u32)) as u16,
            cols: (cols.clamp(1, u16::MAX as u32)) as u16,
            pixel_width: pixel_width.min(u16::MAX as u32) as u16,
            pixel_height: pixel_height.min(u16::MAX as u32) as u16,
        };
        if let Ok(guard) = self.master.lock()
            && let Some(ref master) = *guard
        {
            master.resize(size)?;
        }
        Ok(())
    }

    pub fn kill(&self) {
        if let Ok(mut killer) = self.killer.lock() {
            let _ = killer.kill();
        }
        if let Ok(mut guard) = self.master.lock() {
            let _ = guard.take();
        }
    }
}

impl Drop for PtySessionControl {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(not(windows))]
fn detect_unix_shell(interactive: bool) -> String {
    if interactive
        && let Ok(sh) = std::env::var("SHELL")
        && !sh.is_empty()
        && Path::new(&sh).exists()
    {
        return sh;
    }

    let mut candidates: Vec<String> = Vec::new();
    if let Ok(prefix) = std::env::var("PREFIX") {
        // Termux on Android
        candidates.push(format!("{prefix}/bin/sh"));
    }
    candidates.extend([
        "/bin/sh".to_string(),
        "/system/bin/sh".to_string(), // Android / Android TV / Fire TV / STB
        "/bin/ash".to_string(),       // BusyBox / OpenWrt / Alpine
        "/usr/bin/sh".to_string(),
    ]);

    for c in candidates {
        if Path::new(&c).exists() {
            return c;
        }
    }
    "/bin/sh".to_string()
}

pub fn default_working_dir() -> PathBuf {
    if let Some(home) = dirs::home_dir()
        && home.exists()
        && home != Path::new("/")
    {
        return home;
    }
    #[cfg(not(windows))]
    {
        for fallback in ["/sdcard", "/storage/emulated/0", "/data/local/tmp"] {
            let p = Path::new(fallback);
            if p.exists() {
                return p.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Spawns a real OS PTY (Windows ConPTY via CreatePseudoConsole, Unix via openpty).
/// Supports native Ctrl+C (0x03), arrow keys, Tab completion, VT100/ANSI, and ResizePseudoConsole.
pub fn spawn_pty_session(
    command: Option<&str>,
    pty_spec: &PtySpec,
    env_vars: &HashMap<String, String>,
    shell_override: Option<&str>,
    channel_id: ChannelId,
    handle: Handle,
    stdin_rx: mpsc::Receiver<StdinMsg>,
) -> Result<PtySessionControl> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(pty_spec.to_pty_size())
        .context("failed to allocate OS PTY (ConPTY/openpty)")?;

    let mut cmd = build_pty_command(command, pty_spec, env_vars, shell_override);
    cmd.cwd(default_working_dir());

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .context("failed to spawn process inside PTY")?;

    // Drop slave handle immediately so EOF propagates cleanly when child exits.
    drop(pair.slave);

    let killer: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>> =
        Arc::new(Mutex::new(child.clone_killer()));
    let mut reader = pair
        .master
        .try_clone_reader()
        .context("failed to clone PTY master reader")?;
    let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(
        pair.master
            .take_writer()
            .context("failed to take PTY master writer")?,
    ));
    let master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>> =
        Arc::new(Mutex::new(Some(pair.master)));

    // Pump PTY output -> SSH channel using a blocking thread so Tokio workers never block.
    let (out_tx, mut out_rx) = mpsc::channel::<Vec<u8>>(64);
    let writer_for_dsr = Arc::clone(&writer);
    let read_blocking = tokio::task::spawn_blocking(move || {
        let mut buf = [0u8; 8192];
        #[cfg(windows)]
        let mut handled_initial_dsr = false;
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    #[cfg(windows)]
                    let chunk = if !handled_initial_dsr && buf[..n].starts_with(b"\x1b[6n") {
                        // Reply to ConPTY's initial cursor-position query (DSR) automatically
                        // so non-VT clients / piped ssh -tt sessions never deadlock.
                        handled_initial_dsr = true;
                        if let Ok(mut w) = writer_for_dsr.lock() {
                            let _ = w.write_all(b"\x1b[1;1R");
                            let _ = w.flush();
                        }
                        let rest = &buf[4..n];
                        if rest.is_empty() {
                            continue;
                        }
                        rest.to_vec()
                    } else {
                        handled_initial_dsr = true;
                        buf[..n].to_vec()
                    };
                    #[cfg(not(windows))]
                    let chunk = {
                        let _ = &writer_for_dsr;
                        buf[..n].to_vec()
                    };

                    if out_tx.blocking_send(chunk).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    debug!("PTY read ended: {e}");
                    break;
                }
            }
        }
    });

    let handle_out = handle.clone();
    let out_forward = tokio::spawn(async move {
        while let Some(chunk) = out_rx.recv().await {
            if handle_out.data(channel_id, chunk).await.is_err() {
                break;
            }
        }
    });

    // Pump SSH stdin -> PTY master writer using a blocking thread (raw bytes, including 0x03 Ctrl+C).
    let mut stdin_rx_blocking = stdin_rx;
    let write_blocking = tokio::task::spawn_blocking(move || {
        while let Some(msg) = stdin_rx_blocking.blocking_recv() {
            match msg {
                StdinMsg::Data(bytes) => {
                    if let Ok(mut w) = writer.lock() {
                        if w.write_all(&bytes).is_err() {
                            break;
                        }
                        let _ = w.flush();
                    } else {
                        break;
                    }
                }
                StdinMsg::Eof => {
                    break;
                }
            }
        }
    });

    // Wait for child exit, drain output, then send exit-status + EOF + close.
    let master_keepalive = Arc::clone(&master);
    tokio::spawn(async move {
        let exit_code: u32 = tokio::task::spawn_blocking(move || match child.wait() {
            Ok(status) => status.exit_code(),
            Err(e) => {
                warn!("failed waiting on PTY child: {e}");
                1
            }
        })
        .await
        .unwrap_or(1);

        // Give output reader a brief window to flush trailing bytes, then close master PTY.
        let _ = tokio::time::timeout(std::time::Duration::from_millis(300), out_forward).await;
        if let Ok(mut guard) = master_keepalive.lock() {
            let _ = guard.take();
        }
        read_blocking.abort();
        write_blocking.abort();

        let _ = handle.exit_status_request(channel_id, exit_code).await;
        let _ = handle.eof(channel_id).await;
        let _ = handle.close(channel_id).await;
    });

    Ok(PtySessionControl { master, killer })
}

fn build_pty_command(
    command: Option<&str>,
    pty_spec: &PtySpec,
    env_vars: &HashMap<String, String>,
    shell_override: Option<&str>,
) -> CommandBuilder {
    let mut cmd = if let Some(raw_cmd) = command {
        if let Some(shell) = shell_override {
            let mut c = CommandBuilder::new(shell);
            #[cfg(windows)]
            {
                if shell.to_ascii_lowercase().contains("cmd") {
                    c.arg("/C");
                    c.arg(raw_cmd);
                } else {
                    c.arg("-Command");
                    c.arg(raw_cmd);
                }
            }
            #[cfg(not(windows))]
            {
                c.arg("-c");
                c.arg(raw_cmd);
            }
            c
        } else {
            #[cfg(windows)]
            {
                let mut c = CommandBuilder::new("cmd.exe");
                c.arg("/C");
                c.arg(raw_cmd);
                c
            }
            #[cfg(not(windows))]
            {
                let mut c = CommandBuilder::new(detect_unix_shell(false));
                c.arg("-c");
                c.arg(raw_cmd);
                c
            }
        }
    } else if let Some(shell) = shell_override {
        CommandBuilder::new(shell)
    } else {
        #[cfg(windows)]
        {
            CommandBuilder::new("cmd.exe")
        }
        #[cfg(not(windows))]
        {
            let mut c = CommandBuilder::new(detect_unix_shell(true));
            c.arg("-i");
            c
        }
    };

    if !pty_spec.term.is_empty() {
        cmd.env("TERM", &pty_spec.term);
    }
    for (k, v) in env_vars {
        cmd.env(k, v);
    }
    cmd
}

/// Spawns a non-PTY `exec` command with exact raw quoting on Windows (`CommandExt::raw_arg`).
pub fn spawn_exec_command(
    command: &str,
    env_vars: &HashMap<String, String>,
    shell_override: Option<&str>,
) -> Result<Child> {
    let mut cmd = if let Some(shell) = shell_override {
        let mut c = Command::new(shell);
        #[cfg(windows)]
        {
            if shell.to_ascii_lowercase().contains("cmd") {
                c.arg("/C").raw_arg(command);
            } else {
                c.arg("-Command").arg(command);
            }
        }
        #[cfg(not(windows))]
        {
            c.arg("-c").arg(command);
        }
        c
    } else {
        #[cfg(windows)]
        {
            // Use `raw_arg` so MSVC CRT quoting does NOT corrupt `"` into `\"` for `cmd.exe /C`!
            let mut c = Command::new("cmd.exe");
            c.arg("/C").raw_arg(command);
            c
        }
        #[cfg(not(windows))]
        {
            let mut c = Command::new(detect_unix_shell(false));
            c.arg("-c").arg(command);
            c
        }
    };

    cmd.current_dir(default_working_dir());

    for (k, v) in env_vars {
        cmd.env(k, v);
    }

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    cmd.spawn()
        .with_context(|| format!("failed to spawn exec command: {command}"))
}

pub fn spawn_shell_command(
    env_vars: &HashMap<String, String>,
    shell_override: Option<&str>,
) -> Result<Child> {
    let mut cmd = if let Some(shell) = shell_override {
        Command::new(shell)
    } else {
        #[cfg(windows)]
        {
            let mut c = Command::new("cmd.exe");
            c.arg("/Q");
            c
        }
        #[cfg(not(windows))]
        {
            let mut c = Command::new(detect_unix_shell(true));
            c.arg("-i");
            c
        }
    };

    cmd.current_dir(default_working_dir());

    for (k, v) in env_vars {
        cmd.env(k, v);
    }

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    cmd.spawn().context("failed to spawn interactive shell")
}

pub enum StdinMsg {
    Data(Vec<u8>),
    Eof,
}

/// Bridges a non-PTY child process's stdio with an SSH channel handle.
pub async fn bridge_child_to_channel(
    mut child: Child,
    channel_id: ChannelId,
    handle: Handle,
    mut stdin_rx: mpsc::Receiver<StdinMsg>,
) {
    let mut child_stdin = child.stdin.take();
    let mut child_stdout = child.stdout.take();
    let mut child_stderr = child.stderr.take();

    let handle_out = handle.clone();
    let stdout_task = tokio::spawn(async move {
        if let Some(ref mut out) = child_stdout {
            let mut buf = [0u8; 8192];
            loop {
                match out.read(&mut buf).await {
                    Ok(0) => break,
                    Ok(n) => {
                        if handle_out.data(channel_id, buf[..n].to_vec()).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        debug!("stdout read error: {e}");
                        break;
                    }
                }
            }
        }
    });

    let handle_err = handle.clone();
    let stderr_task = tokio::spawn(async move {
        if let Some(ref mut err) = child_stderr {
            let mut buf = [0u8; 8192];
            loop {
                match err.read(&mut buf).await {
                    Ok(0) => break,
                    Ok(n) => {
                        if handle_err
                            .extended_data(channel_id, 1, buf[..n].to_vec())
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(e) => {
                        debug!("stderr read error: {e}");
                        break;
                    }
                }
            }
        }
    });

    let stdin_task = tokio::spawn(async move {
        if let Some(mut stdin) = child_stdin.take() {
            while let Some(msg) = stdin_rx.recv().await {
                match msg {
                    StdinMsg::Data(bytes) => {
                        if stdin.write_all(&bytes).await.is_err() {
                            break;
                        }
                        let _ = stdin.flush().await;
                    }
                    StdinMsg::Eof => {
                        drop(stdin);
                        break;
                    }
                }
            }
        }
    });

    let exit_code: u32 = match child.wait().await {
        Ok(status) => status.code().unwrap_or(1) as u32,
        Err(e) => {
            warn!("failed waiting on child process: {e}");
            1
        }
    };

    let _ = stdout_task.await;
    let _ = stderr_task.await;
    stdin_task.abort();

    let _ = handle.exit_status_request(channel_id, exit_code).await;
    let _ = handle.eof(channel_id).await;
    let _ = handle.close(channel_id).await;
}
