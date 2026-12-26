//! Test players, to see how a server holds up. They are Mineflayer processes and
//! only ever join a server that nobody outside this computer can reach, because
//! such a server has to accept unverified names.

use crate::{guard, instances::Manager};
use anyhow::{bail, ensure, Context, Result};
use cairn_protocol::shim::Action;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::{Child, Command},
};

const PACKAGE: &str = "mineflayer@4.39.1";
const SCRIPT: &str = include_str!("../bots/bot.js");
const MOST: u8 = 10;
const KEPT: usize = 40;

type Lines = Arc<Mutex<VecDeque<String>>>;

#[derive(Default)]
pub(crate) struct Bots {
    running: HashMap<String, (Child, u8)>,
    logs: HashMap<String, Lines>,
    installing: bool,
    install_error: Option<String>,
}

fn command(program: &str) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

fn follow(stream: impl AsyncRead + Unpin + Send + 'static, lines: Lines) {
    tokio::spawn(async move {
        let mut reader = BufReader::new(stream).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let mut lines = lines.lock().unwrap();
            if lines.len() == KEPT {
                lines.pop_front();
            }
            lines.push_back(line.chars().take(300).collect());
        }
    });
}

/// Mineflayer asks for Node 22 or newer.
fn recent_node(version: &str) -> bool {
    version.trim().trim_start_matches('v').split('.').next().and_then(|m| m.parse::<u32>().ok()) >= Some(22)
}

impl Manager {
    fn bots_dir(&self) -> PathBuf {
        self.dirs.data.join("bots")
    }

    fn bots_installed(&self) -> bool {
        // Written last: a broken install does not count.
        std::fs::read_to_string(self.bots_dir().join("installed")).is_ok_and(|v| v == PACKAGE)
    }

    /// Why bots cannot join this server, if they cannot.
    fn bots_blocker(&self, id: &str) -> Result<Option<&'static str>> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let properties = guard::read(&self.home(id))?.unwrap_or_default();
        let ip = guard::value(&properties, "server-ip").unwrap_or_default();
        Ok(if server.lan || !matches!(ip, "127.0.0.1" | "localhost" | "::1") {
            Some("lan")
        } else if !guard::value(&properties, "online-mode").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
            Some("online")
        } else {
            None
        })
    }

    pub async fn bots_status(&self, id: &str) -> Result<Value> {
        let blocker = self.bots_blocker(id)?;
        let node = command("node").arg("--version").output().await.ok();
        let node = node.is_some_and(|o| recent_node(&String::from_utf8_lossy(&o.stdout)));
        let installed = self.bots_installed();
        let mut bots = self.bots.lock().unwrap();
        if bots.running.get_mut(id).is_some_and(|(child, _)| !matches!(child.try_wait(), Ok(None))) {
            bots.running.remove(id);
        }
        let log: Vec<String> =
            bots.logs.get(id).map(|l| l.lock().unwrap().iter().cloned().collect()).unwrap_or_default();
        Ok(json!({
            "node": node,
            "installed": installed,
            "installing": bots.installing,
            "installError": bots.install_error,
            "blocker": blocker,
            "count": bots.running.get(id).map_or(0, |(_, n)| *n),
            "most": MOST,
            "log": log,
        }))
    }

    /// Downloads the bot library in the background; `bots_status` tells when.
    pub fn bots_install(self: &Arc<Self>) -> Result<()> {
        {
            let mut bots = self.bots.lock().unwrap();
            if bots.installing {
                return Ok(());
            }
            bots.installing = true;
            bots.install_error = None;
        }
        let manager = self.clone();
        tokio::spawn(async move {
            let result = manager.install_library().await;
            let mut bots = manager.bots.lock().unwrap();
            bots.installing = false;
            bots.install_error = result.err().map(|e| format!("{e:#}"));
        });
        Ok(())
    }

    async fn install_library(&self) -> Result<()> {
        let dir = self.bots_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("package.json"), r#"{"name":"cairn-bots","private":true}"#)?;
        let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
        let output = command(npm)
            .args(["install", PACKAGE, "--ignore-scripts", "--no-audit", "--no-fund"])
            .current_dir(&dir)
            .stdin(Stdio::null())
            .output()
            .await
            .context("npm did not start: is Node.js installed?")?;
        if !output.status.success() {
            let text = String::from_utf8_lossy(&output.stderr);
            let tail: Vec<&str> = text.lines().rev().take(5).collect();
            bail!("npm failed: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" / "));
        }
        std::fs::write(dir.join("installed"), PACKAGE)?;
        Ok(())
    }

    /// Accepts unverified names (or stops accepting them) so that bots can join.
    pub async fn set_bot_mode(&self, id: &str, enabled: bool) -> Result<()> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        ensure!(!(enabled && server.lan), "first close the server to the network");
        let home = self.home(id);
        let properties = guard::read_for_edit(&home)?.context("start the server once first")?;
        let mut new = guard::set_value(&properties, "online-mode", if enabled { "false" } else { "true" });
        if enabled {
            new = guard::set_value(&new, "server-ip", "127.0.0.1");
        }
        std::fs::write(home.join("server.properties"), new)?;
        self.audit(id, "online-mode", &enabled.to_string(), &(!enabled).to_string())
    }

    pub async fn bots_start(&self, id: &str, count: u8) -> Result<()> {
        ensure!((1..=MOST).contains(&count), "choose from 1 to {MOST} bots");
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_some(), "start the server first");
        ensure!(self.bots_blocker(id)?.is_none(), "bots only join an offline server closed to the network");
        ensure!(self.bots_installed(), "install the bot library first");
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let script = self.bots_dir().join("bot.js");
        std::fs::write(&script, SCRIPT)?;

        let mut bots = self.bots.lock().unwrap();
        // Dropping a child ends it.
        bots.running.remove(id);
        let mut child = command("node")
            .arg(&script)
            .args([server.port.to_string(), count.to_string(), server.version])
            .current_dir(self.bots_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("node did not start: is Node.js installed?")?;
        let lines = Lines::default();
        follow(child.stdout.take().context("no output")?, lines.clone());
        follow(child.stderr.take().context("no output")?, lines.clone());
        bots.logs.insert(id.to_owned(), lines);
        bots.running.insert(id.to_owned(), (child, count));
        Ok(())
    }

    pub fn bots_stop(&self, id: &str) {
        self.bots.lock().unwrap().running.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_a_recent_node() {
        assert!(recent_node("v22.1.0\n") && recent_node("v24.19.0"));
        assert!(!recent_node("v20.11.0") && !recent_node(""));
    }
}
