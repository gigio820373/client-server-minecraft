//! Minecraft's own management protocol (from 1.21.9): JSON-RPC over WebSocket.
//! Cairn uses it on the loopback address only, with a new secret at every start.

use anyhow::{bail, ensure, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{
    tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, Message},
    WebSocketStream,
};

/// The version that brought the protocol.
pub(crate) const SINCE: &str = "1.21.9";
const TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct Management {
    socket: WebSocketStream<TcpStream>,
    last: u64,
}

impl Management {
    pub(crate) async fn connect(port: u16, secret: &str) -> Result<Self> {
        let open = async {
            let mut request = format!("ws://127.0.0.1:{port}").into_client_request()?;
            request.headers_mut().insert("Authorization", format!("Bearer {secret}").parse()?);
            let stream = TcpStream::connect(("127.0.0.1", port)).await?;
            let limits = WebSocketConfig {
                max_message_size: Some(4 * 1024 * 1024),
                max_frame_size: Some(4 * 1024 * 1024),
                ..Default::default()
            };
            let (socket, _) =
                tokio_tungstenite::client_async_with_config(request, stream, Some(limits)).await?;
            anyhow::Ok(Self { socket, last: 0 })
        };
        tokio::time::timeout(TIMEOUT, open)
            .await
            .context("il server non risponde")?
            .context("collegamento al server non riuscito")
    }

    /// One request and its answer; notifications in between are skipped.
    pub(crate) async fn call(&mut self, method: &str, params: Option<Value>) -> Result<Value> {
        self.last += 1;
        let id = self.last;
        let mut request = json!({ "jsonrpc": "2.0", "id": id, "method": format!("minecraft:{method}") });
        if let Some(value) = params {
            request["params"] = json!([value]);
        }
        let exchange = async {
            self.socket.send(Message::Text(request.to_string())).await?;
            loop {
                let message = self.socket.next().await.context("il server ha chiuso il collegamento")??;
                let Message::Text(text) = message else { continue };
                let mut answer: Value = serde_json::from_str(&text).context("risposta non valida")?;
                if answer["id"] != id {
                    continue;
                }
                // Some versions wrap an error in the result.
                for error in [&answer["error"], &answer["result"]["error"]] {
                    if !error.is_null() {
                        let detail = error["data"].as_str().or(error["message"].as_str());
                        bail!("il server ha rifiutato: {}", detail.unwrap_or("motivo sconosciuto"));
                    }
                }
                ensure!(answer.get("result").is_some(), "risposta non valida");
                return Ok(answer["result"].take());
            }
        };
        tokio::time::timeout(TIMEOUT, exchange).await.context("il server non risponde")?
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};

    type Settings = Arc<Mutex<HashMap<String, Value>>>;

    fn answer(settings: &Settings, request: &Value) -> Value {
        let path = request["method"].as_str().unwrap().trim_start_matches("minecraft:serversettings/");
        let mut settings = settings.lock().unwrap();
        let result = match path.strip_suffix("/set") {
            Some(key) if settings.contains_key(key) => {
                settings.insert(key.to_owned(), request["params"][0].clone());
                request["params"][0].clone()
            }
            None if settings.contains_key(path) => settings[path].clone(),
            _ => json!({ "error": { "code": -32601, "message": "Method not found" } }),
        };
        json!({ "jsonrpc": "2.0", "id": request["id"], "result": result })
    }

    /// A server that keeps settings by path, as the documentation describes.
    pub(crate) async fn fake(secret: &'static str) -> (u16, Settings) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let settings: Settings =
            Arc::new(Mutex::new([("motd".into(), json!("Ciao")), ("max_players".into(), json!(20))].into()));
        let shared = settings.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                #[allow(clippy::result_large_err)]
                let check = |request: &Request, response: Response| {
                    let sent = request.headers().get("Authorization").and_then(|v| v.to_str().ok());
                    if sent == Some(&format!("Bearer {secret}")) {
                        Ok(response)
                    } else {
                        Err(ErrorResponse::new(None))
                    }
                };
                let Ok(mut socket) = tokio_tungstenite::accept_hdr_async(stream, check).await else {
                    continue;
                };
                let settings = shared.clone();
                tokio::spawn(async move {
                    while let Some(Ok(Message::Text(text))) = socket.next().await {
                        let note =
                            json!({ "jsonrpc": "2.0", "method": "minecraft:notification/server/status" });
                        socket.send(Message::Text(note.to_string())).await.unwrap();
                        let answer = answer(&settings, &serde_json::from_str(&text).unwrap());
                        socket.send(Message::Text(answer.to_string())).await.unwrap();
                    }
                });
            }
        });
        (port, settings)
    }

    #[tokio::test]
    async fn reads_writes_and_reports_refusals() {
        let (port, settings) = fake("segreto").await;
        assert!(Management::connect(port, "altro").await.is_err());
        let mut server = Management::connect(port, "segreto").await.unwrap();
        assert_eq!(server.call("serversettings/motd", None).await.unwrap(), "Ciao");
        assert_eq!(server.call("serversettings/max_players/set", Some(json!(5))).await.unwrap(), 5);
        assert_eq!(settings.lock().unwrap()["max_players"], 5);
        let refused = server.call("serversettings/altro", None).await.unwrap_err();
        assert!(refused.to_string().contains("Method not found"));
    }
}
