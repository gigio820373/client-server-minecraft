//! One shim per running instance. It owns the server process and its stdio, so
//! the daemon can crash, restart or be upgraded without touching the game.

use anyhow::{Context, Result};
use cairn_platform::{PlatformAdapter, ProcessSpec};
use cairn_protocol::shim::*;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader},
    sync::mpsc,
    time::{timeout, Instant},
};

/// Variables that would silently change the behaviour of a JVM.
const JVM_ENV: &[&str] = &["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS", "CLASSPATH"];
const MAX_REQUEST: u64 = 64 * 1024;
const TERMINATE_GRACE: Duration = Duration::from_secs(10);

#[tokio::main]
async fn main() -> Result<()> {
    let path = std::env::args_os().nth(1).context("usage: cairn-shim <launch.json>")?;
    let launch: LaunchFile = serde_json::from_slice(&std::fs::read(path)?)?;
    let platform = cairn_host::adapter();
    let result = supervise(platform.as_ref(), &launch).await;
    if let Err(error) = &result {
        let record =
            ExitRecord { code: None, requested: false, failed: true, error: Some(format!("{error:#}")) };
        write_record(platform.as_ref(), &launch.exit_path, &record)?;
    }
    result
}

fn write_record(platform: &dyn PlatformAdapter, path: &Path, record: &impl serde::Serialize) -> Result<()> {
    platform.write_private(path, &serde_json::to_vec(record)?)?;
    Ok(())
}

struct Shared {
    token: String,
    pid: u32,
    stopping: AtomicBool,
    control: mpsc::Sender<Action>,
}

async fn supervise(platform: &dyn PlatformAdapter, launch: &LaunchFile) -> Result<()> {
    platform.guard_self().context("creating the process guard")?;
    let mut listener = platform.listen(&launch.endpoint).context("opening the control endpoint")?;

    let mut process = platform
        .spawn_supervised(&ProcessSpec {
            program: launch.program.clone(),
            args: launch.args.clone(),
            cwd: launch.cwd.clone(),
            env_remove: JVM_ENV.to_vec(),
        })
        .with_context(|| format!("starting '{}'", launch.program))?;
    let identity = process.identity();
    write_record(
        platform,
        &launch.child_path,
        &ChildRecord {
            pid: identity.pid,
            started_at: identity.started_at,
            supervisor_pid: std::process::id(),
        },
    )?;

    let io = process.take_io().context("child has no stdio")?;
    let mut stdin = io.stdin;
    let (log_tx, mut log_rx) = mpsc::channel::<Vec<u8>>(1024);
    tokio::spawn(pump(io.stdout, log_tx.clone()));
    tokio::spawn(pump(io.stderr, log_tx));
    let mut log = tokio::fs::File::create(&launch.log_path).await?;
    let failed = Arc::new(AtomicBool::new(false));
    let (markers, seen) = (launch.failure_markers.clone(), failed.clone());
    let writer = tokio::spawn(async move {
        while let Some(line) = log_rx.recv().await {
            if is_failure(&line, &markers) {
                seen.store(true, Ordering::SeqCst);
            }
            // Keep draining on a full disk, or the server blocks on stdout.
            let _ = log.write_all(&line).await;
            let _ = log.flush().await;
        }
    });

    let (control, mut actions) = mpsc::channel(64);
    let shared = Arc::new(Shared {
        token: launch.token.clone(),
        pid: identity.pid,
        stopping: AtomicBool::new(false),
        control: control.clone(),
    });
    let server = tokio::spawn({
        let shared = shared.clone();
        async move {
            loop {
                match listener.accept().await {
                    Ok(stream) => {
                        tokio::spawn(serve(stream, shared.clone()));
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        }
    });
    tokio::spawn(forward_signals(control));

    // Escalation: stop command -> OS terminate -> kill.
    let stop_timeout = Duration::from_secs(launch.stop_timeout_secs);
    let mut deadline: Option<Instant> = None;
    let mut terminated = false;
    let code = loop {
        tokio::select! {
            code = process.wait() => break code?,
            Some(action) = actions.recv() => match action {
                Action::Command { line } => {
                    // Bounded: a hung server must not block Kill.
                    let _ = timeout(Duration::from_secs(2), write_line(&mut stdin, &line)).await;
                }
                Action::Stop if deadline.is_none() => {
                    shared.stopping.store(true, Ordering::SeqCst);
                    deadline = Some(Instant::now() + stop_timeout);
                    let _ = timeout(Duration::from_secs(2), write_line(&mut stdin, &launch.stop_command)).await;
                }
                Action::Kill => {
                    shared.stopping.store(true, Ordering::SeqCst);
                    process.kill_tree()?;
                }
                Action::Stop | Action::Status => {}
            },
            () = tokio::time::sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                if terminated {
                    process.kill_tree()?;
                    deadline = None;
                } else {
                    process.request_terminate()?;
                    terminated = true;
                    deadline = Some(Instant::now() + TERMINATE_GRACE);
                }
            }
        }
    };

    // Stragglers would keep the pipes (and the game port) open.
    let _ = process.kill_tree();
    let _ = timeout(Duration::from_secs(2), writer).await;
    let record = ExitRecord {
        code,
        requested: shared.stopping.load(Ordering::SeqCst),
        failed: failed.load(Ordering::SeqCst),
        error: None,
    };
    write_record(platform, &launch.exit_path, &record)?;
    server.abort();
    // Unix sockets leave a file behind; named pipes do not.
    #[cfg(unix)]
    let _ = std::fs::remove_file(&launch.endpoint);
    Ok(())
}

/// Only error-level lines count, so that chat cannot fake a crash.
fn is_failure(line: &[u8], markers: &[String]) -> bool {
    if markers.is_empty() {
        return false;
    }
    let text = String::from_utf8_lossy(line);
    let level = text.split_once("]: ").map_or("", |(prefix, _)| prefix);
    (level.ends_with("ERROR") || level.ends_with("FATAL"))
        && markers.iter().any(|m| text.contains(m.as_str()))
}

async fn write_line(stdin: &mut (impl AsyncWriteExt + Unpin), line: &str) -> std::io::Result<()> {
    stdin.write_all(format!("{line}\n").as_bytes()).await?;
    stdin.flush().await
}

/// Forwards whole lines; overlong ones are split so memory stays bounded.
async fn pump(source: impl AsyncRead + Unpin, sink: mpsc::Sender<Vec<u8>>) {
    let mut reader = BufReader::new(source);
    loop {
        let mut line = Vec::new();
        match (&mut reader).take(16 * 1024).read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if !line.ends_with(b"\n") {
                    line.push(b'\n');
                }
                if sink.send(line).await.is_err() {
                    return;
                }
            }
        }
    }
}

