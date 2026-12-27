//! Live One World: Arnis runs a Vanilla server of its own and keeps building
//! the land around the players. Here it is one more instance, owned by a shim
//! like every other, so it outlives the daemon. It has no `ServerInfo`: Arnis
//! writes the server's settings itself, on every start.

use crate::{
    arnis::MapRequest,
    instances::{random_hex, Manager},
    worlds::{clean_name, LEVEL},
};
use anyhow::{ensure, Context, Result};
use cairn_core::{InstanceSpec, Lifecycle};
use cairn_protocol::shim::INTERRUPT;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};

pub(crate) const FILE: &str = "live.json";
/// Where Arnis keeps the server, the accepted EULA and its Java.
const SERVER: &str = "live-server";
/// Arnis finishes the piece of land it is on and saves before it leaves.
const STOP_TIMEOUT: u64 = 180;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveParams {
    name: String,
    /// The project to play in; a new one, from `map`, when absent.
    #[serde(default)]
    world_id: Option<String>,
    /// Where a new project starts, and how it is built.
    #[serde(default)]
    map: MapRequest,
    /// Minecraft's version, which must match the players' game.
    version: String,
    #[serde(default = "usual_distance")]
    view_distance: u32,
    port: u16,
    /// Players of the same network may join.
    #[serde(default)]
    lan: bool,
    accept_eula: bool,
}

fn usual_distance() -> u32 {
    12
}

/// What the interface needs to know about it.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Live {
    version: String,
    port: u16,
    lan: bool,
}

/// The folder of the server, written so that Arnis takes `live-server` for the
/// player's game. It adds its server to the game's multiplayer list, and
/// without this it would change the list in the real `.minecraft`: it uses the
/// parent of this path when that has a `versions` folder.
fn beside_the_game(home: &std::path::Path) -> PathBuf {
    home.join(SERVER).join("..")
}

impl LiveParams {
    fn check(&self) -> Result<()> {
        ensure!(
            self.accept_eula,
            "the Minecraft EULA (https://aka.ms/MinecraftEULA) must be accepted by you first"
        );
        ensure!(self.port >= 1024, "choose a port from 1024 up");
        ensure!((4..=32).contains(&self.view_distance), "la distanza visiva va da 4 a 32");
        // Arnis's worlds need it, and a snapshot's name would go on the command line.
        ensure!(
            crate::properties::at_least(&self.version, "1.21.4") == Some(true),
            "scegli una versione di Minecraft da 1.21.4 in su"
        );
        Ok(())
    }
}

impl Manager {
    pub(crate) fn is_live(&self, id: &str) -> bool {
        self.home(id).join(FILE).is_file()
    }

    /// Shown in place of what a server says about itself.
    pub(crate) fn live_view(&self, id: &str) -> Option<Value> {
        let live: Live = serde_json::from_slice(&std::fs::read(self.home(id).join(FILE)).ok()?).ok()?;
        Some(json!(live))
    }

    /// Where Arnis finds the accepted EULA and puts the server.
    pub(crate) fn live_env(&self, id: &str) -> Result<Vec<(String, String)>> {
        if !self.is_live(id) {
            return Ok(Vec::new());
        }
        let folder = self.home(id).join(SERVER);
        let folder = folder.to_str().context("the data folder is not valid Unicode")?;
        Ok(vec![("ARNIS_LIVE_SERVER_DIR".into(), folder.to_owned())])
    }

    fn live_program(&self) -> PathBuf {
        self.dirs.data.join("arnis-program").join(crate::arnis::VERSION)
    }

    /// Before a start: the program may have been removed by a clean-up.
    pub(crate) async fn restore_live(&self, id: &str) -> Result<()> {
        if !self.is_live(id) || PathBuf::from(&self.spec(id)?.program).is_file() {
            return Ok(());
        }
        let job = self.jobs.add("Arnis");
        let folder = self.live_program();
        std::fs::create_dir_all(&folder)?;
        let done = self.arnis_program(job, &folder).await;
        let (state, error) = match &done {
            Ok(_) => (cairn_protocol::rpc::JobState::Done, None),
            Err(e) => (cairn_protocol::rpc::JobState::Failed, Some(format!("{e:#}"))),
        };
        self.finish(job, state, None, error);
        done.map(drop).context("Arnis non c'è più e non riesco a riscaricarlo")
    }

