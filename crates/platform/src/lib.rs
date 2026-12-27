//! The only seam between Cairn and the operating system.

mod binary;

pub use binary::binary_arch;

use async_trait::async_trait;
use std::{
    io,
    path::{Path, PathBuf},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    process::{ChildStderr, ChildStdin, ChildStdout},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
    Other,
}

#[derive(Debug, Clone)]
pub struct HostInfo {
    pub os: &'static str,
    /// Native CPU architecture, even when this binary runs emulated.
    pub arch: Arch,
    pub total_ram_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct AppDirs {
    pub data: PathBuf,
}

impl AppDirs {
    /// `CAIRN_HOME` overrides the platform default (portable installs, tests).
    pub fn resolve(platform_default: impl FnOnce() -> io::Result<PathBuf>) -> io::Result<Self> {
        let data = match std::env::var_os("CAIRN_HOME") {
            Some(dir) if !dir.is_empty() => std::path::absolute(dir)?,
            _ => platform_default()?,
        };
        Ok(Self { data })
    }

    pub fn run(&self) -> PathBuf {
        self.data.join("run")
    }

    pub fn instances(&self) -> PathBuf {
        self.data.join("instances")
    }

    pub fn database(&self) -> PathBuf {
        self.data.join("cairn.db")
    }

    /// Stable short hash of the data directory, so that two installs never
    /// share an IPC endpoint (FNV-1a: stable across builds, not secret).
    pub fn fingerprint(&self) -> String {
        let hash = self
            .data
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
        format!("{hash:016x}")
    }
}

/// Starts a log over once it is larger than `limit`, keeping the last one as
/// `<name>.previous.log`. A log that cannot be moved just goes on.
pub fn rotate_log(log: &Path, limit: u64) -> io::Result<()> {
    if std::fs::metadata(log).is_ok_and(|m| m.len() > limit) {
        std::fs::rename(log, previous_log(log))?;
    }
    Ok(())
}

pub fn previous_log(log: &Path) -> PathBuf {
    log.with_extension("previous.log")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Clone,
    Hardlink,
    Copy,
}

#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env_remove: Vec<&'static str>,
    /// Added to the environment. Secrets go here, not in `args`, which every
    /// program of the user can read.
    pub env: Vec<(String, String)>,
    /// `request_interrupt` will be used on it.
    pub interruptible: bool,
}

/// PID plus creation time: a recycled PID never matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub started_at: u64,
}

pub struct ProcessIo {
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
    pub stderr: ChildStderr,
}

/// (fast, efficiency) cores from macOS performance levels, fastest first.
/// The names matter: M5 Pro and Max have "Super" and "Performance" levels and
/// no efficiency cores, so the last level is not always the slow one.
pub fn split_cores(levels: &[(Option<String>, u32)]) -> Option<(u32, u32)> {
    let slow = |index: usize, name: &Option<String>| match name {
        Some(name) => name.eq_ignore_ascii_case("efficiency"),
        None => index > 0 && index + 1 == levels.len(),
    };
    let (mut fast, mut efficiency) = (0, 0);
    for (index, (name, cores)) in levels.iter().enumerate() {
        if slow(index, name) {
            efficiency += cores;
        } else {
            fast += cores;
        }
    }
    (fast + efficiency > 0).then_some((fast, efficiency))
}

#[async_trait]
pub trait ProcessHandle: Send {
    fn identity(&self) -> ProcessIdentity;
    fn take_io(&mut self) -> Option<ProcessIo>;
    async fn wait(&mut self) -> io::Result<Option<i32>>;
    /// What Ctrl+C in a terminal does, for this process and not for us.
    fn request_interrupt(&self) -> io::Result<()>;
    /// Polite OS-level request (SIGTERM). No-op where none exists.
    fn request_terminate(&self) -> io::Result<()>;
    fn kill_tree(&self) -> io::Result<()>;
}

pub trait IpcStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> IpcStream for T {}

#[async_trait]
pub trait IpcListener: Send {
    async fn accept(&mut self) -> io::Result<Box<dyn IpcStream>>;
}

#[async_trait]
pub trait PlatformAdapter: Send + Sync {
    fn dirs(&self) -> io::Result<AppDirs>;
    fn host_info(&self) -> io::Result<HostInfo>;

    /// Creates the directory, readable by the current user only.
    fn create_private_dir(&self, dir: &Path) -> io::Result<()>;
    /// Atomically replaces `path` with a file readable by the current user only.
    fn write_private(&self, path: &Path, contents: &[u8]) -> io::Result<()>;

    /// For immutable files only (vault JARs). `dst` must not exist.
    fn link_immutable(&self, src: &Path, dst: &Path) -> io::Result<LinkKind>;

    fn endpoint(&self, dirs: &AppDirs, name: &str) -> io::Result<String>;
    fn listen(&self, endpoint: &str) -> io::Result<Box<dyn IpcListener>>;
    async fn connect(&self, endpoint: &str) -> io::Result<Box<dyn IpcStream>>;

    /// Bytes the current user can still write on the disk that holds `dir`.
    fn free_space(&self, dir: &Path) -> io::Result<u64>;

    /// (performance, efficiency) physical cores, when the system tells them apart.
    fn cpu_cores(&self) -> Option<(u32, u32)> {
        None
    }

    /// JVM flags this operating system needs.
    fn jvm_args(&self) -> Vec<String> {
        Vec::new()
    }

    /// Ties every future descendant to the life of the calling process,
    /// where the OS can guarantee it.
    fn guard_self(&self) -> io::Result<()>;
    fn spawn_supervised(&self, spec: &ProcessSpec) -> io::Result<Box<dyn ProcessHandle>>;
    /// Starts a process that outlives the caller.
    fn spawn_detached(&self, program: &Path, args: &[&str], log: &Path) -> io::Result<()>;
    /// Whether some process has this id now.
    fn is_running(&self, pid: u32) -> bool;
    /// Kills a process left behind by a dead supervisor. Returns false if it
    /// is already gone or the PID now belongs to someone else.
    fn kill_orphan(&self, identity: ProcessIdentity) -> io::Result<bool>;
}

#[cfg(test)]
mod core_tests {
    use super::split_cores;

    fn levels(list: &[(&str, u32)]) -> Vec<(Option<String>, u32)> {
        list.iter().map(|(name, cores)| (Some((*name).to_owned()), *cores)).collect()
    }

    #[test]
    fn mac_core_levels_are_read_by_name() {
        assert_eq!(split_cores(&levels(&[("Performance", 4), ("Efficiency", 6)])), Some((4, 6)));
        assert_eq!(split_cores(&levels(&[("Super", 6), ("Performance", 12)])), Some((18, 0)));
        assert_eq!(split_cores(&levels(&[("Super", 4), ("Efficiency", 6)])), Some((4, 6)));
        assert_eq!(split_cores(&[(None, 8), (None, 4)]), Some((8, 4)));
        assert_eq!(split_cores(&[]), None);
    }
}
