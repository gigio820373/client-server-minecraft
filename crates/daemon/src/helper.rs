//! The in-game helper of the players, which lives in the bridge plugin.

use crate::instances::Manager;
use anyhow::{ensure, Context, Result};
use cairn_core::InstanceSpec;
use cairn_protocol::shim::Action;
use serde_json::{json, Value};
use std::fs;

/// Present only while the helper is wanted.
pub(crate) const FILE: &str = "helper.json";

impl Manager {
    pub(crate) fn has_helper(&self, id: &str) -> bool {
        self.home(id).join(FILE).exists()
    }

    pub fn helper_status(&self, id: &str) -> Result<Value> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        Ok(
            json!({ "available": cairn_providers::runs_paper_plugins(&server.provider), "enabled": self.has_helper(id) }),
        )
    }

    /// Takes effect at once if the server already has the plugin.
    pub async fn set_helper(&self, id: &str, enabled: bool) -> Result<()> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        ensure!(
            cairn_providers::runs_paper_plugins(&server.provider),
            "the helper needs a Paper or Purpur server"
        );
        let _guard = self.transition.lock().await;
        self.ensure_not_restoring(id)?;
        let before = self.has_helper(id);
        if enabled {
            fs::write(self.home(id).join(FILE), "{}")?;
        } else if before {
            fs::remove_file(self.home(id).join(FILE))?;
        }
        if self.ask(id, Action::Status).await.is_some() {
            let word = if enabled { "on" } else { "off" };
            self.command(id, format!("cairnbridge helper {word}")).await?;
        }
        self.audit(id, "helper", &before.to_string(), &enabled.to_string())
    }

    /// Called by `start`.
    pub(crate) fn add_helper_args(&self, spec: &mut InstanceSpec) {
        if spec.server.is_some() && self.has_helper(&spec.id) {
            spec.args.insert(0, "-Dcairn.helper=on".into());
        }
    }
}
