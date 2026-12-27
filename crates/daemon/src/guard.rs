//! What `server.properties` really says, compared with what Cairn believes:
//! the offline-mode guardrail and the changes made outside Cairn.

use crate::{instances::Manager, servers::bind_ip, tuning::State};
use anyhow::{bail, ensure, Context, Result};
use cairn_adaptive_tuner::{Mode, SIMULATION, VIEW};
use cairn_protocol::shim::Action;
use serde::Serialize;
use serde_json::{json, Value};
use std::{io, path::Path};

/// Key of a `.properties` line, with its value. Comments have none.
pub(crate) fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    if line.is_empty() || line.starts_with(['#', '!']) {
        return None;
    }
    let end = line.find(|c: char| c == '=' || c == ':' || c.is_whitespace()).unwrap_or(line.len());
    let (key, rest) = line.split_at(end);
    let rest = rest.trim_start();
    let value = rest.strip_prefix(['=', ':']).unwrap_or(rest);
    Some((key, value.trim()))
}

/// The last occurrence wins, as it does in Java.
pub(crate) fn value<'a>(properties: &'a str, wanted: &str) -> Option<&'a str> {
    properties.lines().filter_map(entry).filter(|(k, _)| *k == wanted).map(|(_, v)| v).next_back()
}

pub(crate) fn set_value(properties: &str, key: &str, new: &str) -> String {
    let mut out: String = properties
        .lines()
        .filter(|l| entry(l).is_none_or(|(k, _)| k != key))
        .map(|l| format!("{l}\n"))
        .collect();
    out.push_str(&format!("{key}={new}\n"));
    out
}

/// Java's escapes, which older servers use for every letter outside ASCII.
pub(crate) fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut units: Vec<u16> = Vec::new();
    let mut letters = raw.chars();
    while let Some(letter) = letters.next() {
        let mut plain = letter;
        if letter == '\\' {
            plain = match letters.next() {
                Some('u') => {
                    let digits: String = letters.by_ref().take(4).collect();
                    // Letters outside the basic plane come as two escapes in a row.
                    if let Ok(unit) = u16::from_str_radix(&digits, 16) {
                        units.push(unit);
                    }
                    continue;
                }
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('f') => '\u{c}',
                Some(other) => other,
                None => break,
            };
        }
        out.push_str(&String::from_utf16_lossy(&units));
        units.clear();
        out.push(plain);
    }
    out.push_str(&String::from_utf16_lossy(&units));
    out
}

/// A value that every version reads back as written, whatever encoding it
/// expects the file to have.
pub(crate) fn escape(plain: &str) -> String {
    let mut out = String::with_capacity(plain.len());
    for (i, letter) in plain.chars().enumerate() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' ' if i == 0 => out.push_str("\\ "),
            ' '..='~' => out.push(letter),
            other => {
                for unit in other.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
        }
    }
    out
}

/// Replaces the file whole or not at all.
pub(crate) fn write(home: &Path, properties: &str) -> Result<()> {
    let path = home.join("server.properties");
    let temporary = home.join(format!(".cairn-{}", crate::instances::random_hex(6)?));
    std::fs::write(&temporary, properties)?;
    std::fs::rename(&temporary, &path).inspect_err(|_| drop(std::fs::remove_file(&temporary)))?;
    Ok(())
}

