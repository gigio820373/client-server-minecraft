//! Commanding Cairn from Telegram and Discord.
//!
//! Both connections go out from this computer (long polling, gateway socket),
//! so no port is opened. Only private messages from accounts that typed a
//! pairing code are obeyed. Tokens stay in a private file and are never sent
//! back to the interface or written to logs.

use crate::instances::{random_hex, Manager};
use anyhow::{bail, ensure, Context, Result};
use cairn_core::InstanceState;
use cairn_protocol::rpc::{InstanceView, Service};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{task::JoinHandle, time::Instant};
use tokio_tungstenite::tungstenite::Message;

const FILE: &str = "remote.json";
const CODE_LIFE: Duration = Duration::from_secs(600);
const GUESSES: u32 = 5;
/// Orders written while the computer was off are not carried out later.
const STALE_SECS: u64 = 120;
const AGENT: &str = "DiscordBot (https://github.com/cairn, 0.4)";

const HELP: &str = "Comandi di Cairn:
server - elenco dei server
usa NOME - scegli il server
stato - come va
giocatori - chi c'è
avvia / ferma - accendi o spegni
backup - salva una copia
di TESTO - scrivi in chat ai giocatori
whitelist aggiungi NOME / whitelist togli NOME
bot GIOCATORE ORDINE - comanda il suo aiutante (segui, orto, legna, miniera, torna...)
aiuto - questo elenco";

#[derive(Serialize, Deserialize, Clone)]
struct Person {
    id: String,
    name: String,
    /// Where to write to this person.
    chat: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Account {
    token: String,
    /// The bot's own user name.
    name: String,
    /// Discord application id, for the invitation link.
    #[serde(default)]
    app: String,
    #[serde(default)]
    people: Vec<Person>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Config {
    telegram: Option<Account>,
    discord: Option<Account>,
    /// Free console commands: off unless asked for.
    console: bool,
    /// Messages when a server starts, stops or crashes.
    notices: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { telegram: None, discord: None, console: false, notices: true }
    }
}

impl Config {
    fn account(&mut self, service: Service) -> &mut Option<Account> {
        match service {
            Service::Telegram => &mut self.telegram,
            Service::Discord => &mut self.discord,
        }
    }
}

struct Pairing {
    code: String,
    until: Instant,
    wrong: u32,
}

#[derive(Default)]
struct State {
    listeners: HashMap<Service, JoinHandle<()>>,
    online: HashMap<Service, bool>,
    error: HashMap<Service, String>,
    pairing: HashMap<Service, Pairing>,
    /// The server each person chose with `usa`.
    chosen: HashMap<(Service, String), String>,
}

#[derive(Default)]
pub struct Hub {
    state: Mutex<State>,
    /// Serialises read-change-write of the file.
    file: Mutex<()>,
}

/// One private message received by a bot.
struct Incoming {
    person: String,
    name: String,
    chat: String,
    text: String,
}

/// Real addresses, unless a test points at a fake service on this computer.
fn base(variable: &str, real: &str) -> String {
    std::env::var(variable)
        .ok()
        .filter(|url| url.starts_with("http://127.0.0.1:") || url.starts_with("ws://127.0.0.1:"))
        .unwrap_or_else(|| real.to_owned())
}

fn web() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(AGENT).timeout(Duration::from_secs(70)).build()?)
}

/// Telegram puts the token in the address: errors must never carry it.
async fn telegram(web: &reqwest::Client, token: &str, method: &str, body: Value) -> Result<Value> {
    let url = format!("{}/bot{token}/{method}", base("CAIRN_TELEGRAM_API", "https://api.telegram.org"));
    let reply = web.post(url).json(&body).send().await.map_err(|e| e.without_url())?;
    let status = reply.status();
    ensure!(status.as_u16() != 401 && status.as_u16() != 404, "il token di Telegram non è valido");
    let reply: Value = reply.json().await.map_err(|e| e.without_url())?;
    ensure!(
        reply["ok"].as_bool() == Some(true),
        "Telegram: {}",
        reply["description"].as_str().unwrap_or("richiesta rifiutata")
    );
    Ok(reply["result"].clone())
}

