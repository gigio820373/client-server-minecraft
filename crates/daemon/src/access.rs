//! Who can really get into a server: the settings that are in force, the
//! proxies it believes and the other ways in. Nothing is changed here.
//!
//! Being let in (`online-mode`), being allowed in (whitelist) and what one may
//! do once inside (operators) are three different things, reported as such.

use crate::{guard, instances::Manager};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use yaml_rust2::{Yaml, YamlLoader};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
enum Level {
    Danger,
    Warning,
    Good,
}

#[derive(Debug, Serialize)]
struct Finding {
    level: Level,
    title: &'static str,
    detail: String,
}

/// What Paper and Spigot are told about a proxy in front of them.
#[derive(Debug, Default, PartialEq)]
struct Proxies {
    /// Legacy forwarding: whoever connects says who they are, unsigned.
    bungee: bool,
    velocity: bool,
    /// Modern forwarding is signed with this.
    velocity_secret: bool,
}

fn yaml(path: &Path) -> Option<Yaml> {
    let text = std::fs::read_to_string(path).ok()?;
    YamlLoader::load_from_str(&text).ok()?.into_iter().next()
}

fn proxies(home: &Path) -> Proxies {
    let on = |value: &Yaml| value.as_bool() == Some(true);
    let mut found = Proxies::default();
    if let Some(spigot) = yaml(&home.join("spigot.yml")) {
        found.bungee = on(&spigot["settings"]["bungeecord"]);
    }
    // `paper-global.yml` from 1.19, `paper.yml` before.
    let paper = yaml(&home.join("config/paper-global.yml"))
        .map(|p| p["proxies"]["velocity"].clone())
        .or_else(|| yaml(&home.join("paper.yml")).map(|p| p["settings"]["velocity-support"].clone()));
    if let Some(velocity) = paper {
        found.velocity = on(&velocity["enabled"]);
        found.velocity_secret = velocity["secret"].as_str().is_some_and(|s| !s.trim().is_empty());
    }
    found
}

/// Whether anyone who reaches the port can say they are somebody else, because
/// the server believes a proxy that need not be there.
pub(crate) fn believes_anyone(home: &Path) -> Option<&'static str> {
    let found = proxies(home);
    if found.bungee {
        return Some(
            "spigot.yml accetta l'identità da un proxy BungeeCord senza firma (settings.bungeecord)",
        );
    }
    (found.velocity && !found.velocity_secret)
        .then_some("Paper accetta un proxy Velocity ma manca la chiave segreta (proxies.velocity.secret)")
}

fn is_on(properties: &str, key: &str, default: bool) -> bool {
    guard::value(properties, key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
}

fn has_plugin(home: &Path, name: &str) -> bool {
    std::fs::read_dir(home.join("plugins")).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let file = e.file_name().to_string_lossy().to_lowercase();
            file.ends_with(".jar") && file.starts_with(name)
        })
    })
}

