//! Incremental backups: every file is stored once, named after its SHA-256, and
//! a snapshot is a list of names and hashes. Nothing here ever hard-links a
//! file the server can still write to.

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Top-level folders the server or its installer can rebuild.
const SKIPPED_DIRS: &[&str] = &["logs", "libraries", "versions", "cache", "crash-reports", "debug"];
/// Top-level files that describe the last run or the router, not the server.
const SKIPPED_FILES: &[&str] = &[
    "console.log",
    "shim.log",
    "last-exit.json",
    "install.log",
    "install-errors.log",
    "share.json",
    "tuning.json",
    "crossplay.json",
    "helper.json",
];
/// Held locked by a running server: unreadable on Windows, rebuilt on start.
const LOCK_FILE: &str = "session.lock";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Manual,
    /// Taken on schedule.
    Auto,
    /// The state before Cairn changed the server's content.
    BeforeChange,
    /// The state that a restore replaced.
    BeforeRestore,
}

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    sha256: String,
    size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: String,
    pub created_at: u64,
    pub kind: Kind,
    pub note: String,
    pub files: u64,
    pub bytes: u64,
    /// Bytes this snapshot added to the store.
    pub new_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    #[serde(flatten)]
    info: Info,
    entries: BTreeMap<String, Entry>,
}

/// The backups of one instance. Callers serialise access.
pub struct Snapshots {
    root: PathBuf,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn skipped(relative: &str, is_dir: bool) -> bool {
    let top_level = !relative.contains('/');
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if is_dir {
        top_level && SKIPPED_DIRS.contains(&name)
    } else {
        name == LOCK_FILE || (top_level && SKIPPED_FILES.contains(&name))
    }
}

/// Regular files under `home`, keyed by `/`-separated relative path. Links are
/// neither followed nor saved.
fn walk(home: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![(home.to_owned(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                bail!("{} has a name that is not valid Unicode", entry.path().display());
            };
            let relative = format!("{prefix}{name}");
            let kind = entry.file_type()?;
            if kind.is_dir() && !skipped(&relative, true) {
                pending.push((entry.path(), format!("{relative}/")));
            } else if kind.is_file() && !skipped(&relative, false) {
                found.insert(relative, entry.path());
            }
        }
    }
    Ok(found)
}

/// Copies `source` to `target`, returning what was actually written.
fn copy_hashing(source: &Path, target: &Path) -> io::Result<Entry> {
    let mut input = fs::File::open(source)?;
    let mut output = fs::File::create(target)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut size = 0;
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
        size += read as u64;
    }
    output.sync_all()?;
    let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Entry { sha256, size })
}

impl Snapshots {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn blob(&self, sha256: &str) -> PathBuf {
        self.root.join("blobs").join(sha256)
    }

    fn manifest_path(&self, id: &str) -> Result<PathBuf> {
        ensure!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'), "no such backup");
        Ok(self.root.join(format!("{id}.json")))
    }

    fn read(&self, id: &str) -> Result<Manifest> {
        let bytes = fs::read(self.manifest_path(id)?).context("no such backup")?;
        serde_json::from_slice(&bytes).context("the backup index is damaged")
    }

