//! Bedrock players (phones, consoles) on a Paper server, through Geyser.

use crate::{guard, instances::Manager, servers::bind_ip};
use anyhow::{ensure, Context, Result};
use cairn_core::{InstanceSpec, ServerInfo};
use cairn_protocol::shim::Action;
use cairn_providers::{crossplay_plugins, CROSSPLAY_FILES};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, net::UdpSocket, path::PathBuf};

pub(crate) const FILE: &str = "crossplay.json";
const FIRST_PORT: u16 = 19132;
const SECURE: &str = "enforce-secure-profile";

/// Present only while crossplay is on.
#[derive(Debug, Serialize, Deserialize)]
struct Crossplay {
    port: u16,
    /// What `enforce-secure-profile` said before.
    secure_before: String,
    /// Whether Bedrock players may join; can change while the server runs.
    #[serde(default = "yes")]
    open: bool,
}

fn yes() -> bool {
    true
}

/// Geyser runs on Paper 1.20.5 and newer.
fn supports(server: &ServerInfo) -> bool {
    let mut parts = server.version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let recent = match (parts.next(), parts.next(), parts.next()) {
        (Some(1), Some(minor), patch) => minor > 20 || (minor == 20 && patch.unwrap_or(0) >= 5),
        (Some(major), _, _) => major >= 26,
        _ => false,
    };
    cairn_providers::runs_paper_plugins(&server.provider) && recent
}

impl Manager {
    fn crossplay_path(&self, id: &str) -> PathBuf {
        self.home(id).join(FILE)
    }

    fn crossplay(&self, id: &str) -> Option<Crossplay> {
        fs::read(self.crossplay_path(id)).ok().and_then(|b| serde_json::from_slice(&b).ok())
    }

    pub(crate) fn crossplay_status(&self, id: &str, server: &ServerInfo) -> Value {
        let state = self.crossplay(id);
        json!({
            "available": supports(server),
            "enabled": state.is_some(),
            "port": state.as_ref().map(|s| s.port),
            "open": state.is_some_and(|s| s.open),
        })
    }

    /// Turning it on again also updates the plugins.
    pub async fn set_crossplay(&self, id: &str, enabled: bool) -> Result<()> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        // Download before taking the lock: it can take a while.
        let jars = if enabled {
            ensure!(supports(&server), "crossplay needs a Paper server, version 1.20.5 or newer");
            let mut jars = Vec::new();
            for remote in crossplay_plugins(self.vault.http()).await? {
                jars.push(self.vault.fetch(&remote, &|_, _| {}).await?);
            }
            jars
        } else {
            Vec::new()
        };

        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        let home = self.home(id);
        let plugins = home.join("plugins");
        let properties = guard::read_for_edit(&home)?.context("server.properties is missing")?;
        let before = self.crossplay(id);

        if !enabled {
            let Some(state) = before else { return Ok(()) };
            for name in CROSSPLAY_FILES {
                let jar = plugins.join(name);
                if jar.exists() {
                    fs::remove_file(jar)?;
                }
            }
            let restored = guard::set_value(&properties, SECURE, &state.secure_before);
            fs::write(home.join("server.properties"), restored)?;
            fs::remove_file(self.crossplay_path(id))?;
            return self.audit(id, "crossplay", "true", "false");
        }

        if before.is_none() {
            // Plugins the user added by hand are not ours to replace.
            for entry in fs::read_dir(&plugins).into_iter().flatten().filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let theirs = ["geyser", "floodgate", "viaversion"].iter().any(|p| name.starts_with(p));
                ensure!(
                    !(theirs && name.ends_with(".jar")),
                    "{name} is already in the plugins folder: remove it or keep managing it by hand"
                );
            }
        }
        let port = match &before {
            Some(state) => state.port,
            None => self.free_bedrock_port()?,
        };
        let secure_before = before.as_ref().map_or_else(
            || guard::value(&properties, SECURE).unwrap_or("true").to_owned(),
            |s| s.secure_before.clone(),
        );
        let open = before.as_ref().is_none_or(|s| s.open);
        // Written first, so that a half-done install can still be turned off.
        let state = Crossplay { port, secure_before, open };
        fs::write(self.crossplay_path(id), serde_json::to_vec(&state)?)?;
        fs::create_dir_all(&plugins)?;
        for (name, blob) in CROSSPLAY_FILES.iter().zip(jars) {
            fs::copy(blob, plugins.join(name)).with_context(|| format!("installing {name}"))?;
        }
        // Bedrock clients cannot sign chat messages the Java way.
        fs::write(home.join("server.properties"), guard::set_value(&properties, SECURE, "false"))?;
        self.audit(id, "crossplay", "false", "true")
    }

    /// Works while the server runs: the bridge plugin does the gatekeeping.
    pub async fn set_bedrock(&self, id: &str, open: bool) -> Result<()> {
        let _guard = self.transition.lock().await;
        self.ensure_not_restoring(id)?;
        let mut state = self.crossplay(id).context("install crossplay first")?;
        let before = std::mem::replace(&mut state.open, open);
        if self.ask(id, Action::Status).await.is_some() {
            let word = if open { "on" } else { "off" };
            self.command(id, format!("cairnbridge bedrock {word}")).await?;
        }
        fs::write(self.crossplay_path(id), serde_json::to_vec(&state)?)?;
        self.audit(id, "bedrock open", &before.to_string(), &open.to_string())
    }

    pub(crate) fn has_crossplay(&self, id: &str) -> bool {
        self.crossplay(id).is_some()
    }

    fn free_bedrock_port(&self) -> Result<u16> {
        let taken: Vec<u16> = self
            .store
            .lock()
            .unwrap()
            .list()?
            .iter()
            .filter_map(|spec| self.crossplay(&spec.id).map(|s| s.port))
            .collect();
        (FIRST_PORT..FIRST_PORT + 100).find(|p| !taken.contains(p)).context("no free Bedrock port")
    }

    /// Called by `start`: tells Geyser where to listen, matching the server.
    pub(crate) fn add_crossplay_args(&self, spec: &mut InstanceSpec) -> Result<()> {
        let (Some(server), Some(state)) = (&spec.server, self.crossplay(&spec.id)) else { return Ok(()) };
        let address = bind_ip(server.lan);
        let address = if address.is_empty() { "0.0.0.0" } else { address };
        UdpSocket::bind((address, state.port))
            .with_context(|| format!("Bedrock port {} is already in use", state.port))?;
        let gate = if state.open { "open" } else { "closed" };
        spec.args.splice(
            0..0,
            [
                format!("-DgeyserUdpPort={}", state.port),
                format!("-DgeyserUdpAddress={address}"),
                format!("-Dcairn.bedrock={gate}"),
            ],
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recent_paper() {
        let server = |provider: &str, version: &str| ServerInfo {
            provider: provider.into(),
            version: version.into(),
            build: None,
            java_id: "x".into(),
            memory_mb: 1024,
            port: 25565,
            lan: false,
        };
        assert!(supports(&server("paper", "1.20.5")) && supports(&server("paper", "1.21.11")));
        assert!(supports(&server("paper", "26.3")));
        assert!(!supports(&server("paper", "1.20.4")) && !supports(&server("fabric", "26.3")));
    }
}
