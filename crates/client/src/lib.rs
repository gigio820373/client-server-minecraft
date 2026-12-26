//! Authenticated connection to `cairnd`, shared by the CLI and the desktop app.

use anyhow::{bail, Context, Result};
use cairn_platform::IpcStream;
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

/// Starts the `cairnd` found next to the current executable, unless one is
/// already answering. Returns true if it had to start it.
pub async fn ensure_daemon(client_name: &str) -> Result<bool> {
    if Client::connect(client_name).await.is_ok() {
        return Ok(false);
    }
    let platform = cairn_host::adapter();
    let dirs = platform.dirs()?;
    platform.create_private_dir(&dirs.data)?;
    let daemon = std::env::current_exe()?.with_file_name(format!("cairnd{}", std::env::consts::EXE_SUFFIX));
    let log = dirs.data.join("daemon.log");
    platform.spawn_detached(&daemon, &[], &log)?;
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if Client::connect(client_name).await.is_ok() {
            return Ok(true);
        }
    }
    bail!("cairnd did not start; see {}", log.display())
}
