//! "Amministrazione live": the link with the CairnAdmin plugin inside a Paper
//! server. The plugin decides what is allowed; Cairn gives it a key and a list
//! of permissions, and can take both away at any time.
//!
//! The protocol is described in docs/arnis-admin/PROTOCOLLO.md.

use crate::{
    instances::{random_hex, Manager},
    properties::at_least,
};
use anyhow::{bail, ensure, Context, Result};
use cairn_core::ServerInfo;
use cairn_protocol::shim::Action;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        tcp::{OwnedReadHalf, OwnedWriteHalf},
        TcpStream,
    },
    sync::mpsc,
};

const JAR: &[u8] = include_bytes!("../../../plugin/packaged/CairnAdmin.jar");
/// Kept equal to `version` in plugin/build.gradle.kts by a test.
const VERSION: &str = "1.0.0";
const OLDEST: &str = "1.21.4";
const PROTOCOL: u32 = 1;
const MAX_ANSWER: usize = 4 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
/// A little more than the plugin gives itself.
const ANSWER: Duration = Duration::from_secs(70);
/// Blocks sent with one request.
const PIECE: usize = 20_000;

/// Permission, what it means, and whether a new link has it.
const PERMISSIONS: &[(&str, &str, bool)] = &[
    ("server.read", "Vedere lo stato del server", true),
    ("worlds.read", "Vedere i mondi", true),
    ("players.read", "Vedere i giocatori e la loro posizione", true),
    ("blocks.read", "Leggere i blocchi di una zona", true),
    ("entities.read", "Vedere animali e mostri", true),
    ("settings.write", "Cambiare le impostazioni", true),
    ("worlds.write", "Cambiare ora, meteo, regole, spawn e confini", true),
    ("players.write", "Spostare i giocatori, whitelist e operatori", true),
    ("blocks.write", "Cambiare i blocchi", true),
    ("entities.write", "Togliere animali e mostri", false),
    ("inventories.read", "Guardare gli inventari", false),
    ("inventories.write", "Cambiare gli inventari", false),
];

/// Operations that take their time and tell how far they are.
const SLOW: &[&str] = &["blocks.preview", "blocks.apply", "blocks.undo"];

pub(crate) fn supports(server: &ServerInfo) -> bool {
    cairn_providers::runs_paper_plugins(&server.provider) && at_least(&server.version, OLDEST) == Some(true)
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn proof(key: &str, side: &str, first: &str, second: &str) -> Result<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).context("chiave non valida")?;
    mac.update(format!("cairn-admin:{side}:{first}:{second}").as_bytes());
    Ok(mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect())
}

async fn read_frame(from: &mut OwnedReadHalf) -> Result<Value> {
    let length = from.read_u32().await? as usize;
    ensure!(length <= MAX_ANSWER, "risposta troppo grande");
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes).await?;
    serde_json::from_slice(&bytes).context("risposta non valida")
}

async fn write_frame(to: &mut OwnedWriteHalf, value: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    let mut frame = Vec::with_capacity(bytes.len() + 4);
    frame.extend((bytes.len() as u32).to_be_bytes());
    frame.extend(bytes);
    Ok(to.write_all(&frame).await?)
}

fn refusal(answer: &Value) -> anyhow::Error {
    let error = &answer["error"];
    anyhow::anyhow!("{}", error["message"].as_str().unwrap_or("il plugin ha rifiutato"))
}

type Waiting = Arc<Mutex<HashMap<String, mpsc::UnboundedSender<Value>>>>;

