//! Domain types shared by every crate. No I/O here.

use serde::{Deserialize, Serialize};

/// What happens to a running instance when the daemon is shut down on purpose.
/// A daemon *crash* never stops instances: they are reattached on restart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    #[default]
    StopWithDaemon,
    KeepRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceState {
    Stopped,
    Running,
    Stopping,
    Crashed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceSpec {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    /// Working directory; the instance folder when absent.
    pub cwd: Option<String>,
    /// Line written to stdin to ask for a clean shutdown.
    pub stop_command: String,
    pub stop_timeout_secs: u64,
    pub lifecycle: Lifecycle,
    /// Present for Minecraft servers, absent for generic processes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub provider: String,
    pub version: String,
    pub build: Option<String>,
    pub java_id: String,
    pub memory_mb: u32,
    pub port: u16,
    /// Listen on every interface instead of loopback only.
    pub lan: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntime {
    pub id: String,
    pub vendor: String,
    pub major: u16,
    pub version: String,
    pub arch: String,
    pub executable: std::path::PathBuf,
    /// Installed by Cairn, as opposed to imported.
    pub managed: bool,
}
