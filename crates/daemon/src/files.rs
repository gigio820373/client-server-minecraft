//! Editing a server's configuration files without breaking it: only files that
//! Cairn itself listed, only while stopped, never over an outside change, never
//! into a form that no longer reads, and with a backup taken first.

use crate::instances::{random_hex, Manager};
use anyhow::{bail, ensure, Context, Result};
use cairn_protocol::shim::Action;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_SIZE: u64 = 512 * 1024;
const MAX_FILES: usize = 500;
const EXTENSIONS: &[&str] = &["properties", "yml", "yaml", "json", "toml", "conf", "cfg", "txt"];
/// Folders that hold configuration; the others hold worlds, code and caches.
const FOLDERS: &[&str] = &["config", "plugins", "defaultconfigs"];
/// Cairn's own bookkeeping.
const OWN: &[&str] = &[
    "share.json",
    "crossplay.json",
    "helper.json",
    "tuning.json",
    "last-exit.json",
    crate::properties::FILE,
    crate::live::FILE,
];

/// Symbolic links are never followed: they could lead anywhere.
fn walk(folder: &Path, prefix: &str, depth: u32, found: &mut Vec<(String, u64)>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        if name.starts_with('.') || found.len() >= MAX_FILES {
            continue;
        }
        let Ok(kind) = entry.file_type() else { continue };
        let relative = format!("{prefix}{name}");
        if kind.is_dir() {
            if depth < 3 && (!prefix.is_empty() || FOLDERS.contains(&name.as_str())) {
                walk(&entry.path(), &format!("{relative}/"), depth + 1, found);
            }
        } else if kind.is_file() {
            let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
            let size = entry.metadata().map_or(u64::MAX, |m| m.len());
            let own = prefix.is_empty() && OWN.contains(&name.as_str());
            if !own && size <= MAX_SIZE && EXTENSIONS.contains(&extension) {
                found.push((relative, size));
            }
        }
    }
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Why the text does not read as the file's format; formats we do not know pass.
fn problem(path: &str, text: &str) -> Option<String> {
    match path.rsplit_once('.')?.1 {
        "json" => serde_json::from_str::<Value>(text).err().map(|e| e.to_string()),
        "toml" => text.parse::<toml::Table>().err().map(|e| e.to_string()),
        "yml" | "yaml" => yaml_rust2::YamlLoader::load_from_str(text).err().map(|e| e.to_string()),
        _ => None,
    }
}

impl Manager {
    fn editable(&self, id: &str) -> Vec<(String, u64)> {
        let mut found = Vec::new();
        walk(&self.home(id), "", 0, &mut found);
        found
    }

    /// The only way from a name sent by the interface to a path on disk.
    fn editable_path(&self, id: &str, file: &str) -> Result<PathBuf> {
        self.spec(id)?;
        ensure!(self.editable(id).iter().any(|(name, _)| name == file), "questo file non si può modificare");
        Ok(self.home(id).join(file))
    }

    pub fn files_list(&self, id: &str) -> Result<Value> {
        self.spec(id)?;
        let files: Vec<Value> =
            self.editable(id).into_iter().map(|(path, size)| json!({ "path": path, "size": size })).collect();
        Ok(json!(files))
    }

    pub fn files_read(&self, id: &str, file: &str) -> Result<Value> {
        let bytes = fs::read(self.editable_path(id, file)?)?;
        let hash = digest(&bytes);
        let text = String::from_utf8(bytes).ok().context("il file non è testo UTF-8: non lo tocco")?;
        Ok(json!({ "text": text, "hash": hash }))
    }

    /// `hash` is what `files_read` returned: somebody else's change is not lost.
    pub async fn files_write(
        self: &Arc<Self>,
        id: &str,
        file: &str,
        text: &str,
        hash: &str,
    ) -> Result<Value> {
        ensure!(text.len() as u64 <= MAX_SIZE, "il file è troppo grande");
        let busy = {
            let _guard = self.transition.lock().await;
            ensure!(self.ask(id, Action::Status).await.is_none(), "ferma prima il server");
            self.claim(id, true)?
        };
        let path = self.editable_path(id, file)?;
        let before = fs::read(&path)?;
        ensure!(digest(&before) == hash, "il file è cambiato nel frattempo: riaprilo");
        // A file that never followed the format (comments in JSON) stays free.
        if let (Some(error), None) = (problem(file, text), problem(file, &String::from_utf8_lossy(&before))) {
            bail!("non salvato, il testo ha un errore: {error}");
        }
        self.back_up_before_change(&busy, "prima di modificare un file").await?;
        let temporary = path.with_file_name(format!(".cairn-{}", random_hex(6)?));
        fs::write(&temporary, text)?;
        fs::rename(&temporary, &path).inspect_err(|_| drop(fs::remove_file(&temporary)))?;
        if file == "server.properties" {
            let lan = self.spec(id)?.server.is_some_and(|s| s.lan);
            if let Err(e) = crate::guard::ensure_safe_to_expose(&self.home(id), lan) {
                fs::write(&path, &before)?;
                return Err(e);
            }
        }
        let new = digest(text.as_bytes());
        self.audit(id, &format!("file {file}"), &hash[..12], &new[..12])?;
        Ok(json!({ "hash": new }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_configuration_files_are_listed() {
        let home = std::env::temp_dir().join(format!("cairn-files-{}", std::process::id()));
        for file in [
            "server.properties",
            "helper.json",
            "world/level.json",
            "config/a/b.yml",
            "x.jar",
            ".cairn/m.json",
        ] {
            fs::create_dir_all(home.join(file).parent().unwrap()).unwrap();
            fs::write(home.join(file), "x").unwrap();
        }
        let mut found = Vec::new();
        walk(&home, "", 0, &mut found);
        fs::remove_dir_all(&home).unwrap();
        let names: Vec<_> = found.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["config/a/b.yml", "server.properties"]);
    }

    #[test]
    fn broken_formats_are_noticed() {
        assert!(problem("a.json", "{").is_some() && problem("a.toml", "a=").is_some());
        assert!(problem("a.yml", "a:\n\t- [").is_some() && problem("a.yml", "a: 1").is_none());
        assert!(problem("server.properties", "{{{").is_none());
    }
}