/// One open connection, shared by everything that talks to the same server.
pub(crate) struct Client {
    writer: tokio::sync::Mutex<OwnedWriteHalf>,
    waiting: Waiting,
    reader: tokio::task::JoinHandle<()>,
    /// What the plugin said about itself when it let us in.
    pub(crate) welcome: Value,
    key: String,
    session: String,
    last: AtomicU64,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

impl Client {
    async fn connect(port: u16, key: &str) -> Result<Self> {
        let shake = async {
            let (mut reader, mut writer) = TcpStream::connect(("127.0.0.1", port)).await?.into_split();
            let hello = read_frame(&mut reader).await?;
            ensure!(hello["hello"] == "cairn-admin", "su quella porta c'è un altro programma");
            let known = hello["protocols"].as_array().is_some_and(|all| all.iter().any(|v| *v == PROTOCOL));
            ensure!(known, "il plugin parla un'altra versione del protocollo: aggiornalo");
            let theirs = hello["nonce"].as_str().context("risposta non valida")?;
            let mine = random_hex(16)?;
            let answer = json!({
                "protocol": PROTOCOL,
                "client": format!("Cairn {}", env!("CARGO_PKG_VERSION")),
                "nonce": mine,
                "proof": proof(key, "client", theirs, &mine)?,
            });
            write_frame(&mut writer, &answer).await?;
            let welcome = read_frame(&mut reader).await?;
            if welcome["ok"] != true {
                return Err(refusal(&welcome));
            }
            // Whoever holds the port must know the key as well.
            ensure!(
                welcome["proof"] == proof(key, "server", &mine, theirs)?,
                "il plugin non conosce la chiave"
            );
            anyhow::Ok((reader, writer, welcome))
        };
        let (mut reader, writer, welcome) =
            tokio::time::timeout(TIMEOUT, shake).await.context("il plugin non risponde")??;
        let waiting = Waiting::default();
        let shared = waiting.clone();
        let reader = tokio::spawn(async move {
            while let Ok(answer) = read_frame(&mut reader).await {
                let Some(id) = answer["id"].as_str() else { break };
                let mut waiting = shared.lock().unwrap();
                if answer.get("event").is_some() {
                    if let Some(channel) = waiting.get(id) {
                        let _ = channel.send(answer);
                    }
                } else if let Some(channel) = waiting.remove(id) {
                    let _ = channel.send(answer);
                }
            }
            // Dropping the channels tells everybody that no answer will come.
            shared.lock().unwrap().clear();
        });
        Ok(Self {
            writer: writer.into(),
            waiting,
            reader,
            welcome,
            key: key.to_owned(),
            session: random_hex(6)?,
            last: AtomicU64::new(0),
        })
    }

    fn is_alive(&self) -> bool {
        !self.reader.is_finished()
    }

    async fn send(&self, id: &str, op: &str, args: &Value) -> Result<()> {
        let request = json!({ "id": id, "op": op, "args": args });
        let sent = async { write_frame(&mut *self.writer.lock().await, &request).await };
        tokio::time::timeout(TIMEOUT, sent).await.context("il plugin non risponde")?
    }