async fn discord(web: &reqwest::Client, token: &str, path: &str, body: Option<Value>) -> Result<Value> {
    let url = format!("{}{path}", base("CAIRN_DISCORD_API", "https://discord.com/api/v10"));
    let request = match body {
        Some(body) => web.post(url).json(&body),
        None => web.get(url),
    };
    let reply = request.header("Authorization", format!("Bot {token}")).send().await?;
    let status = reply.status();
    ensure!(status.as_u16() != 401, "il token di Discord non è valido");
    ensure!(status.is_success(), "Discord ha risposto {status}");
    Ok(reply.json().await?)
}

/// Both services limit the length of one message.
fn clip(text: &str) -> String {
    if text.chars().count() <= 1900 {
        return text.to_owned();
    }
    text.chars().take(1900).collect::<String>() + "…"
}

async fn deliver(web: &reqwest::Client, service: Service, token: &str, chat: &str, text: &str) -> Result<()> {
    match service {
        Service::Telegram => {
            let keys = json!([["server", "stato", "giocatori"], ["avvia", "ferma", "backup"], ["aiuto"]]);
            telegram(
                web,
                token,
                "sendMessage",
                json!({
                    "chat_id": chat,
                    "text": clip(text),
                    "reply_markup": { "keyboard": keys, "resize_keyboard": true },
                }),
            )
            .await?;
        }
        Service::Discord => {
            discord(
                web,
                token,
                &format!("/channels/{chat}/messages"),
                // Never ping anyone.
                Some(json!({ "content": clip(text), "allowed_mentions": { "parse": [] } })),
            )
            .await?;
        }
    }
    Ok(())
}

/// A Minecraft name, so that nothing else reaches the console.
fn player_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 17
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b))
}

fn state_word(state: InstanceState) -> &'static str {
    match state {
        InstanceState::Stopped => "spento",
        InstanceState::Running => "acceso",
        InstanceState::Stopping => "si sta spegnendo",
        InstanceState::Crashed => "bloccato da un errore",
    }
}

/// `/avvia@MioBot Sopravvivenza` and `avvia Sopravvivenza` are the same order.
fn split(text: &str) -> (String, String) {
    let text = text.trim().replace(['\n', '\r'], " ");
    let (word, rest) = text.split_once(' ').unwrap_or((text.as_str(), ""));
    let word = word.trim_start_matches('/').split('@').next().unwrap_or("");
    (word.to_lowercase(), rest.trim().to_owned())
}

/// By exact name first, then by a beginning that only one server has.
fn find<'a>(servers: &'a [InstanceView], name: &str) -> Option<&'a InstanceView> {
    let wanted = name.to_lowercase();
    if let Some(server) = servers.iter().find(|s| s.spec.name.to_lowercase() == wanted) {
        return Some(server);
    }
    let mut starting = servers.iter().filter(|s| s.spec.name.to_lowercase().starts_with(&wanted));
    match (starting.next(), starting.next()) {
        (Some(server), None) => Some(server),
        _ => None,
    }
}

impl Manager {
    fn remote_path(&self) -> PathBuf {
        self.dirs.data.join(FILE)
    }

