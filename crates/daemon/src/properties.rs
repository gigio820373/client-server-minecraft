//! `server.properties` as a form: what each key means, what it accepts in this
//! version, and which of its values is in use, saved or waiting for a restart.
//!
//! A running server rewrites the whole file when it likes, so a change that
//! needs a restart waits in Cairn and is written just before the next start.

use crate::{
    guard,
    instances::{random_hex, Manager},
    management::{Management, SINCE},
};
use anyhow::{bail, ensure, Context, Result};
use cairn_core::InstanceSpec;
use cairn_protocol::shim::Action;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) const FILE: &str = "properties.json";
/// What the CairnAdmin plugin can change where the protocol is not in use.
const PLUGIN: &[&str] = &[
    "max-players",
    "motd",
    "white-list",
    "enforce-whitelist",
    "gamemode",
    "difficulty",
    "view-distance",
    "simulation-distance",
];
const CONFIRM: Duration = Duration::from_secs(5);

#[derive(Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    Choice { values: &'static [(&'static str, &'static str)] },
    Text { max: usize },
}

/// How a running server can be told.
#[derive(Clone, Copy, PartialEq)]
enum Live {
    No,
    /// A path of the management protocol.
    Protocol(&'static str),
    /// A console command too, on every version.
    Console(&'static str),
}

pub struct Property {
    key: &'static str,
    group: &'static str,
    label: &'static str,
    hint: &'static str,
    kind: Kind,
    default: &'static str,
    since: Option<&'static str>,
    /// The first version without it.
    until: Option<&'static str>,
    live: Live,
    /// Why it is not changed here.
    locked: Option<&'static str>,
    advanced: bool,
}

const fn p(
    key: &'static str,
    group: &'static str,
    label: &'static str,
    kind: Kind,
    default: &'static str,
    hint: &'static str,
) -> Property {
    Property {
        key,
        group,
        label,
        hint,
        kind,
        default,
        since: None,
        until: None,
        live: Live::No,
        locked: None,
        advanced: false,
    }
}

impl Property {
    const fn since(self, version: &'static str) -> Self {
        Self { since: Some(version), ..self }
    }
    const fn until(self, version: &'static str) -> Self {
        Self { until: Some(version), ..self }
    }
    const fn live(self, path: &'static str) -> Self {
        Self { live: Live::Protocol(path), ..self }
    }
    const fn console(self, path: &'static str) -> Self {
        Self { live: Live::Console(path), ..self }
    }
    const fn locked(self, why: &'static str) -> Self {
        Self { locked: Some(why), ..self }
    }
    const fn advanced(self) -> Self {
        Self { advanced: true, ..self }
    }

    fn exists_in(&self, version: &str) -> bool {
        self.since.is_none_or(|since| at_least(version, since).unwrap_or(true))
            && self.until.is_none_or(|until| !at_least(version, until).unwrap_or(false))
    }

    fn default_in(&self, version: &str) -> &'static str {
        // The one default that changed.
        if self.key == "white-list" && at_least(version, "26.3") == Some(true) {
            return "true";
        }
        self.default
    }

    /// The value as the file wants it, or why it cannot be.
    fn check(&self, value: &str) -> Result<String> {
        let text = value.trim_end_matches(['\r', '\n']);
        match self.kind {
            Kind::Bool => {
                let lower = text.trim().to_ascii_lowercase();
                ensure!(lower == "true" || lower == "false", "{}: serve sì o no", self.label);
                Ok(lower)
            }
            Kind::Int { min, max } => {
                let n: i64 =
                    text.trim().parse().ok().with_context(|| format!("{}: serve un numero", self.label))?;
                ensure!((min..=max).contains(&n), "{}: deve stare fra {min} e {max}", self.label);
                Ok(n.to_string())
            }
            Kind::Choice { values } => {
                let known = values.iter().any(|(v, _)| *v == text.trim());
                ensure!(known, "{}: scelta sconosciuta", self.label);
                Ok(text.trim().to_owned())
            }
            Kind::Text { max } => {
                ensure!(text.chars().count() <= max, "{}: al massimo {max} caratteri", self.label);
                Ok(text.to_owned())
            }
        }
    }

    /// As the protocol wants it.
    fn typed(&self, value: &str) -> Value {
        match self.kind {
            Kind::Bool => json!(value == "true"),
            Kind::Int { .. } => json!(value.parse::<i64>().unwrap_or_default()),
            _ => json!(value),
        }
    }
}

const BIG: i64 = i32::MAX as i64;
const DIFFICULTY: Kind = Kind::Choice {
    values: &[("peaceful", "Pacifica"), ("easy", "Facile"), ("normal", "Normale"), ("hard", "Difficile")],
};
const GAMEMODE: Kind = Kind::Choice {
    values: &[
        ("survival", "Sopravvivenza"),
        ("creative", "Creativa"),
        ("adventure", "Avventura"),
        ("spectator", "Spettatore"),
    ],
};
const COMPRESSION: Kind = Kind::Choice {
    values: &[("deflate", "Normale"), ("lz4", "Veloce, file più grandi"), ("none", "Nessuna")],
};
const NETWORK: &str = "La decide Cairn: usa la scheda Amici.";
const PROTOCOL: &str = "La gestisce Cairn con \"Modifiche in diretta\".";
const RCON: &str = "Resta spento: Cairn usa la console, che non apre porte.";
const WORLD: &str = "Cambia mondo da \"I miei mondi\", così quello di adesso non si perde.";

const ON_OFF: Kind = Kind::Bool;

/// Keys, defaults and versions from https://minecraft.wiki/w/Server.properties
pub const PROPERTIES: &[Property] = &[
    p(
        "motd",
        "Presentazione",
        "Messaggio nell'elenco dei server",
        Kind::Text { max: 500 },
        "A Minecraft Server",
        "Accetta i colori con §.",
    )
    .live("motd"),
    p("max-players", "Giocatori", "Giocatori al massimo", Kind::Int { min: 0, max: 100_000 }, "20", "")
        .live("max_players"),
    p(
        "white-list",
        "Giocatori",
        "Solo chi è nella whitelist",
        ON_OFF,
        "false",
        "Entrano solo i nomi ammessi.",
    )
    .console("use_allowlist"),
    p("enforce-whitelist", "Giocatori", "Fai uscire chi viene tolto dalla whitelist", ON_OFF, "false", "")
        .live("enforce_allowlist"),
    p("gamemode", "Gioco", "Modalità di gioco", GAMEMODE, "survival", "Per chi entra la prima volta.")
        .console("game_mode"),
    p("force-gamemode", "Gioco", "Rimetti la modalità a ogni ingresso", ON_OFF, "false", "")
        .live("force_game_mode"),
    p("difficulty", "Gioco", "Difficoltà", DIFFICULTY, "easy", "").console("difficulty"),
    p("hardcore", "Gioco", "Hardcore", ON_OFF, "false", "Vale solo per i mondi creati dopo."),
    p("pvp", "Gioco", "I giocatori si possono colpire", ON_OFF, "true", "").until("1.21.9"),
    p("allow-nether", "Gioco", "Nether", ON_OFF, "true", "").until("1.21.9"),
    p("spawn-monsters", "Gioco", "Mostri", ON_OFF, "true", "").until("1.21.9"),
    p("spawn-animals", "Gioco", "Animali", ON_OFF, "true", "").until("1.21.2"),
    p("spawn-npcs", "Gioco", "Villager", ON_OFF, "true", "").until("1.21.2"),
    p("enable-command-block", "Gioco", "Blocchi comandi", ON_OFF, "false", "").until("1.21.9"),
    p(
        "allow-flight",
        "Gioco",
        "Permetti il volo",
        ON_OFF,
        "false",
        "Serve ad alcune mod: senza, chi vola viene espulso.",
    )
    .live("allow_flight"),
    p(
        "spawn-protection",
        "Gioco",
        "Protezione dello spawn (blocchi)",
        Kind::Int { min: 0, max: 10_000 },
        "16",
        "Dentro costruiscono solo gli operatori. 0 la toglie.",
    )
    .live("spawn_protection_radius"),
    p(
        "player-idle-timeout",
        "Giocatori",
        "Espelli chi è fermo (minuti)",
        Kind::Int { min: 0, max: 100_000 },
        "0",
        "0 non espelle nessuno.",
    ),
    p(
        "pause-when-empty-seconds",
        "Prestazioni",
        "Pausa quando non c'è nessuno (secondi)",
        Kind::Int { min: -1, max: BIG },
        "60",
        "-1 non si ferma mai.",
    )
    .since("1.21.2")
    .live("pause_when_empty_seconds"),
    p(
        "view-distance",
        "Prestazioni",
        "Distanza visiva (chunk)",
        Kind::Int { min: 3, max: 32 },
        "10",
        "La scheda Prestazioni la può regolare da sola.",
    )
    .live("view_distance"),
    p(
        "simulation-distance",
        "Prestazioni",
        "Distanza di simulazione (chunk)",
        Kind::Int { min: 3, max: 32 },
        "10",
        "Fin dove si muovono animali e macchine.",
    )
    .since("1.18")
    .live("simulation_distance"),
    p(
        "entity-broadcast-range-percentage",
        "Prestazioni",
        "Visibilità delle creature (%)",
        Kind::Int { min: 10, max: 1000 },
        "100",
        "",
    )
    .since("1.16")
    .live("entity_broadcast_range")
    .advanced(),
    p(
        "network-compression-threshold",
        "Prestazioni",
        "Comprimi i pacchetti da (byte)",
        Kind::Int { min: -1, max: 65_535 },
        "256",
        "-1 non comprime mai.",
    )
    .advanced(),
    p(
        "max-tick-time",
        "Prestazioni",
        "Tempo massimo di un tick (ms)",
        Kind::Int { min: -1, max: i64::MAX },
        "60000",
        "Oltre, il server si chiude da solo. -1 lo evita.",
    )
    .advanced(),
    p(
        "sync-chunk-writes",
        "Prestazioni",
        "Scrittura sicura del mondo",
        ON_OFF,
        "true",
        "Protegge i dati se il computer si spegne di colpo.",
    )
    .since("1.16")
    .advanced(),
    p("region-file-compression", "Prestazioni", "Compressione del mondo", COMPRESSION, "deflate", "")
        .since("1.20.5")
        .advanced(),
    p(
        "max-chained-neighbor-updates",
        "Prestazioni",
        "Aggiornamenti a catena",
        Kind::Int { min: -1, max: BIG },
        "1000000",
        "",
    )
    .since("1.19")
    .advanced(),
    p("use-native-transport", "Prestazioni", "Rete ottimizzata su Linux", ON_OFF, "true", "").advanced(),
    p(
        "online-mode",
        "Sicurezza",
        "Solo account Minecraft veri",
        ON_OFF,
        "true",
        "Senza, chiunque entra con qualsiasi nome: il server resta chiuso su questo computer.",
    ),
    p(
        "enforce-secure-profile",
        "Sicurezza",
        "Chiedi la firma dei messaggi",
        ON_OFF,
        "true",
        "Il crossplay con Bedrock la spegne.",
    )
    .since("1.19")
    .advanced(),
    p("prevent-proxy-connections", "Sicurezza", "Rifiuta VPN e proxy", ON_OFF, "false", "").advanced(),
    p("hide-online-players", "Sicurezza", "Nascondi chi è collegato", ON_OFF, "false", "")
        .since("1.18")
        .live("hide_online_players"),
    p("enable-status", "Sicurezza", "Mostra il server come acceso nell'elenco", ON_OFF, "true", "")
        .since("1.16")
        .live("status_replies"),
    p("enable-legacy-status", "Sicurezza", "Rispondi ai giochi prima della 1.7", ON_OFF, "true", "")
        .since("26.4")
        .advanced(),
    p("log-ips", "Sicurezza", "Scrivi gli indirizzi IP nei registri", ON_OFF, "true", "").since("1.20.2"),
    p("accepts-transfers", "Sicurezza", "Accetta giocatori mandati da altri server", ON_OFF, "false", "")
        .since("1.20.5")
        .live("accept_transfers")
        .advanced(),
    p(
        "allowed-connection-ids",
        "Sicurezza",
        "Codici di accesso nell'indirizzo",
        Kind::Text { max: 2000 },
        "",
        "",
    )
    .since("26.4")
    .advanced(),
    p(
        "rate-limit",
        "Sicurezza",
        "Pacchetti al secondo per giocatore",
        Kind::Int { min: 0, max: BIG },
        "0",
        "0 non mette limiti.",
    )
    .since("1.16.2")
    .advanced(),
    p(
        "chat-spam-threshold-seconds",
        "Sicurezza",
        "Limite ai messaggi ripetuti",
        Kind::Int { min: 0, max: BIG },
        "10",
        "0 lo toglie.",
    )
    .since("26.2")
    .advanced(),
    p(
        "command-spam-threshold-seconds",
        "Sicurezza",
        "Limite ai comandi ripetuti",
        Kind::Int { min: 0, max: BIG },
        "10",
        "0 lo toglie.",
    )
    .since("26.2")
    .advanced(),
    p(
        "key-rotation-period-seconds",
        "Sicurezza",
        "Rinnovo delle chiavi (secondi)",
        Kind::Int { min: 0, max: BIG },
        "60",
        "",
    )
    .since("26.4")
    .advanced(),
    p("op-permission-level", "Sicurezza", "Livello degli operatori", Kind::Int { min: 0, max: 4 }, "4", "")
        .live("operator_user_permission_level")
        .advanced(),
    p(
        "function-permission-level",
        "Sicurezza",
        "Livello delle funzioni",
        Kind::Int { min: 1, max: 4 },
        "2",
        "",
    )
    .advanced(),
    p(
        "enable-code-of-conduct",
        "Presentazione",
        "Regolamento da accettare",
        ON_OFF,
        "false",
        "I testi vanno nella cartella codeofconduct.",
    )
    .since("1.21.9")
    .advanced(),
    p("bug-report-link", "Presentazione", "Pagina per segnalare problemi", Kind::Text { max: 500 }, "", "")
        .since("1.21")
        .advanced(),
    p("status-contact-details", "Presentazione", "Contatto dei gestori", Kind::Text { max: 500 }, "", "")
        .since("26.4")
        .advanced(),
    p("resource-pack", "Presentazione", "Pacchetto di risorse (indirizzo)", Kind::Text { max: 2000 }, "", ""),
    p("resource-pack-sha1", "Presentazione", "Impronta SHA-1 del pacchetto", Kind::Text { max: 40 }, "", "")
        .advanced(),
    p("resource-pack-id", "Presentazione", "UUID del pacchetto", Kind::Text { max: 36 }, "", "")
        .since("1.20.3")
        .advanced(),
    p("resource-pack-prompt", "Presentazione", "Messaggio del pacchetto", Kind::Text { max: 2000 }, "", "")
        .since("1.17")
        .advanced(),
    p("require-resource-pack", "Presentazione", "Pacchetto obbligatorio", ON_OFF, "false", "").since("1.17"),
    p("level-seed", "Mondo", "Seed", Kind::Text { max: 200 }, "", "").locked(WORLD),
    p("level-name", "Mondo", "Cartella del mondo", Kind::Text { max: 200 }, "world", "").locked(WORLD),
    p(
        "level-type",
        "Mondo",
        "Tipo di mondo",
        Kind::Text { max: 200 },
        "minecraft:normal",
        "Vale solo per i mondi creati dopo.",
    )
    .advanced(),
    p(
        "generator-settings",
        "Mondo",
        "Opzioni del tipo di mondo",
        Kind::Text { max: 10_000 },
        "{}",
        "Vale solo per i mondi creati dopo.",
    )
    .advanced(),
    p(
        "generate-structures",
        "Mondo",
        "Villaggi e strutture",
        ON_OFF,
        "true",
        "Solo nelle zone ancora da esplorare.",
    ),
    p(
        "max-world-size",
        "Mondo",
        "Raggio massimo (blocchi)",
        Kind::Int { min: 1, max: 29_999_984 },
        "29999984",
        "",
    )
    .advanced(),
    p("initial-enabled-packs", "Mondo", "Datapack iniziali", Kind::Text { max: 2000 }, "vanilla", "")
        .since("1.19.3")
        .advanced(),
    p("initial-disabled-packs", "Mondo", "Datapack esclusi all'inizio", Kind::Text { max: 2000 }, "", "")
        .since("1.19.3")
        .advanced(),
    p("server-ip", "Rete", "Indirizzo di ascolto", Kind::Text { max: 100 }, "", "").locked(NETWORK),
    p("server-port", "Rete", "Porta", Kind::Int { min: 1, max: 65_534 }, "25565", "").locked(NETWORK),
    p(
        "broadcast-console-to-ops",
        "Rete",
        "Mostra agli operatori i comandi della console",
        ON_OFF,
        "true",
        "",
    )
    .advanced(),
    p("enable-query", "Rete", "Query", ON_OFF, "false", "").locked(NETWORK).advanced(),
    p("query.port", "Rete", "Porta della query", Kind::Int { min: 1, max: 65_534 }, "25565", "")
        .locked(NETWORK)
        .advanced(),
    p("enable-rcon", "Rete", "RCON", ON_OFF, "false", "").locked(RCON).advanced(),
    p("rcon.port", "Rete", "Porta di RCON", Kind::Int { min: 1, max: 65_534 }, "25575", "")
        .locked(RCON)
        .advanced(),
    p("rcon.password", "Rete", "Password di RCON", Kind::Text { max: 200 }, "", "").locked(RCON).advanced(),
    p("broadcast-rcon-to-ops", "Rete", "Mostra agli operatori i comandi di RCON", ON_OFF, "true", "")
        .locked(RCON)
        .advanced(),
    p("enable-jmx-monitoring", "Rete", "Misure JMX", ON_OFF, "false", "").since("1.16").advanced(),
    p(
        "status-heartbeat-interval",
        "Rete",
        "Segnale periodico del protocollo",
        Kind::Int { min: 0, max: BIG },
        "0",
        "",
    )
    .since(SINCE)
    .locked(PROTOCOL)
    .advanced(),
    p(
        "text-filtering-config",
        "Rete",
        "Filtro della chat",
        Kind::Text { max: 2000 },
        "",
        "Usato solo da Realms.",
    )
    .since("1.16.4")
    .advanced(),
    p("text-filtering-version", "Rete", "Versione del filtro", Kind::Int { min: 0, max: 1 }, "0", "")
        .since("1.21.2")
        .advanced(),
];

/// `None` for snapshots, which have no place in the order.
pub(crate) fn at_least(version: &str, wanted: &str) -> Option<bool> {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    Some(parts(version).filter(|p| p.len() >= 2)? >= parts(wanted)?)
}

fn property(key: &str) -> Option<&'static Property> {
    PROPERTIES.iter().find(|p| p.key == key)
}

