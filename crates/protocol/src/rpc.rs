use cairn_core::{InstanceSpec, InstanceState, Lifecycle};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: u32 = 1;
pub const TOKEN_FILE: &str = "daemon.token";
pub const ENDPOINT_NAME: &str = "daemon";

pub const PARSE_ERROR: i32 = -32700;
pub const METHOD_NOT_FOUND: i32 = -32601;
pub const INVALID_PARAMS: i32 = -32602;
pub const APP_ERROR: i32 = -32000;
pub const UNAUTHORIZED: i32 = -32001;

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl Request {
    pub fn new(id: u64, method: &str, params: Value) -> Self {
        Self { jsonrpc: "2.0".into(), id, method: method.into(), params }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: String,
    pub method: String,
    pub params: Event,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub topic: String,
    pub seq: u64,
    pub data: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HelloParams {
    pub protocol: u32,
    pub token: String,
    pub client: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateParams {
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default = "default_stop_command")]
    pub stop_command: String,
    #[serde(default = "default_stop_timeout")]
    pub stop_timeout_secs: u64,
    #[serde(default)]
    pub lifecycle: Lifecycle,
}

fn default_stop_command() -> String {
    "stop".into()
}

fn default_stop_timeout() -> u64 {
    60
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdParams {
    pub instance_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandParams {
    pub instance_id: String,
    pub line: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsParams {
    pub instance_id: String,
    #[serde(default)]
    pub from_offset: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsResult {
    pub lines: Vec<String>,
    pub next_offset: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ShutdownParams {
    /// Leave every server running, e.g. to upgrade the daemon.
    #[serde(default)]
    pub detach: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SubscribeParams {
    pub topics: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceView {
    #[serde(flatten)]
    pub spec: InstanceSpec,
    pub state: InstanceState,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    /// Present for a Live One World.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateServerParams {
    pub name: String,
    pub provider: String,
    pub version: String,
    /// Loader version; the recommended one when absent.
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub lan: bool,
    /// The user's own acceptance of https://aka.ms/MinecraftEULA.
    #[serde(default)]
    pub accept_eula: bool,
    #[serde(default)]
    pub experimental: bool,
    #[serde(default)]
    pub allow_emulation: bool,
    #[serde(default)]
    pub lifecycle: Lifecycle,
}

fn default_port() -> u16 {
    25565
}

#[derive(Debug, Serialize, Deserialize)]
pub struct VersionsParams {
    pub provider: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JavaImportParams {
    pub path: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobParams {
    pub job_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub job_id: u64,
    /// What it is about, in the user's words.
    #[serde(default)]
    pub title: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub started_at: u64,
    #[serde(default)]
    pub ended_at: Option<u64>,
    #[serde(default)]
    pub can_cancel: bool,
    pub state: JobState,
    pub stage: String,
    pub done: u64,
    pub total: Option<u64>,
    pub result: Option<Value>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ItemParams {
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldMapParams {
    pub world_id: String,
    /// One area of a One World project; the whole world when absent.
    #[serde(default)]
    pub area: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldParams {
    pub world_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldNameParams {
    pub world_id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldImportParams {
    /// A folder or a .zip on this computer.
    pub source: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldExportParams {
    pub world_id: String,
    /// An existing folder; the user's Downloads when absent.
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldAttachParams {
    pub world_id: String,
    pub instance_id: String,
    /// Go on although the two versions cannot be compared.
    #[serde(default)]
    pub unknown_version: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldFreshParams {
    pub instance_id: String,
    /// Empty for a random one.
    #[serde(default)]
    pub seed: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldFromBackupParams {
    pub instance_id: String,
    pub backup_id: String,
    pub name: String,
}

/// A partially composed stack. Everything is optional: the Composer asks after
/// every change.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ComposeParams {
    pub name: String,
    pub provider: Option<String>,
    pub version: Option<String>,
    pub memory_mb: Option<u32>,
    pub port: Option<u16>,
    pub lan: bool,
    pub accept_eula: bool,
    pub experimental: bool,
    pub allow_emulation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Warning,
    Error,
    /// Nothing to judge yet.
    Pending,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Slot {
    pub slot: String,
    pub level: Level,
    pub message: String,
}

/// Dry run: what building the stack would do. Nothing is downloaded or opened.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub java_major: Option<u16>,
    pub java_installed: bool,
    pub server_bytes: Option<u64>,
    pub memory_mb: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Validation {
    pub slots: Vec<Slot>,
    pub plan: Plan,
    pub ready: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetNetworkParams {
    pub instance_id: String,
    pub lan: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckRouterParams {
    pub instance_id: String,
    /// Also ask a third-party service for the public address.
    #[serde(default)]
    pub ask_public_ip: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAddressParams {
    pub instance_id: String,
    pub address: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectParams {
    /// A .mrpack, .zip or instance folder on this computer.
    pub path: String,
    /// For server packs, which do not say what they are.
    #[serde(default)]
    pub minecraft: Option<String>,
    #[serde(default)]
    pub loader: Option<String>,
    /// Ask Modrinth whether each mod supports servers (sends file hashes).
    #[serde(default)]
    pub ask_modrinth: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFromPackParams {
    pub draft_id: u64,
    pub name: String,
    /// File name to "keep" or "exclude", overriding the suggestion.
    #[serde(default)]
    pub decisions: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub lan: bool,
    #[serde(default)]
    pub accept_eula: bool,
}

/// A chat service that can command Cairn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Telegram,
    Discord,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RemoteServiceParams {
    pub service: Service,
}

/// No `Debug`: the token must never reach a log.
#[derive(Serialize, Deserialize)]
pub struct RemoteConnectParams {
    pub service: Service,
    pub token: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RemoteUnlinkParams {
    pub service: Service,
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RemoteOptionsParams {
    pub console: bool,
    pub notices: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileParams {
    pub instance_id: String,
    pub path: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileWriteParams {
    pub instance_id: String,
    pub path: String,
    pub text: String,
    pub hash: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KeyParams {
    pub key: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModParams {
    pub instance_id: String,
    pub file: String,
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCreateParams {
    pub instance_id: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupParams {
    pub instance_id: String,
    pub backup_id: String,
}

/// `every_hours` 0 switches scheduled backups off.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPolicy {
    pub every_hours: u32,
    pub keep: u32,
}

impl Default for BackupPolicy {
    fn default() -> Self {
        Self { every_hours: 0, keep: 10 }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPolicyParams {
    pub instance_id: String,
    #[serde(flatten)]
    pub policy: BackupPolicy,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetMemoryParams {
    pub instance_id: String,
    pub memory_mb: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPortParams {
    pub instance_id: String,
    pub port: u16,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunerSetParams {
    pub instance_id: String,
    pub mode: Option<String>,
    pub preset: Option<String>,
    pub governor: Option<bool>,
    pub key: Option<String>,
    pub setting: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossplayParams {
    pub instance_id: String,
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotsParams {
    pub instance_id: String,
    pub count: u8,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveDriftParams {
    pub instance_id: String,
    pub key: String,
    /// Adopt the value found instead of putting Cairn's back.
    pub keep: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyParams {
    pub instance_id: String,
    pub key: String,
}
