//! Tunnels the user may already have. Cairn detects them, never installs them.

use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{net::Ipv4Addr, path::PathBuf, time::Duration};

pub(crate) async fn run(program: &str, args: &[&str]) -> Result<String> {
    let mut command = tokio::process::Command::new(program);
    command.args(args).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(Duration::from_secs(5), command.output())
        .await
        .with_context(|| format!("{program} did not answer"))??;
    ensure!(output.status.success(), "{program} failed");
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[derive(Debug, Default, Serialize)]
pub struct Tool {
    pub installed: bool,
    pub running: bool,
    /// Address on the tool's own network, when it has one.
    pub ip: Option<Ipv4Addr>,
}

pub async fn tailscale() -> Tool {
    let installed: Option<PathBuf> = if cfg!(windows) {
        std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Tailscale").join("tailscale.exe"))
    } else {
        Some("/Applications/Tailscale.app/Contents/MacOS/Tailscale".into())
    };
    let Some(path) = installed.filter(|p| p.is_file()) else { return Tool::default() };
    let ip = match path.to_str() {
        Some(path) => run(path, &["ip", "-4"]).await.ok().and_then(|t| t.lines().next()?.trim().parse().ok()),
        None => None,
    };
    Tool { installed: true, running: ip.is_some(), ip }
}

/// The playit.gg agent runs as the `playitd` service.
pub async fn playit() -> Tool {
    let (installed, running) = if cfg!(windows) {
        match run("sc", &["query", "playitd"]).await {
            // The state number is not localised: 4 means running.
            Ok(text) => (true, text.lines().any(|l| l.contains(": 4 "))),
            Err(_) => (false, false),
        }
    } else {
        let installed = std::path::Path::new("/Applications/playit.app").exists();
        (installed, installed && run("/usr/bin/pgrep", &["-x", "playitd"]).await.is_ok())
    };
    Tool { installed, running, ip: None }
}