fn examine(home: &Path, lan: bool, whitelist_default: bool) -> Result<Vec<Finding>> {
    let mut all = Vec::new();
    let mut say = |level, title, detail: String| all.push(Finding { level, title, detail });
    let properties = guard::read(home)?.unwrap_or_default();
    let offline = guard::is_offline(&properties);
    let ip = guard::value(&properties, "server-ip").unwrap_or_default();
    let exposed = lan || !matches!(ip, "127.0.0.1" | "localhost" | "::1");

    let times = properties.lines().filter_map(guard::entry).filter(|(k, _)| *k == "online-mode").count();
    if times > 1 {
        say(Level::Warning, "online-mode scritto più volte", "Minecraft usa l'ultima riga del file.".into());
    }
    match (offline, exposed) {
        (false, _) => {
            say(Level::Good, "Account verificati", "Entra solo chi ha un account Minecraft vero.".into())
        }
        (true, false) => say(
            Level::Warning,
            "Account non verificati",
            "Chiunque può usare qualsiasi nome, ma il server si raggiunge solo da questo computer. \
             Attenzione ai tunnel: playit e Tailscale lo raggiungono lo stesso."
                .into(),
        ),
        (true, true) => say(
            Level::Danger,
            "Account non verificati e server aperto",
            "Chiunque può entrare con il nome di un altro, operatori compresi. Cairn non lo avvia così."
                .into(),
        ),
    }
    let found = proxies(home);
    if let Some(why) = believes_anyone(home) {
        say(
            if exposed { Level::Danger } else { Level::Warning },
            "Identità decise da un proxy",
            format!("{why}. Chi raggiunge questa porta senza passare dal proxy può fingersi chiunque."),
        );
    } else if found.velocity {
        say(
            Level::Good,
            "Proxy Velocity con firma",
            "Le identità sono firmate con la chiave segreta.".into(),
        );
    }
    if has_plugin(home, "floodgate") {
        say(
            Level::Good,
            "Giocatori Bedrock",
            "Floodgate verifica gli account Xbox. Tieni segreto plugins/floodgate/key.pem: chi lo ha può \
             fingersi un giocatore Bedrock."
                .into(),
        );
    } else if has_plugin(home, "geyser") {
        say(
            Level::Warning,
            "Geyser senza Floodgate",
            "I giocatori Bedrock devono usare un account Java. Se Geyser è in modalità offline nessuno li verifica."
                .into(),
        );
    }
    if is_on(&properties, "white-list", whitelist_default) {
        say(Level::Good, "Whitelist attiva", "Decide chi può entrare, non se è davvero lui.".into());
    } else if exposed {
        say(Level::Warning, "Whitelist spenta", "Chiunque conosca l'indirizzo può entrare.".into());
    }
    if is_on(&properties, "enable-rcon", false) {
        say(Level::Danger, "RCON acceso", "Dà la console a chi ha la password, senza cifratura.".into());
    }
    let ops = std::fs::read(home.join("ops.json")).ok();
    let ops = ops.and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    if let Some(ops) = ops.as_ref().and_then(Value::as_array).filter(|o| !o.is_empty()) {
        let names: Vec<&str> = ops.iter().filter_map(|o| o["name"].as_str()).take(20).collect();
        say(
            if offline { Level::Warning } else { Level::Good },
            "Operatori",
            format!("Possono comandare il server: {}.", names.join(", ")),
        );
    }
    all.sort_by_key(|f| f.level);
    Ok(all)
}

impl Manager {
    pub fn access(&self, id: &str) -> Result<Value> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let whitelist = crate::properties::at_least(&server.version, "26.3") == Some(true);
        Ok(json!(examine(&self.home(id), server.lan, whitelist)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_what_lets_strangers_in() {
        let home = std::env::temp_dir().join(format!("cairn-access-{}", std::process::id()));
        fs::create_dir_all(home.join("config")).unwrap();
        fs::create_dir_all(home.join("plugins")).unwrap();
        let put = |file: &str, text: &str| fs::write(home.join(file), text).unwrap();
        let worst = |lan: bool| {
            let all = examine(&home, lan, false).unwrap();
            (all[0].level, all[0].title)
        };
        put("server.properties", "online-mode=true\nserver-ip=\nwhite-list=true\n");
        assert_eq!(worst(true).0, Level::Good);
        assert!(guard::ensure_safe_to_expose(&home, true).is_ok());

        // Unsigned forwarding makes `online-mode=true` worthless.
        put("spigot.yml", "settings:\n  bungeecord: true\n");
        assert_eq!(worst(true), (Level::Danger, "Identità decise da un proxy"));
        assert!(guard::ensure_safe_to_expose(&home, true).is_err());
        put("spigot.yml", "settings:\n  bungeecord: false\n");

        put("config/paper-global.yml", "proxies:\n  velocity:\n    enabled: true\n    secret: ''\n");
        assert!(believes_anyone(&home).is_some());
        put("config/paper-global.yml", "proxies:\n  velocity:\n    enabled: true\n    secret: abc\n");
        assert!(believes_anyone(&home).is_none());

        put("server.properties", "online-mode=true\nonline-mode=false\nserver-ip=127.0.0.1\n");
        put("ops.json", r#"[{"name":"Gigi"}]"#);
        let titles: Vec<_> = examine(&home, false, false).unwrap().into_iter().map(|f| f.title).collect();
        assert!(
            titles.contains(&"online-mode scritto più volte") && titles.contains(&"Account non verificati")
        );
        assert!(titles.contains(&"Operatori"));
        fs::remove_dir_all(home).unwrap();
    }
}
