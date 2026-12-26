//! Friends from outside through the playit.gg plugin: installed on request, and
//! what it says in the console (claim link, address) read back for the app.

use crate::{guard, instances::Manager};
use anyhow::{ensure, Context, Result};
use cairn_core::ServerInfo;
use cairn_protocol::shim::Action;
use cairn_providers::{playit_plugin, PLAYIT_FILE};
use serde_json::{json, Value};
use std::fs;

const CLAIM: &str = "https://playit.gg/claim/";
const CLAIMED: &str = "keys setup complete";
const ADDRESS: &str = "found minecraft java tunnel: ";

/// The claim link still waiting for the user, and the tunnel's address.
fn read_console(log: &str) -> (Option<String>, Option<String>) {
    let claim = log.rfind(CLAIM).filter(|at| log.rfind(CLAIMED).is_none_or(|done| done < *at)).map(|at| {
        let code: String = log[at + CLAIM.len()..].chars().take_while(char::is_ascii_alphanumeric).collect();
        format!("{CLAIM}{code}")
    });
    let address = log.rfind(ADDRESS).map(|at| {
        log[at + ADDRESS.len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || ".-:".contains(*c))
            .collect()
    });
    (claim, address)
}

impl Manager {
    pub(crate) async fn playit_status(&self, id: &str, server: &ServerInfo) -> Value {
        let enabled = self.home(id).join("plugins").join(PLAYIT_FILE).is_file();
        let running = self.ask(id, Action::Status).await.is_some();
        let (claim, address) = if enabled {
            let log = tokio::fs::read(self.files(id).log).await.unwrap_or_default();
            read_console(&String::from_utf8_lossy(&log))
        } else {
            (None, None)
        };
        json!({
            "available": cairn_providers::runs_paper_plugins(&server.provider),
            "enabled": enabled,
            "claim": claim.filter(|_| running),
            "address": address,
        })
    }

    /// Makes the server reachable from the Internet: only on an explicit request.
    pub async fn set_playit(&self, id: &str, enabled: bool) -> Result<()> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        // Download before taking the lock: it can take a while.
        let jar = if enabled {
            ensure!(
                cairn_providers::runs_paper_plugins(&server.provider),
                "the playit plugin needs a Paper or Purpur server"
            );
            Some(self.vault.fetch(&playit_plugin(self.vault.http()).await?, &|_, _| {}).await?)
        } else {
            None
        };

        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        let home = self.home(id);
        let target = home.join("plugins").join(PLAYIT_FILE);
        match jar {
            Some(jar) => {
                guard::ensure_safe_to_expose(&home, true)?;
                let settings = home.join("plugins").join("playit-gg");
                fs::create_dir_all(&settings)?;
                // Only the Java tunnel: no changes to other plugins, no certificates.
                if !settings.join("config.yml").exists() {
                    fs::write(settings.join("config.yml"), "service-tunnels:\n  enabled: false\n")?;
                }
                fs::copy(jar, target).context("installing the playit plugin")?;
            }
            None if target.exists() => fs::remove_file(target)?,
            None => return Ok(()),
        }
        self.audit(id, "playit", &(!enabled).to_string(), &enabled.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_plugin_messages() {
        let waiting = "[INFO]: please visit: https://playit.gg/claim/0a1b2c\n";
        assert_eq!(read_console(waiting).0.as_deref(), Some("https://playit.gg/claim/0a1b2c"));
        let done = format!("{waiting}keys setup complete, ready to connect\nfound minecraft java tunnel: abc.gl.joinmc.link\n");
        assert_eq!(read_console(&done), (None, Some("abc.gl.joinmc.link".into())));
    }
}
