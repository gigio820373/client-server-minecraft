//! Each child leads its own process group, signalled as a whole.

use async_trait::async_trait;
use cairn_platform::*;
use std::{fs::File, io, os::unix::process::CommandExt, path::Path, process::Stdio};

struct MacProcess {
    child: tokio::process::Child,
    identity: ProcessIdentity,
}

pub(crate) fn spawn_supervised(spec: &ProcessSpec) -> io::Result<Box<dyn ProcessHandle>> {
    let mut command = tokio::process::Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    for key in &spec.env_remove {
        command.env_remove(key);
    }
    command.envs(spec.env.iter().map(|(key, value)| (key, value)));
    let child = command.spawn()?;
    let pid = child.id().ok_or_else(|| io::Error::other("process exited during startup"))?;
    let identity = ProcessIdentity { pid, started_at: start_time(pid).unwrap_or(0) };
    keep_awake(pid);
    Ok(Box::new(MacProcess { child, identity }))
}

/// An idle Mac goes to sleep and takes the server with it. `caffeinate` holds
/// the sleep off and leaves on its own when process `pid` ends.
fn keep_awake(pid: u32) {
    // If it cannot start, the server runs anyway.
    let _ = tokio::process::Command::new("/usr/bin/caffeinate")
        .args(["-i", "-w", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[async_trait]
impl ProcessHandle for MacProcess {
    fn identity(&self) -> ProcessIdentity {
        self.identity
    }

    fn take_io(&mut self) -> Option<ProcessIo> {
        Some(ProcessIo {
            stdin: self.child.stdin.take()?,
            stdout: self.child.stdout.take()?,
            stderr: self.child.stderr.take()?,
        })
    }

    async fn wait(&mut self) -> io::Result<Option<i32>> {
        Ok(self.child.wait().await?.code())
    }

    fn request_interrupt(&self) -> io::Result<()> {
        signal_group(self.identity.pid, libc::SIGINT)
    }

    fn request_terminate(&self) -> io::Result<()> {
        signal_group(self.identity.pid, libc::SIGTERM)
    }

    fn kill_tree(&self) -> io::Result<()> {
        signal_group(self.identity.pid, libc::SIGKILL)
    }
}

fn signal_group(leader: u32, signal: i32) -> io::Result<()> {
    // SAFETY: plain syscall; `leader` is a PID we spawned or verified.
    if unsafe { libc::killpg(leader as libc::pid_t, signal) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(error)
    }
}

fn start_time(pid: u32) -> Option<u64> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: the buffer is exactly `size` bytes.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (written == size).then(|| info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
}

pub(crate) fn spawn_detached(program: &Path, args: &[&str], log: &Path) -> io::Result<()> {
    let log = File::options().create(true).append(true).open(log)?;
    let mut command = std::process::Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
    // SAFETY: `setsid` is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    // Reap it if it exits while we are still alive.
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub(crate) fn kill_orphan(identity: ProcessIdentity) -> io::Result<bool> {
    if start_time(identity.pid) != Some(identity.started_at) {
        return Ok(false);
    }
    signal_group(identity.pid, libc::SIGKILL)?;
    Ok(true)
}
