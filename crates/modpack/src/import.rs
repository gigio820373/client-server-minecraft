//! Reads the manifest of each supported source. Nothing is executed, and no
//! file is written here.

use crate::{classify::Support, paths};
use anyhow::{bail, ensure, Context, Result};
use cairn_vault::{Digest, Remote};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 30_000;
const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
const MAX_MANIFEST: u64 = 16 * 1024 * 1024;
/// Hosts the Modrinth pack format allows.
const MRPACK_HOSTS: &[&str] = &[
    "https://cdn.modrinth.com/",
    "https://github.com/",
    "https://raw.githubusercontent.com/",
    "https://gitlab.com/",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Loader {
    /// "fabric", "quilt", "forge" or "neoforge".
    pub kind: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Source {
    Download(Remote),
    /// A file of a folder-based source.
    Local(PathBuf),
    /// An entry of the pack archive.
    Archive(String),
}

#[derive(Debug, Clone)]
pub struct PackFile {
    /// Relative to the instance, already validated.
    pub path: String,
    pub source: Source,
    pub server: Support,
}

#[derive(Debug, Default)]
pub struct Pack {
    pub format: &'static str,
    pub name: String,
    pub minecraft: Option<String>,
    pub loader: Option<Loader>,
    pub files: Vec<PackFile>,
    /// CurseForge (project id, file id) still to be resolved.
    pub curseforge: Vec<(u64, u64)>,
    pub warnings: Vec<String>,
}

impl Pack {
    /// Later entries replace earlier ones (server overrides win).
    fn push(&mut self, file: PackFile) {
        match self.files.iter_mut().find(|f| f.path.eq_ignore_ascii_case(&file.path)) {
            Some(existing) => *existing = file,
            None => self.files.push(file),
        }
    }

    fn add(&mut self, path: &str, source: Source, server: Support) -> Result<()> {
        let normal = paths::safe_relative(path)?.to_string_lossy().replace('\\', "/");
        if paths::allowed_override(&normal) {
            self.push(PackFile { path: normal, source, server });
        } else {
            self.warnings.push(format!("ignorato per sicurezza: {normal}"));
        }
        Ok(())
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

struct Archive {
    zip: zip::ZipArchive<fs::File>,
    names: Vec<String>,
}

impl Archive {
    fn open(path: &Path) -> Result<Self> {
        let mut zip = zip::ZipArchive::new(fs::File::open(path)?).context("not a zip archive")?;
        ensure!(zip.len() <= MAX_ENTRIES, "too many files in the archive");
        let (mut names, mut total, mut seen) = (Vec::new(), 0u64, HashSet::new());
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i)?;
            total = total.saturating_add(entry.size());
            ensure!(total <= MAX_TOTAL, "the archive expands beyond the size limit");
            ensure!(!entry.is_symlink(), "symbolic link in the archive: {}", entry.name());
            if entry.is_dir() {
                continue;
            }
            paths::safe_relative(entry.name())?;
            ensure!(
                seen.insert(entry.name().to_lowercase()),
                "names differing only by case: {}",
                entry.name()
            );
            names.push(entry.name().to_owned());
        }
        Ok(Self { zip, names })
    }

    fn json(&mut self, name: &str) -> Result<Value> {
        let bytes = crate::metadata::entry(&mut self.zip, name, MAX_MANIFEST)
            .with_context(|| format!("{name} is missing or too large"))?;
        serde_json::from_slice(&bytes).with_context(|| format!("{name} is not valid JSON"))
    }

    fn add_folder(&self, pack: &mut Pack, prefix: &str) -> Result<()> {
        for name in &self.names {
            if let Some(relative) = name.strip_prefix(prefix) {
                pack.add(relative, Source::Archive(name.clone()), Support::Unknown)?;
            }
        }
        Ok(())
    }
}

/// Copies one archive entry to `target`, counting real bytes.
pub fn extract_entry(archive: &Path, name: &str, target: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    let entry = zip.by_name(name)?;
    let declared = entry.size();
    let written = std::io::copy(&mut entry.take(declared + 1), &mut fs::File::create(target)?)?;
    ensure!(written == declared, "{name} does not have the declared size");
    Ok(())
}

fn mrpack(archive: &mut Archive, pack: &mut Pack) -> Result<()> {
    let index = archive.json("modrinth.index.json")?;
    ensure!(index["formatVersion"] == 1, "unsupported .mrpack format version");
    pack.name = text(&index["name"]).unwrap_or_default();
    let dependencies = &index["dependencies"];
    pack.minecraft = text(&dependencies["minecraft"]);
    for (key, kind) in
        [("fabric-loader", "fabric"), ("quilt-loader", "quilt"), ("forge", "forge"), ("neoforge", "neoforge")]
    {
        if let Some(version) = text(&dependencies[key]) {
            pack.loader = Some(Loader { kind: kind.into(), version: Some(version) });
        }
    }
    for file in index["files"].as_array().context("files missing from the index")? {
        let path = text(&file["path"]).context("file without a path")?;
        let url = file["downloads"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| u.as_str())
            .find(|u| MRPACK_HOSTS.iter().any(|h| u.starts_with(h)))
            .with_context(|| format!("{path}: no download from an allowed host"))?;
        let digest = Digest::Sha512(text(&file["hashes"]["sha512"]).context("file without SHA-512")?);
        let server = match file["env"]["server"].as_str() {
            Some("required") => Support::Required,
            Some("optional") => Support::Optional,
            Some("unsupported") => Support::Unsupported,
            _ => Support::Unknown,
        };
        let remote = Remote { url: url.into(), digest, size: file["fileSize"].as_u64() };
        pack.add(&path, Source::Download(remote), server)?;
    }
    archive.add_folder(pack, "overrides/")?;
    archive.add_folder(pack, "server-overrides/")?;
    Ok(())
}

/// "forge-47.2.0" or "fabric-0.16.0".
fn curseforge_loader(id: &str) -> Option<Loader> {
    let (kind, version) = id.split_once('-')?;
    ["fabric", "quilt", "forge", "neoforge"]
        .contains(&kind)
        .then(|| Loader { kind: kind.into(), version: Some(version.into()) })
}

fn curseforge(archive: &mut Archive, pack: &mut Pack) -> Result<()> {
    let manifest = archive.json("manifest.json")?;
    pack.name = text(&manifest["name"]).unwrap_or_default();
    pack.minecraft = text(&manifest["minecraft"]["version"]);
    let loaders = manifest["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
    pack.loader = loaders
        .iter()
        .find(|l| l["primary"] == true)
        .or(loaders.first())
        .and_then(|l| curseforge_loader(l["id"].as_str()?));
    for file in manifest["files"].as_array().context("files missing from the manifest")? {
        let ids = file["projectID"].as_u64().zip(file["fileID"].as_u64());
        pack.curseforge.push(ids.context("manifest entry without ids")?);
    }
    let overrides = text(&manifest["overrides"]).unwrap_or_else(|| "overrides".into());
    archive.add_folder(pack, &format!("{overrides}/"))?;
    Ok(())
}

/// Folders a server can use from a client instance or a server pack.
const SERVER_FOLDERS: &[&str] =
    &["mods/", "config/", "defaultconfigs/", "kubejs/", "scripts/", "datapacks/", "serverconfig/"];

fn server_folder(path: &str) -> bool {
    SERVER_FOLDERS.iter().any(|f| path.starts_with(f))
}

fn walk(root: &Path, relative: &str, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        let child = if relative.is_empty() { name } else { format!("{relative}/{name}") };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(root, &child, out)?;
        } else if kind.is_file() {
            out.push((child, entry.path()));
        }
        ensure!(out.len() <= MAX_ENTRIES, "too many files in the folder");
    }
    Ok(())
}

fn add_game_folder(pack: &mut Pack, game: &Path) -> Result<()> {
    for folder in SERVER_FOLDERS {
        let folder = folder.trim_end_matches('/');
        if !game.join(folder).is_dir() {
            continue;
        }
        let mut files = Vec::new();
        walk(game, folder, &mut files)?;
        for (relative, path) in files {
            pack.add(&relative, Source::Local(path), Support::Unknown)?;
        }
    }
    Ok(())
}

fn read_json(path: &Path) -> Result<Value> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    ensure!(bytes.len() as u64 <= MAX_MANIFEST, "manifest too large");
    serde_json::from_slice(&bytes).with_context(|| format!("{} is not valid JSON", path.display()))
}