    /// Newest first. Unreadable indexes are left alone and not listed.
    pub fn list(&self) -> Result<Vec<Info>> {
        let mut all = Vec::new();
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(all),
            Err(e) => return Err(e.into()),
        };
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                let manifest = fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Manifest>(&b).ok());
                all.extend(manifest.map(|m| m.info));
            }
        }
        all.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
        Ok(all)
    }

    pub fn create(
        &self,
        home: &Path,
        id: String,
        kind: Kind,
        note: &str,
        progress: &dyn Fn(u64, Option<u64>),
    ) -> Result<Info> {
        let manifest_path = self.manifest_path(&id)?;
        fs::create_dir_all(self.root.join("blobs"))?;
        let files = walk(home)?;
        let total = files.len() as u64;
        let mut entries = BTreeMap::new();
        let (mut bytes, mut new_bytes) = (0, 0);
        let staging = self.root.join("blobs").join("incoming.tmp");
        for (done, (relative, path)) in files.into_iter().enumerate() {
            let entry = match copy_hashing(&path, &staging) {
                Ok(entry) => entry,
                // A running server removes temporary files under our feet.
                Err(e) if e.kind() == io::ErrorKind::NotFound && !path.exists() => continue,
                Err(e) => return Err(e).with_context(|| format!("saving {relative}")),
            };
            let blob = self.blob(&entry.sha256);
            if fs::metadata(&blob).is_ok_and(|m| m.len() == entry.size) {
                fs::remove_file(&staging)?;
            } else {
                fs::rename(&staging, &blob)?;
                new_bytes += entry.size;
            }
            bytes += entry.size;
            entries.insert(relative, entry);
            progress(done as u64 + 1, Some(total));
        }
        let files = entries.len() as u64;
        let info = Info { id, created_at: now(), kind, note: note.to_owned(), files, bytes, new_bytes };
        let manifest = Manifest { info, entries };
        // The index is written last: an interrupted backup is never listed.
        let partial = manifest_path.with_extension("tmp");
        fs::write(&partial, serde_json::to_vec(&manifest)?)?;
        fs::rename(partial, manifest_path)?;
        Ok(manifest.info)
    }

    /// Makes `home` match the backup. Everything is verified and staged before
    /// the first file of `home` changes.
    pub fn restore(&self, home: &Path, id: &str, progress: &dyn Fn(u64, Option<u64>)) -> Result<()> {
        let manifest = self.read(id)?;
        for relative in manifest.entries.keys() {
            let safe = !relative.is_empty()
                && !relative.contains(['\\', ':'])
                && relative.split('/').all(|part| !matches!(part, "" | "." | ".."));
            ensure!(safe, "the backup index names a file outside the server: {relative}");
        }
        let staging = self.root.join("restore.tmp");
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)?;
        let total = manifest.entries.len() as u64;
        for (done, (relative, expected)) in manifest.entries.iter().enumerate() {
            let target = staging.join(relative);
            fs::create_dir_all(target.parent().context("backup entry")?)?;
            let written = copy_hashing(&self.blob(&expected.sha256), &target)
                .with_context(|| format!("the backup is missing {relative}"))?;
            ensure!(written.sha256 == expected.sha256, "the backup copy of {relative} is damaged");
            progress(done as u64 + 1, Some(total));
        }

        for (relative, path) in walk(home)? {
            if !manifest.entries.contains_key(&relative) {
                fs::remove_file(&path).with_context(|| format!("removing {relative}"))?;
                // Drop folders that this emptied, such as a newer dimension.
                let mut parent = path.parent();
                while let Some(dir) = parent.filter(|d| *d != home) {
                    if fs::remove_dir(dir).is_err() {
                        break;
                    }
                    parent = dir.parent();
                }
            }
        }
        for relative in manifest.entries.keys() {
            let target = home.join(relative);
            fs::create_dir_all(target.parent().context("backup entry")?)?;
            fs::rename(staging.join(relative), &target).with_context(|| format!("restoring {relative}"))?;
        }
        let _ = fs::remove_dir_all(staging);
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        fs::remove_file(self.manifest_path(id)?).context("no such backup")?;
        self.collect_garbage()
    }

    /// Keeps the newest `keep` backups of one automatic kind.
    pub fn prune(&self, kind: Kind, keep: usize) -> Result<()> {
        let old: Vec<Info> = self.list()?.into_iter().filter(|i| i.kind == kind).skip(keep.max(1)).collect();
        for info in &old {
            fs::remove_file(self.manifest_path(&info.id)?)?;
        }
        if old.is_empty() {
            return Ok(());
        }
        self.collect_garbage()
    }

    /// Removes blobs no index refers to; does nothing if any index is damaged.
    fn collect_garbage(&self) -> Result<()> {
        let mut used = HashSet::new();
        for entry in fs::read_dir(&self.root)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                let Ok(manifest) = serde_json::from_slice::<Manifest>(&fs::read(&path)?) else {
                    return Ok(());
                };
                used.extend(manifest.entries.into_values().map(|e| e.sha256));
            }
        }
        for entry in fs::read_dir(self.root.join("blobs"))? {
            let entry = entry?;
            if !entry.file_name().to_str().is_some_and(|n| used.contains(n)) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("cairn snap è {name} {}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn put(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn get(root: &Path, file: &str) -> Option<String> {
        fs::read_to_string(root.join(file)).ok()
    }

    #[test]
    fn restore_brings_back_exactly_the_saved_state() {
        let temp = Temp::new("restore");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        put(&home, "world/level.dat", "uno");
        put(&home, "world/copy.dat", "uno");
        put(&home, "world/session.lock", "x");
        put(&home, "libraries/big.jar", "lib");
        let first = store.create(&home, "a1".into(), Kind::Manual, "", &|_, _| {}).unwrap();
        assert_eq!((first.files, first.bytes, first.new_bytes), (2, 6, 3));

        put(&home, "world/level.dat", "due");
        put(&home, "world/DIM1/new.mca", "nuovo");
        fs::remove_file(home.join("world/copy.dat")).unwrap();
        store.restore(&home, "a1", &|_, _| {}).unwrap();
        assert_eq!(get(&home, "world/level.dat").as_deref(), Some("uno"));
        assert_eq!(get(&home, "world/copy.dat").as_deref(), Some("uno"));
        assert!(!home.join("world/DIM1").exists());
        assert_eq!(get(&home, "libraries/big.jar").as_deref(), Some("lib"));
    }

    #[test]
    fn a_damaged_backup_changes_nothing() {
        let temp = Temp::new("damaged");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        put(&home, "a", "prima");
        store.create(&home, "a1".into(), Kind::Manual, "", &|_, _| {}).unwrap();
        let blob = fs::read_dir(temp.0.join("store/blobs")).unwrap().next().unwrap().unwrap().path();
        fs::write(blob, "altro").unwrap();
        put(&home, "a", "dopo");
        put(&home, "b", "resta");
        assert!(store.restore(&home, "a1", &|_, _| {}).is_err());
        assert_eq!(get(&home, "a").as_deref(), Some("dopo"));
        assert_eq!(get(&home, "b").as_deref(), Some("resta"));
    }

    #[test]
    fn pruning_keeps_manual_backups_and_shared_blobs() {
        let temp = Temp::new("prune");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        put(&home, "same", "comune");
        store.create(&home, "a0".into(), Kind::Manual, "", &|_, _| {}).unwrap();
        for id in ["a1", "a2", "a3"] {
            put(&home, "changing", id);
            store.create(&home, id.into(), Kind::Auto, "", &|_, _| {}).unwrap();
        }
        store.prune(Kind::Auto, 1).unwrap();
        let ids: Vec<String> = store.list().unwrap().into_iter().map(|i| i.id).collect();
        assert_eq!(ids, ["a3", "a0"]);
        assert_eq!(fs::read_dir(temp.0.join("store/blobs")).unwrap().count(), 2);
        store.restore(&home, "a0", &|_, _| {}).unwrap();
        assert!(store.delete("../a0").is_err());
    }
}