async fn serve(stream: Box<dyn cairn_platform::IpcStream>, shared: Arc<Shared>) {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    let read = async { (&mut stream).take(MAX_REQUEST).read_line(&mut line).await };
    if !matches!(timeout(Duration::from_secs(5), read).await, Ok(Ok(n)) if n > 0) {
        return;
    }
    let error = match serde_json::from_str::<ShimRequest>(&line) {
        Ok(request) if request.token == shared.token => match request.action {
            Action::Status => None,
            action => shared.control.send(action).await.err().map(|_| "server has exited".to_owned()),
        },
        Ok(_) => return,
        Err(e) => Some(e.to_string()),
    };
    let reply = ShimReply {
        ok: error.is_none(),
        error,
        pid: shared.pid,
        stopping: shared.stopping.load(Ordering::SeqCst),
    };
    if let Ok(mut bytes) = serde_json::to_vec(&reply) {
        bytes.push(b'\n');
        let _ = stream.write_all(&bytes).await;
        let _ = stream.flush().await;
        // Wait for the peer to close so a Windows pipe is not torn down early.
        let _ = timeout(Duration::from_secs(1), stream.read(&mut [0; 1])).await;
    }
}

/// A logout or `kill` of the shim still saves the world first.
async fn forward_signals(control: mpsc::Sender<Action>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let (Ok(mut term), Ok(mut int)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt()))
        else {
            return;
        };
        tokio::select! { _ = term.recv() => {}, _ = int.recv() => {} }
    }
    #[cfg(not(unix))]
    if tokio::signal::ctrl_c().await.is_err() {
        return;
    }
    let _ = control.send(Action::Stop).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_error_lines_mark_a_failure() {
        let markers = vec!["This crash report has been saved to".to_owned()];
        let vanilla = b"[18:32:43] [Server thread/ERROR]: This crash report has been saved to: x\n";
        let paper = b"[18:32:43 ERROR]: This crash report has been saved to: x\n";
        let chat = b"[18:32:43] [Server thread/INFO]: <a> ERROR]: This crash report has been saved to\n";
        assert!(is_failure(vanilla, &markers) && is_failure(paper, &markers));
        assert!(!is_failure(chat, &markers));
        assert!(!is_failure(vanilla, &[]));
    }
}