fn prism(root: &Path, pack: &mut Pack) -> Result<()> {
    let manifest = read_json(&root.join("mmc-pack.json"))?;
    for component in manifest["components"].as_array().into_iter().flatten() {
        let version = text(&component["version"]);
        let kind = match component["uid"].as_str() {
            Some("net.minecraft") => {
                pack.minecraft = version;
                continue;
            }
            Some("net.fabricmc.fabric-loader") => "fabric",
            Some("org.quiltmc.quilt-loader") => "quilt",
            Some("net.minecraftforge") => "forge",
            Some("net.neoforged") => "neoforge",
            _ => continue,
        };
        pack.loader = Some(Loader { kind: kind.into(), version });
    }
    let game = [".minecraft", "minecraft"].iter().map(|d| root.join(d)).find(|d| d.is_dir());
    add_game_folder(pack, &game.context("the instance has no .minecraft folder")?)
}

fn atlauncher(root: &Path, pack: &mut Pack) -> Result<()> {
    let manifest = read_json(&root.join("instance.json"))?;
    pack.minecraft = text(&manifest["id"]);
    pack.name = text(&manifest["launcher"]["name"]).unwrap_or_default();
    let loader = &manifest["launcher"]["loaderVersion"];
    pack.loader = text(&loader["type"])
        .map(|kind| Loader { kind: kind.to_ascii_lowercase(), version: text(&loader["version"]) });
    add_game_folder(pack, root)
}

