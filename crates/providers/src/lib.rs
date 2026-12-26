//! Server types behind one trait. A provider only *describes* what to install;
//! the daemon downloads, verifies and launches.

mod crossplay;
mod launch;
mod loaders;
mod paper;
mod playit;
mod purpur;
mod vanilla;

use anyhow::{bail, Result};
use async_trait::async_trait;
use cairn_vault::{Http, Remote};

pub use crossplay::{crossplay_plugins, FILES as CROSSPLAY_FILES};
pub use launch::server_args;
pub use loaders::Loader;
pub use paper::Paper;
pub use playit::{playit_plugin, PLAYIT_FILE};
pub use purpur::Purpur;
pub use vanilla::Vanilla;

#[derive(Debug, Clone)]
pub struct Resolved {
    pub version: String,
    pub build: Option<String>,
    pub java_major: u16,
    /// The server JAR itself, or the installer that produces it.
    pub server: Remote,
    pub jvm_args: Vec<String>,
    /// A file the arguments refer to, placed in the server folder.
    pub support_file: Option<(String, Remote)>,
    pub install: Install,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// Saved as `server.jar`.
    Jar,
    /// Run `java -jar <installer> <args>` inside the instance folder.
    Installer(Vec<String>),
}

#[async_trait]
pub trait ServerProvider: Send + Sync {
    fn id(&self) -> &'static str;
    /// Release versions, newest first.
    async fn versions(&self, http: &Http) -> Result<Vec<String>>;
    /// `experimental` also accepts builds not marked stable upstream.
    /// `loader` picks a loader version (modded servers only).
    async fn resolve(
        &self,
        http: &Http,
        version: &str,
        loader: Option<&str>,
        experimental: bool,
    ) -> Result<Resolved>;
}

/// Paper and its forks that run the same plugins (Folia does not).
pub fn runs_paper_plugins(provider: &str) -> bool {
    matches!(provider, "paper" | "purpur")
}

pub const IDS: &[&str] = &["vanilla", "paper", "purpur", "folia", "fabric", "quilt", "forge", "neoforge"];

pub fn provider(id: &str) -> Result<&'static dyn ServerProvider> {
    match id {
        "vanilla" => Ok(&Vanilla),
        "paper" => Ok(&Paper("paper")),
        "purpur" => Ok(&Purpur),
        "folia" => Ok(&Paper("folia")),
        "fabric" => Ok(&Loader::Fabric),
        "quilt" => Ok(&Loader::Quilt),
        "forge" => Ok(&Loader::Forge),
        "neoforge" => Ok(&Loader::NeoForge),
        other => bail!("unknown server type '{other}' (available: {})", IDS.join(", ")),
    }
}
