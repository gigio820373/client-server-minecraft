//! Remote control from a phone on the same network: status, log, start, stop,
//! and new worlds from the map. A phone can add a world to the library; it can
//! never replace, move or delete one.
//!
//! Off until the user turns it on. Every message is sealed with AES-256-GCM
//! under a key made from the code shown on this computer: without the code
//! nothing can be read, forged or replayed. A new code shuts everyone out.

use crate::instances::Manager;
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit,
};
use anyhow::{ensure, Context, Result};
use cairn_core::InstanceState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::IpAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::JoinHandle,
};

pub const PORT: u16 = 25580;
const FILE: &str = "link.json";
/// How far the two clocks may be apart, and how long a request is remembered.
const WINDOW_MS: u64 = 300_000;
const MAX_BODY: usize = 4096;
/// No 0/O or 1/I: the code is typed by hand.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Config {
    enabled: bool,
    code: String,
}

#[derive(Default)]
pub struct Link {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    listener: Option<JoinHandle<()>>,
    error: Option<String>,
    seen: HashMap<String, u64>,
}

#[derive(Deserialize)]
struct Request {
    t: u64,
    n: String,
    a: String,
    #[serde(default)]
    id: String,
    /// What "map" and "places" need besides.
    #[serde(default)]
    m: Value,
}

/// A world asked for from a phone: a square around a place, and a profile.
#[derive(Deserialize)]
struct PhoneMap {
    name: String,
    /// latitude, longitude
    center: [f64; 2],
    /// Kilometres on each side.
    side: f64,
    #[serde(default)]
    profile: String,
}

/// More than this is for whoever sits at the computer that does the work.
const PHONE_KM: f64 = 5.0;

