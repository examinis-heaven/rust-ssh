use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result};
use russh::server::Handle;
use russh::ChannelId;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tracing::{debug, warn};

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
                c.arg("/C").arg(command);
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
            let mut c = Command::new("cmd.exe");
            c.arg("/C").arg(command);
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

/// Bridges a spawned child process's stdio with an SSH channel handle.
pub async fn bridge_child_to_channel(
    mut child: Child,
    channel_id: ChannelId,
    handle: Handle,
    mut stdin_rx: mpsc::Receiver<StdinMsg>,
    pty_mode: bool,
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
                        let data = if pty_mode {
                            normalize_pty_output(&buf[..n])
                        } else {
                            buf[..n].to_vec()
                        };
                        if handle_out.data(channel_id, data).await.is_err() {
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
                        let data = if pty_mode {
                            normalize_pty_output(&buf[..n])
                        } else {
                            buf[..n].to_vec()
                        };
                        if handle_err
                            .extended_data(channel_id, 1, data)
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

    let handle_echo = handle.clone();
    let stdin_task = tokio::spawn(async move {
        if let Some(mut stdin) = child_stdin.take() {
            while let Some(msg) = stdin_rx.recv().await {
                match msg {
                    StdinMsg::Data(bytes) => {
                        if pty_mode {
                            // Handle Ctrl+C (0x03) / Ctrl+D (0x04) in pipe-backed PTY mode
                            if bytes.contains(&0x03) || bytes.contains(&0x04) {
                                let _ = handle_echo
                                    .data(channel_id, b"\r\n".as_slice())
                                    .await;
                                break;
                            }
                            let mut to_write = Vec::with_capacity(bytes.len());
                            for &b in &bytes {
                                if b == b'\r' {
                                    #[cfg(windows)]
                                    {
                                        to_write.extend_from_slice(b"\r\n");
                                    }
                                    #[cfg(not(windows))]
                                    {
                                        to_write.push(b'\n');
                                    }
                                    let _ = handle_echo
                                        .data(channel_id, b"\r\n".as_slice())
                                        .await;
                                } else {
                                    to_write.push(b);
                                    let _ = handle_echo.data(channel_id, vec![b]).await;
                                }
                            }
                            if stdin.write_all(&to_write).await.is_err() {
                                break;
                            }
                            let _ = stdin.flush().await;
                        } else {
                            if stdin.write_all(&bytes).await.is_err() {
                                break;
                            }
                            let _ = stdin.flush().await;
                        }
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

/// Convert bare `\n` to `\r\n` when running in PTY mode so terminals render cleanly.
fn normalize_pty_output(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() + 16);
    let mut prev = 0u8;
    for &b in input {
        if b == b'\n' && prev != b'\r' {
            out.push(b'\r');
        }
        out.push(b);
        prev = b;
    }
    out
}