fn is_protocol(key: &str) -> bool {
    key.starts_with("management-server")
}

/// What Cairn remembers about the properties of one server.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Memory {
    /// The user allowed live changes through Minecraft's own protocol.
    management: bool,
    /// Good for the run that is on; new at every start.
    port: u16,
    secret: String,
    /// Written before the next start.
    pending: BTreeMap<String, String>,
    /// What the server read when it started, and was told since.
    active: BTreeMap<String, String>,
}

/// Every key of the file with its value in plain text; the last line wins.
fn all_values(properties: &str) -> BTreeMap<String, String> {
    properties
        .lines()
        .filter_map(guard::entry)
        .map(|(key, value)| (guard::unescape(key), guard::unescape(value)))
        .collect()
}

/// What the console says once a command worked, or had nothing to do.
fn console_order(key: &str, value: &str) -> Option<(String, [&'static str; 2])> {
    Some(match (key, value) {
        ("difficulty", _) => (
            format!("difficulty {value}"),
            ["The difficulty has been set to", "The difficulty did not change"],
        ),
        ("gamemode", _) => (
            format!("defaultgamemode {value}"),
            ["The default game mode is now", "The default game mode is now"],
        ),
        ("white-list", "true") => {
            ("whitelist on".into(), ["Whitelist is now turned on", "Whitelist is already turned on"])
        }
        ("white-list", _) => {
            ("whitelist off".into(), ["Whitelist is now turned off", "Whitelist is already turned off"])
        }
        _ => return None,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetParams {
    instance_id: String,
    changes: BTreeMap<String, String>,
    /// The user read what happens to inventories when `online-mode` changes.
    #[serde(default)]
    identities: bool,
}

impl Manager {
    fn memory(&self, id: &str) -> Memory {
        std::fs::read(self.home(id).join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_memory(&self, id: &str, memory: &Memory) -> Result<()> {
        // It holds a secret: only the user may read it.
        Ok(self.platform.write_private(&self.home(id).join(FILE), &serde_json::to_vec(memory)?)?)
    }

    /// Writes what was waiting, and opens or closes the protocol. Called by
    /// `start` before the checks on what the file says.
    pub(crate) fn prepare_properties(&self, spec: &InstanceSpec) -> Result<()> {
        let Some(server) = &spec.server else { return Ok(()) };
        let home = self.home(&spec.id);
        let Some(before) = guard::read_for_edit(&home)? else { return Ok(()) };
        let mut memory = self.memory(&spec.id);
        let mut text = before.clone();
        for (key, value) in std::mem::take(&mut memory.pending) {
            let old = guard::value(&text, &key).map(guard::unescape).unwrap_or_default();
            if old != value {
                text = guard::replace_value(&text, &key, &guard::escape(&value));
                self.audit(&spec.id, &key, &old, &value)?;
            }
        }
        memory.port = 0;
        memory.secret.clear();
        if memory.management && at_least(&server.version, SINCE) != Some(false) {
            // Closed again at once: Minecraft takes it a moment later.
            memory.port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
            memory.secret = random_hex(20)?;
            let port = memory.port.to_string();
            for (key, value) in [
                ("management-server-enabled", "true"),
                ("management-server-host", "127.0.0.1"),
                ("management-server-port", &port),
                ("management-server-secret", &memory.secret),
                ("management-server-tls-enabled", "false"),
            ] {
                text = guard::replace_value(&text, key, value);
            }
        } else if guard::value(&text, "management-server-enabled").is_some_and(|v| v != "false") {
            text = guard::replace_value(&text, "management-server-enabled", "false");
        }
        if text != before {
            guard::write(&home, &text)?;
        }
        self.save_memory(&spec.id, &memory)
    }

    /// Called by `start` once the file is final.
    pub(crate) fn remember_properties(&self, id: &str) -> Result<()> {
        let mut memory = self.memory(id);
        memory.active = all_values(&guard::read(&self.home(id))?.unwrap_or_default());
        memory.active.retain(|key, _| !is_protocol(key) && !key.starts_with("rcon."));
        self.save_memory(id, &memory)
    }

    async fn management(&self, memory: &Memory) -> Option<Management> {
        if memory.port == 0 || memory.secret.is_empty() {
            return None;
        }
        Management::connect(memory.port, &memory.secret).await.ok()
    }

    pub async fn properties(&self, id: &str) -> Result<Value> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let text = guard::read(&self.home(id))?;
        let saved = all_values(text.as_deref().unwrap_or_default());
        let running = self.ask(id, Action::Status).await.is_some();
        let mut memory = self.memory(id);
        let mut protocol = if running { self.management(&memory).await } else { None };
        if let Some(server) = &mut protocol {
            for p in PROPERTIES {
                let (Live::Protocol(path) | Live::Console(path)) = p.live else { continue };
                // The server is the one that knows; a refusal leaves what we had.
                if let Ok(value) = server.call(&format!("serversettings/{path}"), None).await {
                    let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
                    memory.active.insert(p.key.into(), value);
                }
            }
        }
        let plugin = running && self.admin_client(id).await.is_ok();
        let mut views: Vec<Value> = PROPERTIES
            .iter()
            .filter(|p| p.exists_in(&server.version))
            .map(|p| {
                let default = p.default_in(&server.version);
                let secret = p.key == "rcon.password";
                let shown = |value: Option<&String>| value.filter(|_| !secret).cloned();
                let live = match p.live {
                    Live::Console(_) => true,
                    Live::Protocol(_) => protocol.is_some() || (plugin && PLUGIN.contains(&p.key)),
                    Live::No => false,
                };
                json!({
                    "key": p.key, "group": p.group, "label": p.label, "hint": p.hint, "kind": p.kind,
                    "default": default, "advanced": p.advanced, "locked": p.locked,
                    "live": live && running,
                    "canBeLive": p.live != Live::No,
                    "saved": shown(saved.get(p.key)),
                    "active": running.then(|| shown(memory.active.get(p.key)).unwrap_or_else(|| default.into())),
                    "pending": memory.pending.get(p.key),
                })
            })
            .collect();
        // Keys of mods, of other versions or misspelt: shown and kept as they are.
        let known =
            |key: &str| property(key).is_some_and(|p| p.exists_in(&server.version)) || is_protocol(key);
        views.extend(saved.iter().filter(|(key, _)| !known(key)).map(|(key, value)| {
            json!({
                "key": key, "group": "Altre", "label": key, "hint": "Cairn non la conosce in questa versione.",
                "kind": Kind::Text { max: 10_000 }, "default": null, "advanced": true, "locked": null,
                "live": false, "canBeLive": false, "saved": value,
                "active": running.then(|| memory.active.get(key)), "pending": memory.pending.get(key),
            })
        }));
        Ok(json!({
            "properties": views,
            "running": running,
            "fileMissing": text.is_none(),
            "management": {
                "available": at_least(&server.version, SINCE) != Some(false),
                "enabled": memory.management,
                "connected": protocol.is_some(),
            },
        }))
    }

    /// Opens the protocol from the next start on, or closes it.
    pub async fn set_management(&self, id: &str, enabled: bool) -> Result<()> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        ensure!(
            !enabled || at_least(&server.version, SINCE) != Some(false),
            "le modifiche in diretta di Minecraft ci sono dalla versione {SINCE}"
        );
        let _guard = self.transition.lock().await;
        let mut memory = self.memory(id);
        memory.management = enabled;
        self.save_memory(id, &memory)?;
        self.audit(id, "management", &(!enabled).to_string(), &enabled.to_string())
    }

    /// Checks every change before making any.
    fn check_changes(
        &self,
        params: &SetParams,
        version: &str,
        saved: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>> {
        ensure!(!params.changes.is_empty(), "non c'è niente da cambiare");
        let mut good = BTreeMap::new();
        for (key, value) in &params.changes {
            let value = match property(key).filter(|p| p.exists_in(version)) {
                Some(p) => {
                    if let Some(why) = p.locked {
                        bail!("{}: {why}", p.label);
                    }
                    p.check(value)?
                }
                // Only keys that are already there: a new one would be a typo.
                None if saved.contains_key(key) && !is_protocol(key) => {
                    ensure!(value.chars().count() <= 10_000, "{key}: testo troppo lungo");
                    value.clone()
                }
                None => bail!("{key} non esiste nella versione {version}"),
            };
            good.insert(key.clone(), value);
        }
        Ok(good)
    }

    pub async fn set_properties(self: &Arc<Self>, params: SetParams) -> Result<Value> {
        let id = params.instance_id.clone();
        let server = self.spec(&id)?.server.context("this instance is not a Minecraft server")?;
        let home = self.home(&id);
        let text = guard::read_for_edit(&home)?.context("server.properties is missing or not valid UTF-8")?;
        let saved = all_values(&text);
        let mut changes = self.check_changes(&params, &server.version, &saved)?;
        let current = |key: &str| {
            let default = property(key).map_or("", |p| p.default_in(&server.version));
            saved.get(key).map_or(default, String::as_str).to_owned()
        };
        if let Some(online) = changes.get("online-mode").filter(|v| **v != current("online-mode")) {
            // Players get another identity: their things stay under the old one.
            ensure!(params.identities, "conferma necessaria: cambia l'identità dei giocatori");
            ensure!(self.ask(&id, Action::Status).await.is_none(), "ferma prima il server");
            ensure!(
                online == "true" || !server.lan,
                "chiudi prima il server alla rete: senza account veri entrerebbe chiunque"
            );
        }

        let busy = {
            let _guard = self.transition.lock().await;
            match self.ask(&id, Action::Status).await {
                None => Some(self.claim(&id, true)?),
                Some(_) => None,
            }
        };
        let mut outcome = BTreeMap::new();
        if let Some(busy) = busy {
            changes.retain(|key, value| current(key) != *value || !saved.contains_key(key));
            self.back_up_before_change(&busy, "prima di cambiare le impostazioni").await?;
            // Read again: the backup took a while.
            let fresh =
                guard::read_for_edit(&home)?.context("server.properties is missing or not valid UTF-8")?;
            ensure!(fresh == text, "il file è cambiato nel frattempo: riaprilo");
            let mut new = text.clone();
            for (key, value) in &changes {
                new = guard::replace_value(&new, key, &guard::escape(value));
                outcome.insert(key.clone(), json!({ "state": "saved" }));
            }
            guard::write(&home, &new)?;
            if let Err(e) = guard::ensure_safe_to_expose(&home, server.lan) {
                guard::write(&home, &text)?;
                return Err(e);
            }
            for (key, value) in &changes {
                self.audit(&id, key, &current(key), value)?;
            }
            let mut memory = self.memory(&id);
            memory.pending.retain(|key, _| !params.changes.contains_key(key));
            self.save_memory(&id, &memory)?;
            return Ok(json!(outcome));
        }

        let memory = self.memory(&id);
        let mut protocol = self.management(&memory).await;
        let mut learned = Vec::new();
        for (key, value) in changes {
            let told = self.tell(&id, &key, &value, protocol.as_mut()).await;
            let live = matches!(told, Ok(true));
            let state = match told {
                Ok(true) => {
                    let before = memory.active.get(&key).cloned().unwrap_or_else(|| current(&key));
                    self.audit(&id, &key, &before, &value)?;
                    json!({ "state": "live" })
                }
                Ok(false) => json!({ "state": "restart" }),
                Err(e) => json!({ "state": "restart", "problem": format!("{e:#}") }),
            };
            outcome.insert(key.clone(), state);
            learned.push((key, value, live));
        }
        // Telling took a while: what others wrote meanwhile must survive.
        let _guard = self.transition.lock().await;
        let mut memory = self.memory(&id);
        let file = all_values(&guard::read(&home)?.unwrap_or_default());
        for (key, value, live) in learned {
            if live {
                memory.active.insert(key.clone(), value.clone());
            }
            // Also after a live change, unless the server saved it by itself.
            if file.get(&key) == Some(&value) {
                memory.pending.remove(&key);
            } else {
                memory.pending.insert(key, value);
            }
        }
        self.save_memory(&id, &memory)?;
        Ok(json!(outcome))
    }

    /// Changes a running server and makes sure it did. `false` when this
    /// setting only counts from the next start.
    async fn tell(
        &self,
        id: &str,
        key: &str,
        value: &str,
        protocol: Option<&mut Management>,
    ) -> Result<bool> {
        let Some(p) = property(key) else { return Ok(false) };
        let (Live::Protocol(path) | Live::Console(path)) = p.live else { return Ok(false) };
        if let Some(server) = protocol {
            let wanted = p.typed(value);
            server.call(&format!("serversettings/{path}/set"), Some(wanted.clone())).await?;
            let now = server.call(&format!("serversettings/{path}"), None).await?;
            ensure!(now == wanted, "il server è rimasto a {now}");
            return Ok(true);
        }
        if PLUGIN.contains(&key) {
            if let Ok(plugin) = self.admin_client(id).await {
                plugin.call("settings.set", &json!({ "key": key, "value": value }), None).await?;
                return Ok(true);
            }
        }
        let (Live::Console(_), Some((order, answers))) = (p.live, console_order(key, value)) else {
            return Ok(false);
        };
        self.command_and_wait(id, order, &answers).await?;
        Ok(true)
    }

    /// Sends a console command and waits for a line that confirms it.
    pub(crate) async fn command_and_wait(&self, id: &str, order: String, answers: &[&str]) -> Result<String> {
        let log = self.log_path(id);
        let mut from = std::fs::metadata(&log).map_or(0, |m| m.len());
        self.command(id, order).await?;
        let deadline = Instant::now() + CONFIRM;
        while Instant::now() < deadline {
            let (lines, next) = crate::instances::read_lines(&log, from)?;
            from = next;
            for line in &lines {
                // Only what the server itself says, never a player's message.
                let Some((prefix, text)) = crate::metrics::split_line(line) else { continue };
                if prefix.ends_with("INFO") && answers.iter().any(|a| text.starts_with(a)) {
                    return Ok(text.to_owned());
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        bail!("il server non ha confermato")
    }

    /// Drops a change that was waiting for the next start.
    pub async fn forget_property(&self, id: &str, key: &str) -> Result<()> {
        self.spec(id)?;
        let _guard = self.transition.lock().await;
        let mut memory = self.memory(id);
        ensure!(memory.pending.remove(key).is_some(), "non c'è niente in attesa");
        self.save_memory(id, &memory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_consistent() {
        for (i, p) in PROPERTIES.iter().enumerate() {
            assert!(PROPERTIES[..i].iter().all(|o| o.key != p.key), "{}", p.key);
            assert_eq!(p.check(p.default).unwrap(), p.default, "{}", p.key);
        }
    }

    /// The Android app edits the same file without this engine: it gets the
    /// list from here. `CAIRN_WRITE_LIST=1 cargo test -p cairn-daemon android`
    #[test]
    fn android_has_the_same_list() {
        let list: Vec<Value> = PROPERTIES
            .iter()
            .map(|p| {
                json!({ "key": p.key, "group": p.group, "label": p.label, "hint": p.hint, "kind": p.kind,
                    "default": p.default, "since": p.since, "until": p.until, "locked": p.locked.is_some(),
                    "advanced": p.advanced })
            })
            .collect();
        let text = serde_json::to_string_pretty(&list).unwrap() + "\n";
        let asset = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/android/app/src/main/resources/cairn/properties.json"
        );
        if std::env::var_os("CAIRN_WRITE_LIST").is_some() {
            std::fs::create_dir_all(std::path::Path::new(file).parent().unwrap()).unwrap();
            std::fs::write(file, &text).unwrap();
        }
        let there = std::fs::read_to_string(file).unwrap_or_default().replace("\r\n", "\n");
        assert!(there == text, "run it again with CAIRN_WRITE_LIST=1");
    }

    #[test]
    fn versions_decide_what_exists() {
        let exists = |key: &str, version: &str| property(key).unwrap().exists_in(version);
        assert!(exists("pvp", "1.21.8") && !exists("pvp", "1.21.9") && !exists("pvp", "26.3"));
        assert!(!exists("log-ips", "1.20.1") && exists("log-ips", "1.20.2"));
        assert!(exists("enable-legacy-status", "26.4.1") && !exists("enable-legacy-status", "26.3"));
        // A snapshot is not compared: better to show a key too many.
        assert!(exists("log-ips", "25w41a") && exists("pvp", "25w41a"));
        let whitelist = property("white-list").unwrap();
        assert_eq!((whitelist.default_in("26.2"), whitelist.default_in("26.3")), ("false", "true"));
    }

    #[test]
    fn values_are_checked() {
        let check = |key: &str, value: &str| property(key).unwrap().check(value);
        assert_eq!(check("white-list", " TRUE ").unwrap(), "true");
        assert_eq!(check("view-distance", "012").unwrap(), "12");
        for (key, bad) in
            [("view-distance", "33"), ("view-distance", "x"), ("difficulty", "extreme"), ("pvp", "si")]
        {
            assert!(check(key, bad).is_err(), "{key}={bad}");
        }
        assert_eq!(property("max-players").unwrap().typed("5"), json!(5));
    }

    #[test]
    fn every_console_setting_has_its_order() {
        for p in PROPERTIES.iter().filter(|p| matches!(p.live, Live::Console(_))) {
            assert!(console_order(p.key, p.default).is_some(), "{}", p.key);
        }
    }
}