    /// One request. `step` hears about progress; when it fails the plugin is
    /// asked to stop, and what it answers then is the outcome.
    pub(crate) async fn call(
        &self,
        op: &str,
        args: &Value,
        step: Option<&(dyn Fn(u64, u64) -> Result<()> + Sync)>,
    ) -> Result<Value> {
        let id = format!("{}-{}", self.session, self.last.fetch_add(1, Ordering::Relaxed));
        let (sender, mut answers) = mpsc::unbounded_channel();
        self.waiting.lock().unwrap().insert(id.clone(), sender);
        if let Err(e) = self.send(&id, op, args).await {
            self.waiting.lock().unwrap().remove(&id);
            return Err(e);
        }
        let mut stopping = false;
        loop {
            let look = Duration::from_millis(300);
            let answer = match step {
                None => {
                    tokio::time::timeout(ANSWER, answers.recv()).await.context("il plugin non risponde")?
                }
                // Long work has no limit of its own, but the user can end it.
                Some(step) => match tokio::time::timeout(look, answers.recv()).await {
                    Ok(answer) => answer,
                    Err(_) => {
                        if !stopping && step(0, 0).is_err() {
                            stopping = true;
                            self.send(&format!("{id}-stop"), "cancel", &json!({ "id": id })).await?;
                        }
                        continue;
                    }
                },
            };
            let mut answer = answer.context("il collegamento con il server si è interrotto")?;
            if answer.get("event").is_some() {
                let count = |key: &str| answer[key].as_u64().unwrap_or(0);
                if let Some(step) = step.filter(|_| !stopping) {
                    if step(count("done"), count("total").max(1)).is_err() {
                        stopping = true;
                        self.send(&format!("{id}-stop"), "cancel", &json!({ "id": id })).await?;
                    }
                }
                continue;
            }
            return if answer["ok"] == true { Ok(answer["result"].take()) } else { Err(refusal(&answer)) };
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkParams {
    instance_id: String,
    /// The usual ones when absent.
    permissions: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallParams {
    instance_id: String,
    op: String,
    #[serde(default)]
    args: Value,
}

/// Blocks to put in a running server, from a file or from another world.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteParams {
    instance_id: String,
    /// The loaded world that receives them.
    world: String,
    /// Where the lowest corner goes.
    at: [i32; 3],
    source: PasteSource,
    #[serde(default)]
    with_air: bool,
    #[serde(default)]
    replace_containers: bool,
    /// Only count what would change.
    #[serde(default)]
    preview: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", untagged)]
enum PasteSource {
    File { path: PathBuf },
    World { world_id: String, from: [i32; 3], to: [i32; 3] },
}

impl Manager {
    fn admin_folder(&self, id: &str) -> PathBuf {
        self.home(id).join("plugins/CairnAdmin")
    }

    fn admin_jar(&self, id: &str) -> PathBuf {
        self.home(id).join("plugins/CairnAdmin.jar")
    }

    /// Key and permissions of the link, if there is one.
    fn admin_link(&self, id: &str) -> Option<(String, Vec<String>)> {
        let file = std::fs::read(self.admin_folder(id).join("link.json")).ok()?;
        let link: Value = serde_json::from_slice(&file).ok()?;
        let permissions = link["permissions"].as_array()?.iter();
        Some((
            link["key"].as_str()?.to_owned(),
            permissions.filter_map(|p| Some(p.as_str()?.to_owned())).collect(),
        ))
    }

    fn write_admin_link(&self, id: &str, permissions: &[String]) -> Result<()> {
        self.platform.create_private_dir(&self.admin_folder(id))?;
        let link = json!({ "key": random_hex(32)?, "permissions": permissions });
        let file = self.admin_folder(id).join("link.json");
        Ok(self.platform.write_private(&file, &serde_json::to_vec(&link)?)?)
    }

    /// Called by `start`: every run has a key of its own, so one that ended up
    /// in a backup opens nothing.
    pub(crate) fn prepare_admin(&self, id: &str) -> Result<()> {
        self.admin.lock().unwrap().remove(id);
        let _ = std::fs::remove_file(self.admin_folder(id).join("port"));
        match self.admin_link(id) {
            Some((_, permissions)) => self.write_admin_link(id, &permissions),
            None => Ok(()),
        }
    }

    /// The open connection to a server's plugin, or a new one.
    pub(crate) async fn admin_client(&self, id: &str) -> Result<Arc<Client>> {
        let (key, _) =
            self.admin_link(id).context("il server non è collegato: crea prima il collegamento")?;
        let open = self.admin.lock().unwrap().get(id).cloned();
        if let Some(client) = open.filter(|c| c.is_alive() && c.key == key) {
            return Ok(client);
        }
        let port = std::fs::read_to_string(self.admin_folder(id).join("port"))
            .ok()
            .and_then(|p| p.trim().parse().ok())
            .context("il plugin non è ancora pronto: aspetta che il server finisca di avviarsi")?;
        let client = Arc::new(Client::connect(port, &key).await?);
        self.admin.lock().unwrap().insert(id.to_owned(), client.clone());
        Ok(client)
    }

    pub async fn admin_status(&self, id: &str) -> Result<Value> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let running = self.ask(id, Action::Status).await.is_some();
        let installed = std::fs::read(self.admin_jar(id)).ok();
        let link = self.admin_link(id);
        let (mut connected, mut problem) = (None, None);
        if running && installed.is_some() && link.is_some() {
            match self.admin_client(id).await {
                Ok(client) => connected = Some(client.welcome.clone()),
                Err(e) => problem = Some(format!("{e:#}")),
            }
        }
        let reason = if supports(&server) {
            None
        } else if cairn_providers::runs_paper_plugins(&server.provider) {
            Some(format!("serve Paper o Purpur {OLDEST} o più recente"))
        } else if server.provider == "folia" {
            Some("Folia divide il mondo fra più thread: questo plugin non è fatto per lui".into())
        } else {
            Some("questo tipo di server non accetta plugin: restano console e impostazioni".into())
        };
        let granted = link.as_ref().map(|(_, p)| p.clone()).unwrap_or_default();
        Ok(json!({
            "supported": reason.is_none(),
            "reason": reason,
            "running": running,
            "installed": installed.is_some(),
            "upToDate": installed.as_deref() == Some(JAR),
            "version": VERSION,
            "linked": link.is_some(),
            // The plugin repeats its proof there: nothing of use to anybody.
            "connected": connected.map(|mut w| { w["proof"].take(); w }),
            "problem": problem,
            "permissions": PERMISSIONS.iter().map(|(id, label, usual)| json!({
                "id": id, "label": label, "usual": usual, "granted": granted.iter().any(|g| g == id),
            })).collect::<Vec<_>>(),
        }))
    }

    /// Adds, updates or removes the plugin. The server must be stopped: it
    /// keeps its plugins open, and would only notice at the next start.
    pub async fn admin_install(self: &Arc<Self>, id: &str, wanted: bool) -> Result<()> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        ensure!(!wanted || supports(&server), "il plugin vuole Paper o Purpur {OLDEST} o più recente");
        let busy = {
            let _guard = self.transition.lock().await;
            ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
            self.claim(id, true)?
        };
        let jar = self.admin_jar(id);
        let before = std::fs::read(&jar).ok();
        if wanted == (before.as_deref() == Some(JAR)) && (wanted || before.is_none()) {
            return Ok(());
        }
        self.back_up_before_change(&busy, "prima del plugin CairnAdmin").await?;
        if wanted {
            std::fs::create_dir_all(jar.parent().context("plugins folder")?)?;
            // Whole or not at all: half a JAR would keep the server from starting.
            let temporary = jar.with_extension("partial");
            std::fs::write(&temporary, JAR)?;
            std::fs::rename(&temporary, &jar)?;
        } else {
            // Its folder stays: it holds what can still be undone.
            std::fs::remove_file(&jar)?;
            let _ = std::fs::remove_file(self.admin_folder(id).join("link.json"));
        }
        let short = |bytes: Option<&[u8]>| bytes.map(|b| sha256(b)[..12].to_owned()).unwrap_or_default();
        self.audit(id, "CairnAdmin", &short(before.as_deref()), &short(wanted.then_some(JAR)))
    }

    /// A new key and the chosen permissions; whoever was connected is out.
    pub fn admin_set_link(&self, params: LinkParams) -> Result<()> {
        let id = &params.instance_id;
        self.spec(id)?;
        ensure!(self.admin_jar(id).is_file(), "installa prima il plugin");
        let usual = || PERMISSIONS.iter().filter(|p| p.2).map(|p| p.0.to_owned()).collect();
        let permissions: Vec<String> = params.permissions.unwrap_or_else(usual);
        for permission in &permissions {
            ensure!(PERMISSIONS.iter().any(|p| p.0 == permission), "permesso sconosciuto: {permission}");
        }
        let before = self.admin_link(id).map(|(_, p)| p.join(" ")).unwrap_or_default();
        self.write_admin_link(id, &permissions)?;
        self.admin.lock().unwrap().remove(id);
        self.audit(id, "admin link", &before, &permissions.join(" "))
    }

    pub fn admin_revoke(&self, id: &str) -> Result<()> {
        self.spec(id)?;
        self.admin.lock().unwrap().remove(id);
        match std::fs::remove_file(self.admin_folder(id).join("link.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.audit(id, "admin link", "", "revoked")
    }

    /// One quick operation. The plugin checks name, arguments and permission.
    pub async fn admin_call(&self, params: CallParams) -> Result<Value> {
        self.spec(&params.instance_id)?;
        ensure!(!SLOW.contains(&params.op.as_str()), "questa operazione va avviata come lavoro");
        self.admin_client(&params.instance_id).await?.call(&params.op, &params.args, None).await
    }

    /// One of the long ones, as a job that can be followed and cancelled.
    pub async fn admin_run(self: &Arc<Self>, params: CallParams) -> Result<u64> {
        self.spec(&params.instance_id)?;
        let title = match params.op.as_str() {
            "blocks.preview" => "Anteprima dei blocchi",
            "blocks.apply" => "Modifica dei blocchi",
            "blocks.undo" => "Annullamento di una modifica",
            other => bail!("operazione sconosciuta: {other}"),
        };
        let client = self.admin_client(&params.instance_id).await?;
        Ok(self.run_job(title, |manager, job| async move {
            manager.jobs.will_ask(job);
            manager.follow_blocks(job, &client, &params.op, &params.args).await
        }))
    }

    async fn follow_blocks(&self, job: u64, client: &Client, op: &str, args: &Value) -> Result<Value> {
        let step = |done, total| {
            if total == 0 {
                ensure!(self.jobs.is_running(job), "annullato");
                return Ok(());
            }
            self.step(job, "Un po' di blocchi per volta", done, total)
        };
        client.call(op, args, Some(&step)).await
    }

    pub async fn admin_paste(self: &Arc<Self>, params: PasteParams) -> Result<u64> {
        self.spec(&params.instance_id)?;
        let (path, piece, held) = match &params.source {
            PasteSource::File { path } => {
                ensure!(path.is_absolute() && path.is_file(), "non trovo {}", path.display());
                (path.clone(), None, None)
            }
            PasteSource::World { world_id, from, to } => {
                // Nobody may write in it while it is being read.
                let held = self.hold_world(world_id).await?;
                (held.main(), Some((*from, *to)), Some(held))
            }
        };
        let client = self.admin_client(&params.instance_id).await?;
        let title = if params.preview { "Anteprima di una struttura" } else { "Struttura nel server" };
        Ok(self.run_job(title, |manager, job| async move {
            manager.jobs.will_ask(job);
            manager.progress(job, "Leggo la struttura", 0, None);
            let structure = tokio::task::spawn_blocking(move || {
                let _held = held;
                match piece {
                    Some((from, to)) => cairn_world::cut(&path, from, to),
                    None => cairn_world::read_structure(&path),
                }
            })
            .await??;
            let structure = if params.with_air { structure } else { structure.without_air() };
            ensure!(!structure.blocks.is_empty(), "la struttura contiene solo aria");
            let total = structure.blocks.len() as u64;
            let mut upload = None;
            for (sent, blocks) in structure.blocks.chunks(PIECE).enumerate() {
                manager.step(job, "Mando la struttura al server", (sent * PIECE) as u64, total)?;
                let args = upload_piece(&structure.palette, blocks, params.at, upload.as_ref())?;
                upload = Some(client.call("blocks.upload", &args, None).await?["uploadId"].take());
            }
            let op = if params.preview { "blocks.preview" } else { "blocks.apply" };
            let args = json!({
                "world": params.world, "uploadId": upload, "replaceContainers": params.replace_containers,
            });
            let mut outcome = manager.follow_blocks(job, &client, op, &args).await?;
            outcome["size"] = json!(structure.size);
            Ok(outcome)
        }))
    }

    /// What was asked of the plugin and how it ended, newest first.
    pub fn admin_log(&self, id: &str) -> Result<Value> {
        self.spec(id)?;
        let text = std::fs::read_to_string(self.admin_folder(id).join("audit.log")).unwrap_or_default();
        let lines = text.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok());
        Ok(json!(lines.take(200).collect::<Vec<_>>()))
    }
}

/// Part of a structure in the server's coordinates, with only the names it uses.
fn upload_piece(
    palette: &[String],
    blocks: &[[i32; 4]],
    at: [i32; 3],
    upload: Option<&Value>,
) -> Result<Value> {
    let (mut names, mut known) = (Vec::new(), HashMap::new());
    let mut numbers = Vec::with_capacity(blocks.len() * 4);
    for [x, y, z, index] in blocks {
        for (offset, base) in [x, y, z].into_iter().zip(at) {
            numbers.push(base.checked_add(*offset).context("coordinate fuori dal mondo")?);
        }
        let index = *known.entry(*index).or_insert_with(|| {
            names.push(palette[*index as usize].as_str());
            names.len() as i32 - 1
        });
        numbers.push(index);
    }
    let mut args = json!({ "palette": names, "blocks": numbers });
    if let Some(upload) = upload {
        args["uploadId"] = upload.clone();
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_plugin_is_the_one_declared() {
        let build = include_str!("../../../plugin/build.gradle.kts");
        assert!(build.contains(&format!("version = \"{VERSION}\"")));
        let mut jar = zip::ZipArchive::new(std::io::Cursor::new(JAR)).unwrap();
        let mut description = String::new();
        std::io::Read::read_to_string(&mut jar.by_name("plugin.yml").unwrap(), &mut description).unwrap();
        assert!(description.contains(&format!("version: \"{VERSION}\"")), "{description}");
        assert!(description.contains(&format!("api-version: \"{OLDEST}\"")), "{description}");
    }

    #[test]
    fn every_permission_is_known_to_the_plugin() {
        let source = include_str!("../../../plugin/src/main/java/dev/cairn/admin/Permission.java");
        for (id, ..) in PERMISSIONS {
            assert!(source.contains(&format!("(\"{id}\")")), "{id}");
        }
        let declared =
            source.lines().filter(|l| l.trim_start().starts_with(char::is_uppercase) && l.contains("(\""));
        assert_eq!(declared.count(), PERMISSIONS.len());
    }

    #[test]
    fn only_paper_from_the_right_version() {
        let server = |provider: &str, version: &str| {
            let info = json!({ "provider": provider, "version": version, "build": null, "javaId": "", "memoryMb": 1, "port": 1, "lan": false });
            supports(&serde_json::from_value(info).unwrap())
        };
        assert!(server("paper", "1.21.4") && server("purpur", "26.4.1"));
        assert!(!server("paper", "1.21.3") && !server("folia", "1.21.11") && !server("vanilla", "26.3"));
    }

    #[test]
    fn pieces_carry_only_their_own_names() {
        let palette: Vec<String> = ["a", "b", "c"].map(String::from).into();
        let piece =
            upload_piece(&palette, &[[0, 0, 0, 2], [1, 0, 0, 0], [2, 0, 0, 2]], [10, 60, -5], None).unwrap();
        assert_eq!(piece["palette"], json!(["c", "a"]));
        assert_eq!(piece["blocks"], json!([10, 60, -5, 0, 11, 60, -5, 1, 12, 60, -5, 0]));
        assert!(upload_piece(&palette, &[[1, 0, 0, 0]], [i32::MAX, 0, 0], None).is_err());
    }
}