/// Changes a key where it is, keeping comments and order; adds it at the end
/// if missing. `new` is already escaped. Repeated lines, which Java would
/// ignore anyway, go.
pub(crate) fn replace_value(properties: &str, key: &str, new: &str) -> String {
    let last = properties.lines().filter(|l| entry(l).is_some_and(|(k, _)| k == key)).count();
    let (mut out, mut seen) = (String::with_capacity(properties.len() + 32), 0);
    for line in properties.lines() {
        if entry(line).is_some_and(|(k, _)| k == key) {
            seen += 1;
            if seen == last {
                out.push_str(&format!("{key}={new}\n"));
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if last == 0 {
        out.push_str(&format!("{key}={new}\n"));
    }
    out
}

/// `None` when the server has not written the file yet.
pub(crate) fn read(home: &Path) -> Result<Option<String>> {
    match std::fs::read(home.join("server.properties")) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("reading server.properties"),
    }
}

/// Like `read`, but `None` for a file that a rewrite would damage.
pub(crate) fn read_for_edit(home: &Path) -> Result<Option<String>> {
    match std::fs::read(home.join("server.properties")) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("reading server.properties"),
    }
}

/// Whether anyone can join under any name.
pub(crate) fn is_offline(properties: &str) -> bool {
    value(properties, "online-mode").is_some_and(|v| !v.eq_ignore_ascii_case("true"))
}

/// Whether the playit plugin is installed: it brings the whole Internet to a
/// server that only listens on this computer.
pub(crate) fn has_tunnel(home: &Path) -> bool {
    home.join("plugins").join(cairn_providers::PLAYIT_FILE).is_file()
}

/// An offline server is only ever reachable from this computer. `lan` is what
/// Cairn is about to do; the file can expose the server on its own as well.
pub(crate) fn ensure_safe_to_expose(home: &Path, lan: bool) -> Result<()> {
    let Some(properties) = read(home)? else { return Ok(()) };
    let ip = value(&properties, "server-ip").unwrap_or_default();
    let tunnel = has_tunnel(home);
    let exposed = lan || tunnel || !matches!(ip, "127.0.0.1" | "localhost" | "::1");
    ensure!(
        !(tunnel && is_offline(&properties)),
        "questo server ha online-mode=false e il plugin playit lo apre a Internet: chiunque potrebbe entrare con \
         qualsiasi nome. Spegni prima playit dalla scheda Amici, oppure rimetti gli account veri"
    );
    ensure!(
        !(exposed && is_offline(&properties)),
        "this server has online-mode=false, so anyone could join under any name: \
         it can only listen on this computer. Set online-mode=true in server.properties to share it"
    );
    if let Some(why) = crate::access::believes_anyone(home).filter(|_| exposed) {
        bail!("{why}: chi arriva senza passare dal proxy può fingersi chiunque, quindi il server può ascoltare solo su questo computer");
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Drift {
    key: &'static str,
    expected: String,
    found: String,
    /// Cairn can adopt the value found.
    can_keep: bool,
}

fn any_address(ip: &str) -> &str {
    if ip == "0.0.0.0" {
        ""
    } else {
        ip
    }
}

/// Values the tuner wrote that somebody changed since.
fn tuned_drift(properties: &str, state: &State) -> Vec<Drift> {
    if state.mode != Mode::Auto {
        return Vec::new();
    }
    [VIEW, SIMULATION]
        .into_iter()
        .filter_map(|key| {
            let expected = state.written.get(key)?.to_string();
            let found = value(properties, key)?;
            let can_keep = found.parse::<u32>().is_ok_and(|v| (3..=32).contains(&v));
            (found != expected).then(|| Drift { key, expected, found: found.into(), can_keep })
        })
        .collect()
}

/// The keys Cairn owns that no longer hold its value.
fn drift(properties: &str, port: u16, lan: bool) -> Vec<Drift> {
    let mut found = Vec::new();
    let ip = value(properties, "server-ip").unwrap_or_default();
    if any_address(ip) != bind_ip(lan) {
        let can_keep = matches!(any_address(ip), "" | "127.0.0.1");
        found.push(Drift { key: "server-ip", expected: bind_ip(lan).into(), found: ip.into(), can_keep });
    }
    let written = value(properties, "server-port").unwrap_or("25565");
    if written != port.to_string() {
        let can_keep = written.parse::<u16>().is_ok_and(|p| p >= 1024);
        found.push(Drift { key: "server-port", expected: port.to_string(), found: written.into(), can_keep });
    }
    let rcon = value(properties, "enable-rcon").unwrap_or("false");
    if rcon.eq_ignore_ascii_case("true") {
        let expected = "false".into();
        found.push(Drift { key: "enable-rcon", expected, found: rcon.into(), can_keep: false });
    }
    found
}

impl Manager {
    pub(crate) fn audit(&self, id: &str, key: &str, old: &str, new: &str) -> Result<()> {
        self.store.lock().unwrap().audit(id, key, old, new)
    }

    pub fn audit_log(&self, id: &str) -> Result<Value> {
        self.spec(id)?;
        Ok(json!(self.store.lock().unwrap().audit_log(id, 100)?))
    }

    pub fn drift(&self, id: &str) -> Result<Value> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let properties = read(&self.home(id))?;
        let state = self.tuning(id);
        let changes = properties
            .as_deref()
            .map(|p| {
                let mut all = drift(p, server.port, server.lan);
                all.extend(tuned_drift(p, &state));
                all
            })
            .unwrap_or_default();
        Ok(json!({
            "changes": changes,
            "offline": properties.as_deref().is_some_and(is_offline),
        }))
    }

    /// Keeps the value written outside Cairn, or puts Cairn's back.
    pub async fn resolve_drift(&self, id: &str, key: &str, keep: bool) -> Result<()> {
        let mut server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        let home = self.home(id);
        let properties = read_for_edit(&home)?.context("server.properties is missing or not valid UTF-8")?;
        let change = drift(&properties, server.port, server.lan)
            .into_iter()
            .chain(tuned_drift(&properties, &self.tuning(id)))
            .find(|c| c.key == key)
            .context("that setting no longer differs")?;
        if !keep {
            std::fs::write(
                home.join("server.properties"),
                set_value(&properties, change.key, &change.expected),
            )?;
            return self.audit(id, change.key, &change.found, &change.expected);
        }
        ensure!(change.can_keep, "Cairn cannot manage that value: restore its own");
        match change.key {
            "server-ip" => {
                let lan = any_address(&change.found).is_empty();
                ensure_safe_to_expose(&home, lan)?;
                server.lan = lan;
            }
            "server-port" => {
                self.release_port(id);
                server.port = change.found.parse()?;
            }
            key @ (VIEW | SIMULATION) => {
                self.pin(id, key, change.found.parse()?)?;
                return self.audit(id, key, &change.expected, &change.found);
            }
            other => bail!("{other} cannot be kept"),
        }
        self.store.lock().unwrap().set_server(id, &server)?;
        self.audit(id, change.key, &change.expected, &change.found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_properties_the_way_java_does() {
        for offline in [
            "online-mode=false",
            "online-mode = FALSE",
            "online-mode:false",
            "online-mode false",
            "online-mode=true\nonline-mode=no",
        ] {
            assert!(is_offline(offline), "{offline}");
        }
        for online in ["", "online-mode=true", "#online-mode=false", "online-mode=false\nonline-mode=True"] {
            assert!(!is_offline(online), "{online}");
        }
    }

    #[test]
    fn a_change_keeps_comments_and_order() {
        let file = "# mio\nmotd=a\npvp=true\n\nmotd = b\nx=1\n";
        assert_eq!(replace_value(file, "motd", "c"), "# mio\npvp=true\n\nmotd=c\nx=1\n");
        assert_eq!(replace_value(file, "nuovo", "1"), format!("{file}nuovo=1\n"));
        assert_eq!(replace_value("", "a", "b"), "a=b\n");
    }

    #[test]
    fn values_survive_javas_escapes() {
        for plain in ["città", " spazio", "C:\\mondi", "a\nb", "🏰 castello", "§aCiao = #1"] {
            let raw = escape(plain);
            assert!(raw.is_ascii(), "{raw}");
            assert_eq!(unescape(&raw), plain);
            let file = set_value("motd=x\n", "motd", &raw);
            assert_eq!(unescape(value(&file, "motd").unwrap()), plain, "{file}");
        }
        assert_eq!(unescape("citt\\u00E0"), "città");
    }

    #[test]
    fn an_offline_server_stays_on_this_computer() {
        let dir = std::env::temp_dir().join(format!("cairn guard {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |text: &str| std::fs::write(dir.join("server.properties"), text).unwrap();
        write("online-mode=false\nserver-ip=127.0.0.1\n");
        assert!(ensure_safe_to_expose(&dir, false).is_ok());
        assert!(ensure_safe_to_expose(&dir, true).is_err());
        write("online-mode=false\nserver-ip=\n");
        assert!(ensure_safe_to_expose(&dir, false).is_err());
        write("online-mode=true\nserver-ip=\n");
        assert!(ensure_safe_to_expose(&dir, true).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_and_undoes_outside_changes() {
        let clean = "server-ip=127.0.0.1\nserver-port=25565\nenable-rcon=false\n";
        assert!(drift(clean, 25565, false).is_empty());
        assert!(drift("server-ip=0.0.0.0\n", 25565, true).is_empty());
        let edited = "motd=x\nserver-ip=\nserver-port=80\nenable-rcon=true\n";
        let changes = drift(edited, 25565, false);
        let summary: Vec<_> = changes.iter().map(|c| (c.key, c.can_keep)).collect();
        assert_eq!(summary, [("server-ip", true), ("server-port", false), ("enable-rcon", false)]);
        let fixed = changes.iter().fold(edited.to_owned(), |p, c| set_value(&p, c.key, &c.expected));
        assert!(drift(&fixed, 25565, false).is_empty() && fixed.starts_with("motd=x\n"));
    }
}
