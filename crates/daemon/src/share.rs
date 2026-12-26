//! "Play with friends": where the server can be reached from, and the two
//! things that change it (listening beyond loopback, a router port).

use crate::{instances::Manager, servers::bind_ip};
use anyhow::{ensure, Context, Result};
use cairn_core::ServerInfo;
use cairn_protocol::shim::Action;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Kept next to the instance.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Share {
    /// Tunnel address the user pasted, to show and copy again.
    address: Option<String>,
    /// Router port this daemon opened and must close.
    open_port: Option<u16>,
}

/// Replaces `server-ip`, leaving every other line as the user has it.
fn with_server_ip(properties: &str, ip: &str) -> String {
    let mut lines: Vec<String> =
        properties.lines().filter(|l| !l.trim_start().starts_with("server-ip=")).map(str::to_owned).collect();
    lines.push(format!("server-ip={ip}"));
    lines.join("\n") + "\n"
}

/// A public `host` or `host:port`: safe to display, and not a code or a home
/// address pasted by mistake.
fn valid_address(address: &str) -> bool {
    let host = address.split(':').next().unwrap_or_default().to_ascii_lowercase();
    address.len() <= 260
        && address.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
        && host.contains('.')
        && !host.starts_with("127.")
        && !host.starts_with("192.168.")
}

impl Manager {
    fn server_of(&self, id: &str) -> Result<ServerInfo> {
        self.spec(id)?.server.context("this instance is not a Minecraft server")
    }

    fn share_path(&self, id: &str) -> PathBuf {
        self.home(id).join("share.json")
    }

    fn share(&self, id: &str) -> Share {
        std::fs::read(self.share_path(id))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_share(&self, id: &str, share: &Share) -> Result<()> {
        std::fs::write(self.share_path(id), serde_json::to_vec(share)?)?;
        Ok(())
    }

    /// Local facts only: nothing leaves this computer's network.
    pub async fn share_status(&self, id: &str) -> Result<Value> {
        let server = self.server_of(id)?;
        let share = self.share(id);
        let (lan, tailscale, playit) =
            tokio::join!(cairn_network::lan(), cairn_network::tailscale(), cairn_network::playit());
        Ok(json!({
            "port": server.port,
            "lan": server.lan,
            "crossplay": self.crossplay_status(id, &server),
            "network": lan.ok(),
            "tailscale": tailscale,
            "playit": playit,
            "plugin": self.playit_status(id, &server).await,
            "address": share.address,
            "routerPortOpen": share.open_port,
            "os": self.platform.host_info()?.os,
        }))
    }

    pub async fn set_network(&self, id: &str, lan: bool) -> Result<()> {
        let mut server = self.server_of(id)?;
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        let path = self.home(id).join("server.properties");
        let properties = std::fs::read_to_string(&path).context("reading server.properties")?;
        if lan {
            crate::guard::ensure_safe_to_expose(&self.home(id), true)?;
        }
        std::fs::write(&path, with_server_ip(&properties, bind_ip(lan)))?;
        let before = std::mem::replace(&mut server.lan, lan);
        self.store.lock().unwrap().set_server(id, &server)?;
        self.audit(id, "lan", &before.to_string(), &lan.to_string())
    }

    pub async fn check_router(&self, id: &str, ask_public_ip: bool) -> Result<Value> {
        self.server_of(id)?;
        let router = cairn_network::router_external_ip().await;
        let public = if ask_public_ip { Some(cairn_network::public_ip().await) } else { None };
        let public = public.and_then(Result::ok);
        let router_ip = router.as_ref().ok().copied();
        Ok(json!({
            "upnp": router.is_ok(),
            "upnpError": router.err().map(|e| format!("{e:#}")),
            "routerIp": router_ip,
            "publicIp": public,
            "reachability": cairn_network::reachability(router_ip, public),
        }))
    }

    /// Exposes the server to the Internet: only ever on an explicit request.
    pub async fn open_router(&self, id: &str) -> Result<()> {
        let server = self.server_of(id)?;
        ensure!(server.lan, "open the server to the local network first");
        crate::guard::ensure_safe_to_expose(&self.home(id), true)?;
        ensure!(self.ask(id, Action::Status).await.is_some(), "start the server first");
        let lan = cairn_network::lan().await?;
        cairn_network::open_port(lan.local_ip, server.port).await?;
        let mut share = self.share(id);
        share.open_port = Some(server.port);
        self.save_share(id, &share)
    }

    pub async fn close_router(&self, id: &str) -> Result<()> {
        self.server_of(id)?;
        let mut share = self.share(id);
        if let Some(port) = share.open_port.take() {
            cairn_network::close_port(port).await?;
            self.save_share(id, &share)?;
        }
        Ok(())
    }

    /// Best effort, in the background: the lease expires anyway.
    pub(crate) fn release_port(&self, id: &str) {
        let mut share = self.share(id);
        let Some(port) = share.open_port.take() else { return };
        let _ = self.save_share(id, &share);
        tokio::spawn(async move {
            if let Err(e) = cairn_network::close_port(port).await {
                eprintln!("router port {port} left open until its lease expires: {e:#}");
            }
        });
    }

    pub fn save_address(&self, id: &str, address: &str) -> Result<()> {
        self.server_of(id)?;
        let address = address.trim();
        ensure!(
            address.is_empty() || valid_address(address),
            "that does not look like a public server address"
        );
        let mut share = self.share(id);
        share.address = (!address.is_empty()).then(|| address.to_owned());
        self.save_share(id, &share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_only_the_bind_address() {
        let before = "#comment\nmotd=Ciao\nserver-ip=127.0.0.1\nserver-port=25565\n";
        assert_eq!(with_server_ip(before, ""), "#comment\nmotd=Ciao\nserver-port=25565\nserver-ip=\n");
        assert!(with_server_ip("", "127.0.0.1").ends_with("server-ip=127.0.0.1\n"));
    }

    #[test]
    fn addresses_are_plain_hosts() {
        assert!(valid_address("abc-def.gl.joinmc.link") && valid_address("93.1.2.3:25565"));
        assert!(!valid_address("<script>") && !valid_address("a b"));
        assert!(!valid_address("0123456789abcdef0123456789abcdef"));
        assert!(!valid_address("localhost:25565") && !valid_address("192.168.1.5:25565"));
    }
}