/// Detects the format of a file or folder and reads it.
pub fn read(source: &Path) -> Result<Pack> {
    let mut pack = Pack::default();
    if source.is_dir() {
        if source.join("mmc-pack.json").is_file() {
            pack.format = "prism";
            prism(source, &mut pack)?;
        } else if source.join("instance.json").is_file() {
            pack.format = "atlauncher";
            atlauncher(source, &mut pack)?;
        } else if source.join("mods").is_dir() {
            pack.format = "server-pack";
            add_game_folder(&mut pack, source)?;
        } else {
            bail!("no known modpack layout in this folder");
        }
    } else {
        let mut archive = Archive::open(source)?;
        let has = |a: &Archive, name: &str| a.names.iter().any(|n| n == name);
        if has(&archive, "modrinth.index.json") {
            pack.format = "mrpack";
            mrpack(&mut archive, &mut pack)?;
        } else if has(&archive, "manifest.json") {
            pack.format = "curseforge";
            curseforge(&mut archive, &mut pack)?;
        } else {
            // Server packs may wrap everything in one folder.
            let prefix = archive
                .names
                .iter()
                .find_map(|n| n.find("mods/").map(|i| n[..i].to_owned()))
                .context("no modpack manifest and no mods folder in this archive")?;
            pack.format = "server-pack";
            for name in &archive.names {
                if let Some(relative) = name.strip_prefix(&prefix).filter(|r| server_folder(r)) {
                    pack.add(relative, Source::Archive(name.clone()), Support::Unknown)?;
                }
            }
        }
    }
    if pack.name.is_empty() {
        pack.name = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }
    Ok(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::tests::jar;

    fn file(name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("cairn-pack-{}-{name}", std::process::id()));
        fs::write(&path, jar(entries).into_inner()).unwrap();
        path
    }

    #[test]
    fn reads_mrpack_with_server_overrides_winning() {
        let index = format!(
            r#"{{"formatVersion":1,"name":"P","dependencies":{{"minecraft":"1.21.11","fabric-loader":"0.18"}},
               "files":[{{"path":"mods/a.jar","hashes":{{"sha512":"{}"}},"env":{{"server":"unsupported"}},
               "downloads":["https://cdn.modrinth.com/a.jar"],"fileSize":1}}]}}"#,
            "0".repeat(128)
        );
        let path = file(
            "a.mrpack",
            &[
                ("modrinth.index.json", index.as_bytes()),
                ("overrides/config/x.toml", b"a"),
                ("server-overrides/config/x.toml", b"b"),
                ("client-overrides/options.txt", b"c"),
                ("overrides/start.sh", b"rm -rf /"),
            ],
        );
        let pack = read(&path).unwrap();
        assert_eq!(pack.loader.unwrap().kind, "fabric");
        assert_eq!(pack.files.len(), 2);
        assert_eq!(pack.files[0].server, Support::Unsupported);
        assert!(matches!(&pack.files[1].source, Source::Archive(n) if n.starts_with("server-overrides/")));
        assert_eq!(pack.warnings.len(), 1);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_zip_slip_and_foreign_hosts() {
        let path = file("slip.zip", &[("mods/../../evil.jar", b"x")]);
        assert!(read(&path).is_err());
        fs::remove_file(path).unwrap();

        let index = br#"{"formatVersion":1,"files":[{"path":"mods/a.jar","hashes":{"sha512":"00"},
                        "downloads":["https://evil.example/a.jar"]}]}"#;
        let path = file("host.mrpack", &[("modrinth.index.json", index)]);
        assert!(read(&path).unwrap_err().to_string().contains("allowed host"));
        fs::remove_file(path).unwrap();
    }
}