    fn remote_config(&self) -> Config {
        std::fs::read(self.remote_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn change_remote<T>(&self, change: impl FnOnce(&mut Config) -> T) -> Result<T> {
        let _file = self.remote.file.lock().unwrap();
        let mut config = self.remote_config();
        let result = change(&mut config);
        self.platform.write_private(&self.remote_path(), &serde_json::to_vec_pretty(&config)?)?;
        Ok(result)
    }

    /// What the interface may know: never the tokens.
    pub fn remote_status(&self) -> Value {
        let mut config = self.remote_config();
        let state = self.remote.state.lock().unwrap();
        let mut view = |service: Service| match config.account(service) {
            None => json!({ "configured": false }),
            Some(account) => json!({
                "configured": true,
                "name": account.name,
                "online": state.online.get(&service).copied().unwrap_or(false),
                "error": state.error.get(&service),
                "people": account.people.iter()
                    .map(|p| json!({ "id": p.id, "name": p.name })).collect::<Vec<_>>(),
            }),
        };
        let (telegram, discord) = (view(Service::Telegram), view(Service::Discord));
        json!({ "telegram": telegram, "discord": discord, "console": config.console, "notices": config.notices })
    }

    /// Checks the token with the service, keeps it and starts listening.
    pub async fn remote_connect(self: &Arc<Self>, service: Service, token: &str) -> Result<()> {
        let token = token.trim();
        ensure!(
            (20..=200).contains(&token.len())
                && token.bytes().all(|b| b.is_ascii_alphanumeric() || b":._-".contains(&b)),
            "questo non sembra un token: copialo di nuovo per intero"
        );
        let web = web()?;
        let (name, app) = match service {
            Service::Telegram => {
                let me = telegram(&web, token, "getMe", json!({})).await?;
                let commands: Vec<Value> = [
                    ("server", "Elenco dei server"),
                    ("stato", "Come va il server"),
                    ("giocatori", "Chi c'è"),
                    ("avvia", "Accendi"),
                    ("ferma", "Spegni"),
                    ("backup", "Salva una copia"),
                    ("aiuto", "Tutti i comandi"),
                ]
                .iter()
                .map(|(command, description)| json!({ "command": command, "description": description }))
                .collect();
                telegram(&web, token, "setMyCommands", json!({ "commands": commands })).await?;
                (
                    me["username"].as_str().context("Telegram non ha detto il nome del bot")?.to_owned(),
                    String::new(),
                )
            }
            Service::Discord => {
                let me = discord(&web, token, "/users/@me", None).await?;
                let app = discord(&web, token, "/oauth2/applications/@me", None).await?;
                (
                    me["username"].as_str().context("Discord non ha detto il nome del bot")?.to_owned(),
                    app["id"].as_str().context("Discord non ha detto l'identificativo")?.to_owned(),
                )
            }
        };
        self.change_remote(|config| {
            let slot = config.account(service);
            // A renewed token of the same bot keeps its people.
            let people = slot.take().filter(|old| old.name == name).map(|old| old.people).unwrap_or_default();
            *slot = Some(Account { token: token.to_owned(), name, app, people });
        })?;
        self.remote_listen(service);
        Ok(())
    }

    pub fn remote_disconnect(&self, service: Service) -> Result<()> {
        let mut state = self.remote.state.lock().unwrap();
        if let Some(listener) = state.listeners.remove(&service) {
            listener.abort();
        }
        state.online.remove(&service);
        state.error.remove(&service);
        state.pairing.remove(&service);
        drop(state);
        self.change_remote(|config| *config.account(service) = None)
    }

    pub fn remote_pair(&self, service: Service) -> Result<Value> {
        let mut config = self.remote_config();
        let account = config.account(service).as_ref().context("prima collega il bot")?;
        let code = random_hex(4)?.to_uppercase();
        let pairing = Pairing { code: code.clone(), until: Instant::now() + CODE_LIFE, wrong: 0 };
        self.remote.state.lock().unwrap().pairing.insert(service, pairing);
        let (open, invite) = match service {
            Service::Telegram => (format!("https://t.me/{}?start={code}", account.name), None),
            Service::Discord => (
                "https://discord.com/channels/@me".to_owned(),
                Some(format!(
                    "https://discord.com/oauth2/authorize?client_id={}&scope=bot&permissions=0",
                    account.app
                )),
            ),
        };
        Ok(json!({ "code": code, "url": open, "invite": invite, "seconds": CODE_LIFE.as_secs() }))
    }

    pub fn remote_unlink(&self, service: Service, person: &str) -> Result<()> {
        self.change_remote(|config| {
            if let Some(account) = config.account(service) {
                account.people.retain(|p| p.id != person);
            }
        })
    }

    pub fn remote_options(&self, console: bool, notices: bool) -> Result<()> {
        self.change_remote(|config| {
            config.console = console;
            config.notices = notices;
        })
    }

    /// Called once, when the engine starts.
    pub fn remote_start(self: &Arc<Self>) {
        let mut config = self.remote_config();
        for service in [Service::Telegram, Service::Discord] {
            if config.account(service).is_some() {
                self.remote_listen(service);
            }
        }
        let manager = self.clone();
        tokio::spawn(async move { manager.remote_notices().await });
    }

    fn remote_listen(self: &Arc<Self>, service: Service) {
        let manager = self.clone();
        let mut state = self.remote.state.lock().unwrap();
        state.error.remove(&service);
        state.online.remove(&service);
        let task = tokio::spawn(async move {
            let mut wait = 2;
            loop {
                let Some(account) = manager.remote_config().account(service).clone() else { return };
                let result = match service {
                    Service::Telegram => manager.telegram_listen(&account.token).await,
                    Service::Discord => manager.discord_listen(&account.token).await,
                };
                // A connection that worked for a while starts counting again.
                if manager.remote_online(service, false) {
                    wait = 2;
                }
                if let Err(e) = result {
                    manager.remote.state.lock().unwrap().error.insert(service, format!("{e:#}"));
                }
                tokio::time::sleep(Duration::from_secs(wait)).await;
                wait = (wait * 2).min(300);
            }
        });
        if let Some(old) = state.listeners.insert(service, task) {
            old.abort();
        }
    }

    /// Returns the previous value.
    fn remote_online(&self, service: Service, online: bool) -> bool {
        let mut state = self.remote.state.lock().unwrap();
        if online {
            state.error.remove(&service);
        }
        state.online.insert(service, online).unwrap_or(false)
    }

    async fn telegram_listen(self: &Arc<Self>, token: &str) -> Result<()> {
        let web = web()?;
        let mut offset = 0i64;
        loop {
            let updates = telegram(
                &web,
                token,
                "getUpdates",
                json!({ "offset": offset, "timeout": 50, "allowed_updates": ["message"] }),
            )
            .await?;
            self.remote_online(Service::Telegram, true);
            for update in updates.as_array().into_iter().flatten() {
                offset = offset.max(update["update_id"].as_i64().unwrap_or(0) + 1);
                let message = &update["message"];
                // Private chats only: in a group anyone could read the answers.
                if message["chat"]["type"] != "private" {
                    continue;
                }
                if message["date"].as_u64().unwrap_or(0) + STALE_SECS < crate::snapshots::now() {
                    continue;
                }
                let (Some(person), Some(text)) = (message["from"]["id"].as_i64(), message["text"].as_str())
                else {
                    continue;
                };
                let name = message["from"]["first_name"].as_str().unwrap_or("?");
                self.receive(
                    Service::Telegram,
                    Incoming {
                        person: person.to_string(),
                        name: name.chars().take(40).collect(),
                        chat: person.to_string(),
                        text: text.to_owned(),
                    },
                );
            }
            // A service that answers at once must not be hammered.
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }

    /// One gateway session; returns when it has to be opened again.
    async fn discord_listen(self: &Arc<Self>, token: &str) -> Result<()> {
        let url = base("CAIRN_DISCORD_GATEWAY", "wss://gateway.discord.gg/?v=10&encoding=json");
        let (mut socket, _) =
            tokio::time::timeout(Duration::from_secs(20), tokio_tungstenite::connect_async(url))
                .await
                .context("Discord non risponde")??;
        let mut every = None;
        let mut sequence = Value::Null;
        let mut answered = true;
        let mut next_beat = Instant::now() + Duration::from_secs(3600);
        loop {
            let message = tokio::select! {
                message = socket.next() => message,
                () = tokio::time::sleep_until(next_beat), if every.is_some() => {
                    ensure!(answered, "Discord ha smesso di rispondere");
                    answered = false;
                    socket.send(Message::Text(json!({ "op": 1, "d": sequence }).to_string())).await?;
                    next_beat = Instant::now() + every.unwrap_or(Duration::from_secs(40));
                    continue;
                }
            };
            let text = match message {
                Some(Ok(Message::Text(text))) => text,
                Some(Ok(Message::Close(frame))) => match frame.map(|f| u16::from(f.code)) {
                    Some(4004) => bail!("il token di Discord non è valido"),
                    _ => return Ok(()),
                },
                Some(Ok(_)) => continue,
                Some(Err(e)) => return Err(e.into()),
                None => return Ok(()),
            };
            let event: Value = serde_json::from_str(&text)?;
            if !event["s"].is_null() {
                sequence = event["s"].clone();
            }
            match event["op"].as_u64() {
                Some(10) => {
                    let period = event["d"]["heartbeat_interval"].as_u64().unwrap_or(40_000).max(1000);
                    every = Some(Duration::from_millis(period));
                    next_beat = Instant::now() + Duration::from_millis(period / 2);
                    let identify = json!({ "op": 2, "d": {
                        "token": token,
                        // Direct messages only: no privileged permission needed.
                        "intents": 1 << 12,
                        "properties": { "os": std::env::consts::OS, "browser": "cairn", "device": "cairn" },
                    }});
                    socket.send(Message::Text(identify.to_string())).await?;
                }
                Some(11) => answered = true,
                Some(1) => next_beat = Instant::now(),
                Some(7 | 9) => return Ok(()),
                Some(0) if event["t"] == "READY" => {
                    self.remote_online(Service::Discord, true);
                }
                Some(0) if event["t"] == "MESSAGE_CREATE" => {
                    let data = &event["d"];
                    if !data["guild_id"].is_null() || data["author"]["bot"].as_bool() == Some(true) {
                        continue;
                    }
                    let (Some(person), Some(chat), Some(text)) = (
                        data["author"]["id"].as_str(),
                        data["channel_id"].as_str(),
                        data["content"].as_str(),
                    ) else {
                        continue;
                    };
                    // Ids end up in request paths.
                    if !chat.bytes().all(|b| b.is_ascii_digit()) {
                        continue;
                    }
                    let name = data["author"]["username"].as_str().unwrap_or("?");
                    self.receive(
                        Service::Discord,
                        Incoming {
                            person: person.to_owned(),
                            name: name.chars().take(40).collect(),
                            chat: chat.to_owned(),
                            text: text.to_owned(),
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// Runs apart from the listener, so that reconnecting never cuts an order short.
    fn receive(self: &Arc<Self>, service: Service, incoming: Incoming) {
        let manager = self.clone();
        tokio::spawn(async move {
            let Some(account) = manager.remote_config().account(service).clone() else { return };
            let reply = if account.people.iter().any(|p| p.id == incoming.person) {
                Some(match manager.obey(service, &incoming).await {
                    Ok(reply) => reply,
                    Err(e) => format!("Non riuscito: {e:#}"),
                })
            } else {
                manager.try_pairing(service, &incoming)
            };
            let Some(reply) = reply else { return };
            let sent = async { deliver(&web()?, service, &account.token, &incoming.chat, &reply).await };
            if let Err(e) = sent.await {
                eprintln!("remote reply: {e:#}");
            }
        });
    }

    /// Strangers get an answer only while a code is waiting.
    fn try_pairing(&self, service: Service, incoming: &Incoming) -> Option<String> {
        let (word, rest) = split(&incoming.text);
        let typed = if word == "start" || word == "collega" { rest } else { incoming.text.trim().to_owned() };
        {
            let mut state = self.remote.state.lock().unwrap();
            let pairing = state.pairing.get_mut(&service)?;
            if Instant::now() > pairing.until || pairing.wrong >= GUESSES {
                state.pairing.remove(&service);
                return None;
            }
            if !typed.eq_ignore_ascii_case(&pairing.code) {
                pairing.wrong += 1;
                return Some("Questo bot è privato. Scrivi il codice mostrato da Cairn.".into());
            }
            // One code, one account.
            state.pairing.remove(&service);
        }
        let person =
            Person { id: incoming.person.clone(), name: incoming.name.clone(), chat: incoming.chat.clone() };
        let saved = self.change_remote(|config| {
            if let Some(account) = config.account(service) {
                account.people.retain(|p| p.id != person.id);
                account.people.push(person);
            }
        });
        Some(match saved {
            Ok(()) => format!("Collegato! Ora puoi comandare Cairn.\n\n{HELP}"),
            Err(e) => format!("Non riuscito: {e:#}"),
        })
    }

    async fn obey(self: &Arc<Self>, service: Service, incoming: &Incoming) -> Result<String> {
        let (word, rest) = split(&incoming.text);
        if matches!(word.as_str(), "aiuto" | "help" | "start" | "") {
            return Ok(HELP.into());
        }
        let servers: Vec<InstanceView> =
            self.list().await?.into_iter().filter(|s| s.spec.server.is_some()).collect();
        ensure!(!servers.is_empty(), "non c'è ancora nessun server");
        if word == "server" {
            let lines: Vec<String> =
                servers.iter().map(|s| format!("• {} - {}", s.spec.name, state_word(s.state))).collect();
            return Ok(lines.join("\n"));
        }
        let key = (service, incoming.person.clone());
        if word == "usa" {
            let server = find(&servers, &rest).context("non trovo quel server: scrivi \"server\"")?;
            self.remote.state.lock().unwrap().chosen.insert(key, server.spec.id.clone());
            return Ok(format!("Ora comando \"{}\".", server.spec.name));
        }
        // These take a server name; the others act on the chosen one.
        let named = matches!(word.as_str(), "stato" | "giocatori" | "avvia" | "ferma" | "backup");
        let (name, confirmed) = match rest.strip_suffix("si").filter(|s| s.is_empty() || s.ends_with(' ')) {
            Some(before) if word == "ferma" => (before.trim(), true),
            _ => (rest.as_str(), false),
        };
        let server = if named && !name.is_empty() {
            find(&servers, name).context("non trovo quel server: scrivi \"server\"")?
        } else {
            let chosen = self.remote.state.lock().unwrap().chosen.get(&key).cloned();
            let mut running = servers.iter().filter(|s| s.state == InstanceState::Running);
            chosen
                .and_then(|id| servers.iter().find(|s| s.spec.id == id))
                .or_else(|| match (running.next(), running.next()) {
                    (Some(only), None) => Some(only),
                    _ => None,
                })
                .or_else(|| (servers.len() == 1).then(|| &servers[0]))
                .context("quale server? Scrivi \"usa\" seguito dal nome")?
        };
        let id = server.spec.id.clone();
        let title = server.spec.name.clone();
        let running = server.state == InstanceState::Running;
        let players: Vec<String> = serde_json::from_value(self.metrics(&id)?["players"].clone())?;
        let who = format!("{:?} {}", service, incoming.name);

        match word.as_str() {
            "stato" => {
                let mut reply = format!("{title}: {}", state_word(server.state));
                if running {
                    reply += &format!("\nGiocatori: {}", players.len());
                    if let Some(p95) = self.metrics(&id)?["tick"]["p95"].as_f64() {
                        let verdict = if p95 < 40.0 {
                            "fluido"
                        } else if p95 < 50.0 {
                            "al limite"
                        } else {
                            "in affanno"
                        };
                        reply += &format!("\nRitmo: {verdict} ({p95:.0} ms)");
                    }
                }
                Ok(reply)
            }
            "giocatori" if players.is_empty() => Ok(format!("{title}: nessuno in gioco.")),
            "giocatori" => Ok(format!("{title}: {}", players.join(", "))),
            "avvia" => {
                self.start(&id).await?;
                self.audit(&id, "avvio da remoto", "", &who)?;
                Ok(format!("Sto accendendo {title}."))
            }
            "ferma" => {
                ensure!(running, "{title} non è acceso");
                if !players.is_empty() && !confirmed {
                    return Ok(format!(
                        "In gioco: {}. Per spegnere comunque scrivi: ferma {title} si",
                        players.join(", ")
                    ));
                }
                self.stop(&id).await?;
                self.audit(&id, "arresto da remoto", "", &who)?;
                Ok(format!("Sto spegnendo {title}."))
            }
            "backup" => {
                self.backup_job(cairn_protocol::rpc::BackupCreateParams {
                    instance_id: id,
                    note: format!("da {who}"),
                })?;
                Ok(format!("Salvo una copia di {title}."))
            }
            "di" => {
                ensure!(running, "{title} non è acceso");
                ensure!(!rest.is_empty(), "scrivi: di seguito dal messaggio");
                let text: String = rest.chars().filter(|c| !c.is_control()).take(200).collect();
                self.command(&id, format!("say [{}] {text}", incoming.name)).await?;
                Ok("Detto.".into())
            }
            "whitelist" => {
                ensure!(running, "{title} non è acceso");
                let (action, player) = rest.split_once(' ').unwrap_or((rest.as_str(), ""));
                let action = match action {
                    "aggiungi" | "add" => "add",
                    "togli" | "remove" => "remove",
                    _ => bail!("scrivi: whitelist aggiungi NOME, oppure whitelist togli NOME"),
                };
                ensure!(player_name(player), "nome del giocatore non valido");
                self.command(&id, format!("whitelist {action} {player}")).await?;
                self.audit(&id, "whitelist da remoto", action, player)?;
                Ok(format!("Fatto: whitelist {action} {player}."))
            }
            "bot" => {
                ensure!(running, "{title} non è acceso");
                ensure!(self.has_helper(&id), "l'aiutante è spento su {title}");
                let (player, order) = rest.split_once(' ').unwrap_or((rest.as_str(), ""));
                ensure!(player_name(player), "scrivi: bot GIOCATORE ORDINE");
                ensure!(players.iter().any(|p| p == player), "{player} non è in gioco");
                const ORDERS: &[&str] = &[
                    "on",
                    "off",
                    "stato",
                    "consiglio",
                    "dammi",
                    "vieni",
                    "segui",
                    "fermo",
                    "guardia",
                    "orto",
                    "legna",
                    "miniera",
                    "animali",
                    "raccogli",
                    "pesca",
                    "cucina",
                    "torce",
                    "cassa",
                    "prendi",
                    "tutto",
                    "torna",
                    "pausa",
                    "riprendi",
                    "annulla",
                    "pietra",
                    "sabbia",
                    "ghiaia",
                    "argilla",
                    "canne",
                    "foglie",
                    "recupera",
                ];
                let order = order.trim().to_lowercase();
                ensure!(ORDERS.contains(&order.as_str()), "ordini: {}", ORDERS.join(", "));
                self.command(&id, format!("cairnbridge order {player} {order}")).await?;
                Ok(format!("Ho detto all'aiutante di {player}: {order}."))
            }
            "console" => {
                ensure!(self.remote_config().console, "i comandi di console sono spenti in Cairn");
                ensure!(running, "{title} non è acceso");
                let line = rest.trim_start_matches('/');
                ensure!(!line.is_empty(), "scrivi: console seguito dal comando");
                self.command(&id, line.to_owned()).await?;
                self.audit(&id, "console da remoto", &who, line)?;
                Ok("Comando inviato.".into())
            }
            _ => Ok(format!("Non ho capito.\n\n{HELP}")),
        }
    }

    async fn remote_notices(self: Arc<Self>) {
        let mut events = self.subscribe();
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            if event.topic != "instance.state" {
                continue;
            }
            let mut config = self.remote_config();
            if !config.notices {
                continue;
            }
            let Some(spec) = event.data["instanceId"].as_str().and_then(|id| self.spec(id).ok()) else {
                continue;
            };
            let text = match serde_json::from_value(event.data["state"].clone()) {
                Ok(InstanceState::Running) => format!("▶️ {} si sta accendendo.", spec.name),
                Ok(InstanceState::Stopped) => format!("⏹ {} è spento.", spec.name),
                Ok(InstanceState::Crashed) => format!("⚠️ {} si è bloccato per un errore.", spec.name),
                _ => continue,
            };
            for service in [Service::Telegram, Service::Discord] {
                let Some(account) = config.account(service).clone() else { continue };
                let text = text.clone();
                // A slow service must not delay the other notices.
                tokio::spawn(async move {
                    let Ok(web) = web() else { return };
                    for person in &account.people {
                        if let Err(e) = deliver(&web, service, &account.token, &person.chat, &text).await {
                            eprintln!("notice: {e:#}");
                        }
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_are_read_with_or_without_a_slash() {
        assert_eq!(split("/avvia@CairnBot  Sopravvivenza "), ("avvia".into(), "Sopravvivenza".into()));
        assert_eq!(split("Di ciao\na tutti"), ("di".into(), "ciao a tutti".into()));
    }

    #[test]
    fn only_minecraft_names_reach_the_console() {
        assert!(player_name("Anna_2") && player_name(".Bedrock"));
        assert!(!player_name("a b") && !player_name("x;stop") && !player_name(""));
    }
}
