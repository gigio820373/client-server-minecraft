//! Authenticated connection to `cairnd`, shared by the CLI and the desktop app.

use anyhow::{bail, Context, Result};
use cairn_platform::{rotate_log, AppDirs, IpcStream};
use cairn_protocol::rpc::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio_tungstenite::{tungstenite::Message, WebSocketStream};

pub struct Client {
    socket: WebSocketStream<Box<dyn IpcStream>>,
    next_id: u64,
}

impl Client {
    pub async fn connect(client_name: &str) -> Result<Self> {
        let platform = cairn_host::adapter();
        let dirs = platform.dirs()?;
        let endpoint = platform.endpoint(&dirs, ENDPOINT_NAME)?;
        let stream = platform.connect(&endpoint).await.context("cairnd is not running")?;
        let token = std::fs::read_to_string(dirs.run().join(TOKEN_FILE))?;
        let (socket, _) = tokio_tungstenite::client_async("ws://localhost/", stream).await?;
        let mut client = Self { socket, next_id: 0 };
        let hello = HelloParams { protocol: PROTOCOL_VERSION, token, client: client_name.into() };
        client.call("session.hello", serde_json::to_value(hello)?).await?;
        Ok(client)
    }

    async fn message(&mut self) -> Result<Value> {
        loop {
            match self.socket.next().await.context("cairnd closed the connection")?? {
                Message::Text(text) => return Ok(serde_json::from_str(&text)?),
                Message::Close(_) => bail!("cairnd closed the connection"),
                _ => {}
            }
        }
    }

    /// Events that arrive while waiting for the answer are dropped: use a
    /// separate connection to listen.
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next_id += 1;
        let request = Request::new(self.next_id, method, params);
        self.socket.send(Message::Text(serde_json::to_string(&request)?)).await?;
        loop {
            let mut message = self.message().await?;
            if message["id"] != json!(self.next_id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                bail!("{}", error["message"].as_str().unwrap_or("unknown error"));
            }
            return Ok(message["result"].take());
        }
    }

    pub async fn subscribe(&mut self, topics: &[&str]) -> Result<()> {
        self.call("events.subscribe", json!({ "topics": topics })).await.map(drop)
    }

    pub async fn next_event(&mut self) -> Result<Event> {
        loop {
            let mut message = self.message().await?;
            if message["method"] == "event" {
                return Ok(serde_json::from_value(message["params"].take())?);
            }
        }
    }
}

const DAEMON_LOG_LIMIT: u64 = 2 * 1024 * 1024;

/// "0.10.0" is newer than "0.9.1".
fn is_older(running: &str, ours: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u64>> {
        v.split(['-', '+']).next()?.split('.').map(|n| n.parse().ok()).collect()
    };
    matches!((parts(running), parts(ours)), (Some(a), Some(b)) if a < b)
}

/// After an update the engine of the previous version may still be running. The
/// servers belong to their supervisors, so replacing it does not touch them.
/// Returns true once it is gone.
async fn retire_older(mut client: Client, client_name: &str, data: &AppDirs) -> Result<bool> {
    let info = client.call("system.info", Value::Null).await?;
    if !is_older(info["version"].as_str().unwrap_or_default(), env!("CARGO_PKG_VERSION")) {
        return Ok(false);
    }
    client.call("system.shutdown", json!({ "detach": true })).await?;
    drop(client);
    // It finishes a backup or a restore first.
    for _ in 0..600 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let gone = Client::connect(client_name).await.is_err();
        let free = std::fs::File::options().write(true).open(data.run().join("daemon.lock"));
        if gone && free.is_ok_and(|lock| lock.try_lock().is_ok()) {
            return Ok(true);
        }
    }
    bail!("il motore della versione precedente sta ancora lavorando: riprova tra qualche minuto")
}

/// Starts the `cairnd` found next to the current executable, unless one that is
/// not older is already answering. Returns true if it had to start it.
pub async fn ensure_daemon(client_name: &str) -> Result<bool> {
    let platform = cairn_host::adapter();
    let dirs = platform.dirs()?;
    if let Ok(client) = Client::connect(client_name).await {
        if !retire_older(client, client_name, &dirs).await? {
            return Ok(false);
        }
    }
    platform
        .create_private_dir(&dirs.data)
        .with_context(|| format!("Cairn non può usare la cartella dei dati {}", dirs.data.display()))?;
    let daemon = std::env::current_exe()?.with_file_name(format!("cairnd{}", std::env::consts::EXE_SUFFIX));
    let log = dirs.data.join("daemon.log");
    let _ = rotate_log(&log, DAEMON_LOG_LIMIT);
    platform.spawn_detached(&daemon, &[], &log)?;
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if Client::connect(client_name).await.is_ok() {
            return Ok(true);
        }
    }
    bail!("cairnd did not start; see {}", log.display())
}

#[cfg(test)]
mod tests {
    use super::is_older;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_older("0.6.0", "0.6.1") && is_older("0.9.1", "0.10.0") && is_older("0.6.0-beta", "0.7.0"));
        assert!(!is_older("0.6.0", "0.6.0") && !is_older("0.7.0", "0.6.9") && !is_older("", "0.6.0"));
    }
}
