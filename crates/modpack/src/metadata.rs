//! What a mod JAR says about itself, for every loader.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Cursor, Read, Seek};

const MAX_ENTRY: u64 = 4 * 1024 * 1024;
const MAX_NESTED: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Client,
    Server,
    Both,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default)]
pub struct ModDecl {
    pub id: String,
    pub version: String,
    pub name: String,
    pub side: Side,
    /// Ids that must be present.
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct JarInfo {
    pub mods: Vec<ModDecl>,
    /// Ids satisfied by this JAR besides its own mods (jar-in-jar, `provides`).
    pub provides: Vec<String>,
    /// Fabric only: has client code and nothing for both sides.
    pub client_structure: bool,
}

/// Which descriptor to read in a multi-loader JAR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl Kind {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "fabric" => Some(Self::Fabric),
            "quilt" => Some(Self::Quilt),
            "forge" => Some(Self::Forge),
            "neoforge" => Some(Self::NeoForge),
            _ => None,
        }
    }
}

pub(crate) fn entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, limit: u64) -> Option<Vec<u8>> {
    let file = zip.by_name(name).ok()?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Loaders accept raw line breaks inside JSON strings; `serde_json` does not.
fn lenient_json(bytes: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut out = String::with_capacity(text.len());
    let (mut quoted, mut escaped) = (false, false);
    for c in text.chars() {
        if quoted && c.is_control() {
            out.push(' ');
            continue;
        }
        if escaped {
            escaped = false;
        } else if c == '\\' && quoted {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        }
        out.push(c);
    }
    serde_json::from_str(&out).ok()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn fabric(json: &Value, info: &mut JarInfo) {
    let side = match json["environment"].as_str() {
        Some("client") => Side::Client,
        Some("server") => Side::Server,
        Some("*") => Side::Both,
        _ => Side::Unknown,
    };
    info.mods.push(ModDecl {
        id: text(&json["id"]),
        version: text(&json["version"]),
        name: text(&json["name"]),
        side,
        requires: json["depends"].as_object().map(|d| d.keys().cloned().collect()).unwrap_or_default(),
    });
    if let Some(provided) = json["provides"].as_array() {
        info.provides.extend(provided.iter().map(text));
    }
    let entrypoints = &json["entrypoints"];
    let common = !entrypoints["main"].is_null() || !entrypoints["server"].is_null();
    info.client_structure = !entrypoints["client"].is_null() && !common;
}

fn quilt(json: &Value, info: &mut JarInfo) {
    let loader = &json["quilt_loader"];
    let side = match json["minecraft"]["environment"].as_str() {
        Some("client") => Side::Client,
        Some("dedicated_server") => Side::Server,
        Some("*") => Side::Both,
        _ => Side::Unknown,
    };
    let requires = loader["depends"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["optional"] != Value::Bool(true))
        .map(|d| d.as_str().map_or_else(|| text(&d["id"]), str::to_owned))
        .collect();
    info.mods.push(ModDecl {
        id: text(&loader["id"]),
        version: text(&loader["version"]),
        name: text(&loader["metadata"]["name"]),
        side,
        requires,
    });
}

fn forge(bytes: &[u8], info: &mut JarInfo) {
    let Ok(table) = toml::from_str::<toml::Table>(&String::from_utf8_lossy(bytes)) else { return };
    let client_only = table.get("clientSideOnly").and_then(|v| v.as_bool()) == Some(true);
    let string =
        |t: &toml::Value, key: &str| t.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_owned();
    for declared in table.get("mods").and_then(|v| v.as_array()).into_iter().flatten() {
        let id = string(declared, "modId");
        let dependencies = table
            .get("dependencies")
            .and_then(|d| d.get(&id))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        // `side` on a dependency describes the dependency, except when a mod
        // needs Minecraft only on the client: that is about the mod itself.
        let needs_client_game =
            dependencies.iter().any(|d| string(d, "modId") == "minecraft" && string(d, "side") == "CLIENT");
        let requires = dependencies
            .iter()
            .filter(|d| {
                let required = d.get("mandatory").and_then(|v| v.as_bool()) == Some(true)
                    || string(d, "type").eq_ignore_ascii_case("required");
                required && !string(d, "side").eq_ignore_ascii_case("CLIENT")
            })
            .map(|d| string(d, "modId"))
            .collect();
        info.mods.push(ModDecl {
            version: string(declared, "version"),
            name: string(declared, "displayName"),
            side: if client_only || needs_client_game { Side::Client } else { Side::Unknown },
            requires,
            id,
        });
    }
}

fn legacy(json: &Value, info: &mut JarInfo) {
    let list = json.as_array().or_else(|| json["modList"].as_array());
    for declared in list.into_iter().flatten() {
        info.mods.push(ModDecl {
            id: text(&declared["modid"]),
            version: text(&declared["version"]),
            name: text(&declared["name"]),
            ..ModDecl::default()
        });
    }
}

fn read_zip<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, kind: Kind, depth: u8, info: &mut JarInfo) {
    let mut nested = Vec::new();
    let fabric_family = matches!(kind, Kind::Fabric | Kind::Quilt);
    let quilt_json = (kind == Kind::Quilt).then(|| entry(zip, "quilt.mod.json", MAX_ENTRY)).flatten();
    if let Some(json) = quilt_json.as_deref().and_then(lenient_json) {
        quilt(&json, info);
    } else if fabric_family {
        if let Some(json) = entry(zip, "fabric.mod.json", MAX_ENTRY).as_deref().and_then(lenient_json) {
            fabric(&json, info);
            nested.extend(json["jars"].as_array().into_iter().flatten().map(|j| text(&j["file"])));
        }
    } else {
        let neo =
            (kind == Kind::NeoForge).then(|| entry(zip, "META-INF/neoforge.mods.toml", MAX_ENTRY)).flatten();
        if let Some(bytes) = neo.or_else(|| entry(zip, "META-INF/mods.toml", MAX_ENTRY)) {
            forge(&bytes, info);
        } else if let Some(json) = entry(zip, "mcmod.info", MAX_ENTRY).as_deref().and_then(lenient_json) {
            legacy(&json, info);
        }
        let jarjar = entry(zip, "META-INF/jarjar/metadata.json", MAX_ENTRY);
        if let Some(json) = jarjar.as_deref().and_then(lenient_json) {
            nested.extend(json["jars"].as_array().into_iter().flatten().map(|j| text(&j["path"])));
        }
    }
    if depth == 0 {
        return;
    }
    for path in nested {
        let Some(bytes) = entry(zip, &path, MAX_NESTED) else { continue };
        let Ok(mut inner) = zip::ZipArchive::new(Cursor::new(bytes)) else { continue };
        let mut found = JarInfo::default();
        read_zip(&mut inner, kind, depth - 1, &mut found);
        info.provides.extend(found.mods.into_iter().map(|m| m.id).chain(found.provides));
    }
}

pub fn read<R: Read + Seek>(jar: R, kind: Kind) -> Result<JarInfo> {
    let mut zip = zip::ZipArchive::new(jar).context("not a JAR file")?;
    let mut info = JarInfo::default();
    read_zip(&mut zip, kind, 3, &mut info);
    info.mods.retain(|m| !m.id.is_empty());
    Ok(info)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub(crate) fn jar(files: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(bytes).unwrap();
        }
        let mut cursor = writer.finish().unwrap();
        cursor.set_position(0);
        cursor
    }

    #[test]
    fn fabric_with_raw_newlines_and_nested_jars() {
        let inner = jar(&[("fabric.mod.json", br#"{"id":"lib","version":"1"}"#)]).into_inner();
        let outer = b"{\"id\":\"a\",\"description\":\"two\nlines\",\"environment\":\"client\",\
                      \"depends\":{\"lib\":\"*\"},\"jars\":[{\"file\":\"META-INF/jars/lib.jar\"}]}";
        let info = read(jar(&[("fabric.mod.json", outer), ("META-INF/jars/lib.jar", &inner)]), Kind::Fabric)
            .unwrap();
        assert_eq!(info.mods[0].side, Side::Client);
        assert_eq!(info.provides, ["lib"]);
    }

    #[test]
    fn dependency_side_does_not_make_the_mod_client_only() {
        let toml = br#"
modLoader="javafml"
[[mods]]
modId="m"
[[dependencies.m]]
modId="jei"
type="optional"
side="CLIENT"
[[dependencies.m]]
modId="core"
type="required"
side="BOTH"
"#;
        let info = read(jar(&[("META-INF/neoforge.mods.toml", toml)]), Kind::NeoForge).unwrap();
        assert_eq!(info.mods[0].side, Side::Unknown);
        assert_eq!(info.mods[0].requires, ["core"]);
    }

    #[test]
    fn multi_loader_jar_reads_the_target_loader() {
        let both = jar(&[
            ("fabric.mod.json", br#"{"id":"from_fabric","environment":"client"}"#),
            ("META-INF/mods.toml", b"[[mods]]\nmodId=\"from_forge\"\n"),
        ]);
        assert_eq!(read(both, Kind::Forge).unwrap().mods[0].id, "from_forge");
    }
}