    pub async fn live_create(self: &Arc<Self>, params: LiveParams) -> Result<u64> {
        params.check()?;
        let name = clean_name(&params.name)?;
        self.check_new_server(&name, params.accept_eula, params.port)?;
        let mut args = params.map.live_arguments(params.world_id.is_some())?;
        let held = match &params.world_id {
            Some(world) => {
                let held = self.hold_world(world).await?;
                ensure!(held.world.trashed_at.is_none(), "questo mondo è nel cestino: prima ripristinalo");
                ensure!(held.world.place.is_none(), "questo mondo è già in un server: prima toglilo da lì");
                let project = crate::worlds::project_areas(&held.main()).is_some();
                ensure!(project, "questo mondo non è un progetto One World");
                Some(held)
            }
            None => None,
        };
        Ok(self.run_job(&format!("Live One World: {name}"), |manager, job| async move {
            let folder = manager.live_program();
            std::fs::create_dir_all(&folder)?;
            let program = manager.arnis_program(job, &folder).await?;
            let id = random_hex(12)?;
            let home = manager.home(&id);
            manager.platform.create_private_dir(&home)?;
            let text = |path: PathBuf| {
                path.to_str().map(str::to_owned).context("the data folder is not valid Unicode")
            };
            args.extend([
                "--one-world".into(),
                "--live".into(),
                "--no-update-check".into(),
                format!("--output-dir={}", text(beside_the_game(&home))?),
                format!("--world-name={LEVEL}"),
                format!("--live-version={}", params.version),
                format!("--live-view-distance={}", params.view_distance),
                format!("--live-port={}", params.port),
            ]);
            if params.lan {
                args.push("--live-lan".into());
            }
            let spec = InstanceSpec {
                id: id.clone(),
                name,
                program: text(program)?,
                args,
                cwd: None,
                stop_command: INTERRUPT.into(),
                stop_timeout_secs: STOP_TIMEOUT,
                lifecycle: Lifecycle::StopWithDaemon,
                server: None,
            };
            let build = || -> Result<()> {
                std::fs::create_dir_all(home.join(SERVER).join("versions"))?;
                std::fs::write(
                    home.join(SERVER).join("eula.txt"),
                    "# Accepted by the user in Cairn\neula=true\n",
                )?;
                let live = Live { version: params.version.clone(), port: params.port, lan: params.lan };
                std::fs::write(home.join(FILE), serde_json::to_vec(&live)?)?;
                manager.store.lock().unwrap().insert(&spec)
            };
            if let Err(error) = build() {
                let _ = std::fs::remove_dir_all(&home);
                return Err(error);
            }
            if let Some(held) = held {
                // The project is still in the library if this fails.
                if let Err(error) = manager.lend_world(&id, &held) {
                    manager.store.lock().unwrap().delete(&id)?;
                    let _ = std::fs::remove_dir_all(&home);
                    return Err(error);
                }
            }
            Ok(json!(spec))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(over: Value) -> LiveParams {
        let mut all = json!({ "name": "Dal vivo", "version": "26.3", "port": 25565, "acceptEula": true });
        all.as_object_mut().unwrap().extend(over.as_object().unwrap().clone());
        serde_json::from_value(all).unwrap()
    }

    #[test]
    fn arnis_looks_for_the_game_in_our_folder() {
        let home = std::path::Path::new("servers").join("a");
        assert_eq!(beside_the_game(&home).parent(), Some(home.join(SERVER).as_path()));
    }

    #[test]
    fn nothing_starts_without_the_users_consent() {
        assert!(params(json!({})).check().is_ok());
        let refused = params(json!({ "acceptEula": false })).check().unwrap_err();
        assert!(refused.to_string().contains("EULA"));
        for bad in [
            json!({ "version": "1.20.6" }),
            json!({ "version": "26.3 --live-lan" }),
            json!({ "port": 80 }),
            json!({ "viewDistance": 2 }),
        ] {
            assert!(params(bad.clone()).check().is_err(), "{bad}");
        }
    }
}
