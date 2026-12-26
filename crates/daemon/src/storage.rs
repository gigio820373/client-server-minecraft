//! What Cairn keeps on disk, and what can go: downloaded files (fetched again
//! when needed) and Java runtimes that no server uses any more.

use crate::instances::Manager;
use anyhow::{ensure, Result};
use cairn_core::JavaRuntime;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// Links are counted as themselves, never followed.
fn size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else { return 0 };
    entries.flatten().map(|e| size(&e.path())).sum()
}

impl Manager {
    /// Managed runtimes that no server points to, each with its own folder.
    fn unused_java(&self) -> Result<Vec<(JavaRuntime, PathBuf)>> {
        let store = self.store.lock().unwrap();
        let used: HashSet<String> =
            store.list()?.into_iter().filter_map(|i| i.server).map(|s| s.java_id).collect();
        let root = self.dirs.data.join("java");
        Ok(store
            .runtimes()?
            .into_iter()
            .filter(|r| r.managed && !used.contains(&r.id))
            .filter_map(|r| {
                let folder = r.executable.strip_prefix(&root).ok()?.components().next()?;
                let folder = root.join(folder);
                Some((r, folder))
            })
            .collect())
    }

    pub fn storage(&self) -> Result<Value> {
        let data = &self.dirs.data;
        let unused: u64 = self.unused_java()?.iter().map(|(_, folder)| size(folder)).sum();
        Ok(json!({
            "serversBytes": size(&self.dirs.instances()),
            "worldsBytes": size(&data.join("worlds")),
            "backupsBytes": size(&data.join("snapshots")),
            "javaBytes": size(&data.join("java")),
            "unusedJavaBytes": unused,
            "downloadsBytes": size(&data.join("vault")),
        }))
    }

    /// Never touches servers, worlds or backups.
    pub async fn storage_clean(&self) -> Result<Value> {
        // Holding these keeps a new server from starting to use what goes.
        let _java = self.java_install.lock().await;
        let _guard = self.transition.lock().await;
        ensure!(!self.jobs.any_running(), "aspetta che finisca il lavoro in corso, poi riprova");
        let before = self.storage()?;
        for (runtime, folder) in self.unused_java()? {
            match fs::remove_dir_all(&folder) {
                // Something else removed it already: only the record is left.
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            self.store.lock().unwrap().delete_runtime(&runtime.id)?;
        }
        self.vault.clear()?;
        let after = self.storage()?;
        let total =
            |v: &Value| v["javaBytes"].as_u64().unwrap_or(0) + v["downloadsBytes"].as_u64().unwrap_or(0);
        Ok(json!({ "freedBytes": total(&before).saturating_sub(total(&after)) }))
    }
}
