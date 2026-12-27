//! One JSON line per request and per reply, one request per connection.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A `stop_command` that is not typed but sent as the system's own interrupt,
/// for programs that only listen to Ctrl+C.
pub const INTERRUPT: &str = "\u{3}";

/// Written by the daemon, read by the shim at startup.
#[derive(Debug, Serialize, Deserialize)]
pub struct LaunchFile {
    pub endpoint: String,
    pub token: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub stop_command: String,
    pub stop_timeout_secs: u64,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Text in an error line that means the run failed, whatever the exit code.
    pub failure_markers: Vec<String>,
    pub log_path: PathBuf,
    /// Child identity, used to clean up if the shim itself dies.
    pub child_path: PathBuf,
    pub exit_path: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChildRecord {
    pub pid: u32,
    pub started_at: u64,
    pub supervisor_pid: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExitRecord {
    pub code: Option<i32>,
    /// True when the exit followed a stop or kill request.
    pub requested: bool,
    /// A failure marker appeared: Minecraft exits with 0 after some crashes.
    pub failed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ShimRequest {
    pub token: String,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Status,
    Command { line: String },
    Stop,
    Kill,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ShimReply {
    pub ok: bool,
    pub error: Option<String>,
    pub pid: u32,
    pub stopping: bool,
}