/// The request as the generator wants it. Only a new world, in the library.
fn map_request(asked: &PhoneMap, profiles: &[Value]) -> Result<Value> {
    ensure!((0.1..=PHONE_KM).contains(&asked.side), "dal telefono il lato va da 0,1 a {PHONE_KM} km");
    let [lat, lon] = asked.center;
    ensure!(lat.abs() <= 79.0 && lon.abs() <= 179.0, "coordinate non valide");
    let settings = if asked.profile.is_empty() {
        json!({})
    } else {
        let known = profiles.iter().find(|p| p["name"] == asked.profile.as_str());
        known.context("questo profilo non c'è più")?["settings"].clone()
    };
    let up = asked.side / 2.0 / 111.32;
    let across = up / lat.to_radians().cos();
    Ok(json!({
        "name": asked.name,
        "area": [lat - up, lon - across, lat + up, lon + across],
        "settings": settings,
    }))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn new_code() -> Result<String> {
    let mut random = [0u8; 16];
    getrandom::getrandom(&mut random).map_err(|e| anyhow::anyhow!("no system randomness: {e}"))?;
    let letters: Vec<char> = random.iter().map(|b| ALPHABET[usize::from(b % 32)] as char).collect();
    Ok(letters.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-"))
}

fn cipher(code: &str) -> Aes256Gcm {
    let plain: String =
        code.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase();
    let key = Sha256::digest(format!("cairn-link-1:{plain}"));
    Aes256Gcm::new(&key)
}

fn open(code: &str, aad: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    let (iv, text) = sealed.split_at_checked(12)?;
    cipher(code).decrypt(iv.into(), Payload { msg: text, aad: aad.as_bytes() }).ok()
}

fn seal(code: &str, aad: &str, plain: &[u8]) -> Result<Vec<u8>> {
    let mut iv = [0u8; 12];
    getrandom::getrandom(&mut iv).map_err(|e| anyhow::anyhow!("no system randomness: {e}"))?;
    let text = cipher(code)
        .encrypt(&iv.into(), Payload { msg: plain, aad: aad.as_bytes() })
        .map_err(|_| anyhow::anyhow!("encryption failed"))?;
    Ok([&iv[..], &text].concat())
}

/// Home networks and private tunnels only, even if a router forwards the port.
fn nearby(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

impl Manager {
    fn link_path(&self) -> PathBuf {
        self.dirs.data.join(FILE)
    }

    fn link_config(&self) -> Config {
        std::fs::read(self.link_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn link_save(&self, config: &Config) -> Result<()> {
        self.platform.write_private(&self.link_path(), &serde_json::to_vec(config)?)?;
        Ok(())
    }

    pub async fn link_status(&self) -> Result<Value> {
        let config = self.link_config();
        let ip = cairn_network::lan().await.ok().map(|l| l.local_ip.to_string());
        Ok(json!({
            "enabled": config.enabled,
            "code": if config.enabled { config.code } else { String::new() },
            "address": ip,
            "error": self.link.state.lock().unwrap().error,
        }))
    }

    pub async fn link_set(self: &Arc<Self>, enabled: bool) -> Result<Value> {
        let mut config = self.link_config();
        config.enabled = enabled;
        if config.code.is_empty() {
            config.code = new_code()?;
        }
        self.link_save(&config)?;
        self.link_start().await;
        self.link_status().await
    }

    pub async fn link_new_code(&self) -> Result<Value> {
        let mut config = self.link_config();
        config.code = new_code()?;
        self.link_save(&config)?;
        self.link_status().await
    }

    /// Listens, or stops listening, according to the saved choice.
    pub async fn link_start(self: &Arc<Self>) {
        let old = self.link.state.lock().unwrap().listener.take();
        if let Some(old) = old {
            old.abort();
            let _ = old.await;
        }
        let mut error = None;
        let mut task = None;
        if self.link_config().enabled {
            // For tests: another port, and only for programs on this computer.
            let private = std::env::var("CAIRN_LINK_PORT").ok().and_then(|p| p.parse().ok());
            let address = private.map_or(("0.0.0.0", PORT), |port: u16| ("127.0.0.1", port));
            match TcpListener::bind(address).await {
                Ok(listener) => task = Some(tokio::spawn(self.clone().link_accept(listener))),
                Err(e) => error = Some(format!("la porta {} non è disponibile: {e}", address.1)),
            }
        }
        let mut state = self.link.state.lock().unwrap();
        state.listener = task;
        state.error = error;
    }

    async fn link_accept(self: Arc<Self>, listener: TcpListener) {
        let slots = Arc::new(Semaphore::new(8));
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            };
            if !nearby(peer.ip()) {
                continue;
            }
            let Ok(slot) = slots.clone().try_acquire_owned() else { continue };
            let manager = self.clone();
            tokio::spawn(async move {
                let _slot = slot;
                let _ = tokio::time::timeout(Duration::from_secs(20), manager.link_serve(stream)).await;
            });
        }
    }

    async fn link_serve(self: Arc<Self>, mut stream: TcpStream) -> Result<()> {
        let body = read_request(&mut stream).await?;
        let code = self.link_config().code;
        let request = open(&code, "cairn-req", &body)
            .and_then(|plain| serde_json::from_slice::<Request>(&plain).ok())
            .filter(|r| r.n.len() == 32 && r.n.bytes().all(|b| b.is_ascii_hexdigit()));
        let Some(request) = request else {
            stream
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await?;
            return Ok(());
        };
        let fresh = {
            let mut state = self.link.state.lock().unwrap();
            let now = now_ms();
            state.seen.retain(|_, t| now.abs_diff(*t) <= WINDOW_MS);
            now.abs_diff(request.t) <= WINDOW_MS && state.seen.insert(request.n.clone(), request.t).is_none()
        };
        let reply = if fresh {
            self.link_obey(&request)
                .await
                .unwrap_or_else(|e| json!({ "ok": false, "error": format!("{e:#}") }))
        } else {
            json!({ "ok": false, "error": "richiesta scaduta: controlla l'ora dei due dispositivi" })
        };
        let sealed = seal(&code, &format!("cairn-res:{}", request.n), &serde_json::to_vec(&reply)?)?;
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            sealed.len()
        );
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(&sealed).await?;
        stream.shutdown().await?;
        Ok(())
    }

    async fn link_obey(self: &Arc<Self>, request: &Request) -> Result<Value> {
        let servers: Vec<_> = self.list().await?.into_iter().filter(|s| s.spec.server.is_some()).collect();
        if request.a == "list" {
            let mut views = Vec::new();
            for s in &servers {
                let info = s.spec.server.as_ref().context("not a server")?;
                let players = self.metrics(&s.spec.id)?["players"].as_array().map_or(0, Vec::len);
                views.push(json!({
                    "id": s.spec.id, "name": s.spec.name, "type": info.provider, "version": info.version,
                    "state": match s.state {
                        InstanceState::Stopped => "stopped",
                        InstanceState::Running => "running",
                        InstanceState::Stopping => "stopping",
                        InstanceState::Crashed => "crashed",
                    },
                    "players": if s.state == InstanceState::Running { players } else { 0 },
                }));
            }
            // Older phones ignore `maps`; newer ones offer them only if it is there.
            return Ok(json!({ "ok": true, "servers": views, "maps": true }));
        }
        match request.a.as_str() {
            "places" => {
                let places = self.map_search(request.m["words"].as_str().unwrap_or_default()).await?;
                return Ok(json!({ "ok": true, "places": places }));
            }
            "profiles" => {
                let names: Vec<Value> = self.map_profiles().iter().map(|p| p["name"].clone()).collect();
                return Ok(json!({ "ok": true, "profiles": names }));
            }
            "map" => {
                let asked: PhoneMap =
                    serde_json::from_value(request.m.clone()).context("richiesta non valida")?;
                let map = serde_json::from_value(map_request(&asked, &self.map_profiles())?)?;
                return Ok(json!({ "ok": true, "job": self.map_job(map).await? }));
            }
            "jobs" => {
                let short = |j: cairn_protocol::rpc::Job| {
                    json!({ "id": j.job_id, "title": j.title, "state": j.state, "stage": j.stage, "done": j.done,
                        "total": j.total, "error": j.error, "canCancel": j.can_cancel })
                };
                let jobs: Vec<Value> = self.jobs.list().into_iter().take(10).map(short).collect();
                return Ok(json!({ "ok": true, "jobs": jobs }));
            }
            "cancel" => {
                // Only new maps: nothing that copies, restores or changes a server.
                let job = self.jobs.get(request.id.parse().context("lavoro non trovato")?)?;
                ensure!(job.title.starts_with(crate::arnis::JOB_TITLE), "da qui si annullano solo le mappe");
                self.cancel_job(job.job_id)?;
                return Ok(json!({ "ok": true }));
            }
            _ => {}
        }
        let server = servers.iter().find(|s| s.spec.id == request.id).context("server non trovato")?;
        let id = &server.spec.id;
        match request.a.as_str() {
            "log" => Ok(json!({ "ok": true, "lines": tail(&self.log_path(id)).await? })),
            "start" => {
                self.start(id).await?;
                self.audit(id, "avvio dal telecomando", "", "")?;
                Ok(json!({ "ok": true }))
            }
            "stop" => {
                ensure!(server.state == InstanceState::Running, "non è acceso");
                self.stop(id).await?;
                self.audit(id, "arresto dal telecomando", "", "")?;
                Ok(json!({ "ok": true }))
            }
            _ => anyhow::bail!("comando non permesso"),
        }
    }
}

/// Just enough HTTP for one small POST.
async fn read_request(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let read = stream.read(&mut chunk).await?;
        ensure!(read > 0, "connessione chiusa");
        data.extend_from_slice(&chunk[..read]);
        ensure!(data.len() <= 3 * MAX_BODY, "richiesta troppo grande");
        let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = std::str::from_utf8(&data[..end])?.to_ascii_lowercase();
        ensure!(head.starts_with("post /cairn "), "richiesta sconosciuta");
        let length: usize = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .context("manca la lunghezza")?
            .trim()
            .parse()?;
        ensure!(length <= MAX_BODY, "richiesta troppo grande");
        if data.len() >= end + 4 + length {
            return Ok(data[end + 4..end + 4 + length].to_vec());
        }
    }
}

/// The last lines of the console.
async fn tail(path: &std::path::Path) -> Result<Vec<String>> {
    let Ok(mut file) = tokio::fs::File::open(path).await else { return Ok(Vec::new()) };
    let length = file.metadata().await?.len();
    file.seek(std::io::SeekFrom::Start(length.saturating_sub(16 * 1024))).await?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).await?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(60)..].iter().map(|l| l.chars().take(300).collect()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_asks_for_a_new_world_and_nothing_else() {
        let profiles = [json!({ "name": "Inverno", "settings": { "winter": true } })];
        let ask = |side: f64, profile: &str| {
            let asked = json!({ "name": "Casa", "center": [44.49, 11.34], "side": side, "profile": profile,
                "instanceId": "a", "overwrite": true, "worldId": "b" });
            map_request(&serde_json::from_value(asked).unwrap(), &profiles)
        };
        let map = ask(1.0, "Inverno").unwrap();
        assert_eq!(map["settings"], json!({ "winter": true }));
        let keys: Vec<_> = map.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["area", "name", "settings"]);
        let area: Vec<f64> = map["area"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!(((area[2] - area[0]) * 111.32 - 1.0).abs() < 1e-6);
        assert!(((area[3] - area[1]) * 111.32 * 44.49f64.to_radians().cos() - 1.0).abs() < 1e-6);
        assert!(serde_json::from_value::<crate::arnis::MapRequest>(map).is_ok());
        assert!(ask(6.0, "").is_err() && ask(1.0, "altro").is_err());
    }

    /// The same vector is checked by the Android and iOS clients.
    #[test]
    fn opens_what_the_phones_seal() {
        let code = "ABCD-EFGH-JKLM-NPQR";
        let hex = "0707070707070707070707071e97d2d0a4aebef4f5dc8475656f66009d394084";
        let sealed: Vec<u8> =
            (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        assert_eq!(open("abcdefghjklmnpqr", "cairn-req", &sealed).as_deref(), Some(&b"ciao"[..]));
        assert!(open(code, "cairn-res:x", &sealed).is_none());
        assert!(open("ABCD-EFGH-JKLM-NPQS", "cairn-req", &sealed).is_none());
        assert!(open(code, "cairn-req", &seal(code, "cairn-req", b"x").unwrap()).is_some());
    }

    #[test]
    fn only_neighbours_get_in() {
        for ip in ["192.168.1.5", "10.0.0.2", "100.100.1.1", "::1", "::ffff:192.168.0.9"] {
            assert!(nearby(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "100.200.0.1", "2001:db8::1"] {
            assert!(!nearby(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn codes_are_long_and_readable() {
        let code = new_code().unwrap();
        assert_eq!(code.len(), 19);
        assert!(!code.contains(['0', '1', 'O', 'I']));
        assert_ne!(code, new_code().unwrap());
    }
}
