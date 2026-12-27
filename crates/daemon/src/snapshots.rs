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
const SKIPPED_DIRS: &[&str] =
    &["logs", "libraries", "versions", "cache", "crash-reports", "debug", "live-server"];
/// Top-level files that describe the last run or the router, not the server.
const SKIPPED_FILES: &[&str] = &[
    "console.log",
    "console.previous.log",
    "shim.log",
    "last-exit.json",
    "install.log",
    "install-errors.log",
    "share.json",
    "tuning.json",
    "crossplay.json",
    "helper.json",
    // Holds a secret, and only says how the last run began.
    "properties.json",
];
/// Held locked by a running server: unreadable on Windows, rebuilt on start.
const LOCK_FILE: &str = "session.lock";
/// Present only while a restore is replacing files: the names it puts in place.
const JOURNAL: &str = "restore.journal";
/// Checked, ready copies of the backup's files.
const STAGING: &str = "restore.tmp";
/// The server's own files, out of the way until the restore is complete.
const ASIDE: &str = "replaced.tmp";

/// Fails when the disk cannot take that many more bytes.
pub type Room<'a> = &'a dyn Fn(u64) -> Result<()>;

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

/// A name from an index or journal that stays below the server's folder.
fn is_inside(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains(['\\', ':'])
        && relative.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Regular files under `home`, keyed by `/`-separated relative path. Links are
/// neither followed nor saved.
fn walk(home: &Path) -> Result<BTreeMap<String, PathBuf>> {
    files_below(home, &skipped)
}

fn all_files(root: &Path) -> Result<BTreeMap<String, PathBuf>> {
    files_below(root, &|_, _| false)
}

fn files_below(home: &Path, skipped: &dyn Fn(&str, bool) -> bool) -> Result<BTreeMap<String, PathBuf>> {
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

/// The name appears only once the contents are on the disk: after a power
/// failure the file is whole or not there.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    let mut file = fs::File::create(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(partial, path)
}

/// Somebody else has the file open for a moment (on Windows, codes 32 and 33).
fn is_held(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)))
}

/// Moves a file, creating the folders it needs. Virus scanners and indexers may
/// hold a file for a moment on Windows.
fn relocate(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Err(e) if is_held(&e) && attempt < 20 => {
                std::thread::sleep(std::time::Duration::from_millis(50));
                attempt += 1;
            }
            result => return result,
        }
    }
}

/// Drops the folders above `path` that are now empty, such as a newer dimension.
fn drop_empty_parents(path: &Path, home: &Path) {
    let mut parent = path.parent();
    while let Some(dir) = parent.filter(|d| *d != home) {
        if fs::remove_dir(dir).is_err() {
            break;
        }
        parent = dir.parent();
    }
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
        room: Room<'_>,
        progress: &dyn Fn(u64, Option<u64>),
    ) -> Result<Info> {
        let manifest_path = self.manifest_path(&id)?;
        self.recover(home)?;
        fs::create_dir_all(self.root.join("blobs"))?;
        let files = walk(home)?;
        let total = files.len() as u64;
        let mut entries = BTreeMap::new();
        let (mut bytes, mut new_bytes) = (0, 0);
        let staging = self.root.join("blobs").join("incoming.tmp");
        for (done, (relative, path)) in files.into_iter().enumerate() {
            // Every file passes through a full copy, even one already saved before.
            room(fs::metadata(&path).map_or(0, |m| m.len()))?;
            let entry = match copy_hashing(&path, &staging) {
                Ok(entry) => entry,
                // A running server removes temporary files under our feet.
                Err(e) if e.kind() == io::ErrorKind::NotFound && !path.exists() => continue,
                Err(e) => {
                    let _ = fs::remove_file(&staging);
                    return Err(e).with_context(|| format!("saving {relative}"));
                }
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
        write_whole(&manifest_path, &serde_json::to_vec(&manifest)?)?;
        Ok(manifest.info)
    }

    /// Makes `home` match the backup. Everything is verified and staged before
    /// the first file of `home` changes, and a failure after that puts the
    /// previous files back.
    pub fn restore(
        &self,
        home: &Path,
        id: &str,
        room: Room<'_>,
        progress: &dyn Fn(u64, Option<u64>),
    ) -> Result<()> {
        self.recover(home)?;
        let manifest = self.read(id)?;
        for relative in manifest.entries.keys() {
            ensure!(is_inside(relative), "the backup index names a file outside the server: {relative}");
        }
        room(manifest.entries.values().map(|e| e.size).sum())?;
        let staging = self.root.join(STAGING);
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)?;
        let staged = self.stage(&manifest, &staging, progress);
        if staged.is_err() {
            let _ = fs::remove_dir_all(&staging);
        }
        staged?;

        let names: Vec<&String> = manifest.entries.keys().collect();
        let journal = self.root.join(JOURNAL);
        write_whole(&journal, &serde_json::to_vec(&names)?)?;
        if let Err(error) = self.swap(home, &names) {
            return Err(match self.recover(home) {
                Ok(()) => {
                    error.context("ripristino non riuscito: i file di prima sono tornati al loro posto")
                }
                Err(undo) => error.context(format!(
                    "ripristino interrotto a metà: Cairn lo annullerà prima del prossimo avvio ({undo:#})"
                )),
            });
        }
        // From here on the restored files are the server.
        fs::remove_file(&journal)?;
        let _ = fs::remove_dir_all(staging);
        let _ = fs::remove_dir_all(self.root.join(ASIDE));
        Ok(())
    }

    /// Reads every saved file again. Returns the names that are missing or no
    /// longer what was saved.
    pub fn verify(&self, id: &str, progress: &dyn Fn(u64, u64) -> Result<()>) -> Result<Vec<String>> {
        let manifest = self.read(id)?;
        let total = manifest.entries.len() as u64;
        let mut damaged = Vec::new();
        for (done, (relative, expected)) in manifest.entries.iter().enumerate() {
            let hash = fs::File::open(self.blob(&expected.sha256)).and_then(|mut file| {
                let mut hasher = Sha256::new();
                io::copy(&mut file, &mut hasher)?;
                Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>())
            });
            if hash.ok().as_ref() != Some(&expected.sha256) {
                damaged.push(relative.clone());
            }
            progress(done as u64 + 1, total)?;
        }
        Ok(damaged)
    }

    /// Copies part of a backup somewhere new, checking every file. `rename`
    /// gives the new name, or nothing for a file to leave out. The caller
    /// removes `target` on failure.
    pub fn extract(
        &self,
        id: &str,
        target: &Path,
        rename: &dyn Fn(&str) -> Option<String>,
        room: Room<'_>,
        progress: &dyn Fn(u64, u64) -> Result<()>,
    ) -> Result<()> {
        let manifest = self.read(id)?;
        let chosen: Vec<(&String, &Entry, String)> =
            manifest.entries.iter().filter_map(|(name, entry)| Some((name, entry, rename(name)?))).collect();
        ensure!(!chosen.is_empty(), "in questo backup non c'è un mondo");
        room(chosen.iter().map(|(_, entry, _)| entry.size).sum())?;
        let total = chosen.len() as u64;
        for (done, (relative, expected, name)) in chosen.into_iter().enumerate() {
            ensure!(is_inside(&name), "the backup index names a file outside the server: {relative}");
            let path = target.join(&name);
            fs::create_dir_all(path.parent().context("backup entry")?)?;
            let written = copy_hashing(&self.blob(&expected.sha256), &path)
                .with_context(|| format!("the backup is missing {relative}"))?;
            ensure!(written.sha256 == expected.sha256, "the backup copy of {relative} is damaged");
            progress(done as u64 + 1, total)?;
        }
        Ok(())
    }

    fn stage(&self, manifest: &Manifest, staging: &Path, progress: &dyn Fn(u64, Option<u64>)) -> Result<()> {
        let total = manifest.entries.len() as u64;
        for (done, (relative, expected)) in manifest.entries.iter().enumerate() {
            let target = staging.join(relative);
            fs::create_dir_all(target.parent().context("backup entry")?)?;
            let written = copy_hashing(&self.blob(&expected.sha256), &target)
                .with_context(|| format!("the backup is missing {relative}"))?;
            ensure!(written.sha256 == expected.sha256, "the backup copy of {relative} is damaged");
            progress(done as u64 + 1, Some(total));
        }
        Ok(())
    }

    /// First every current file goes aside, then every staged file comes in:
    /// `recover` relies on this order.
    fn swap(&self, home: &Path, names: &[&String]) -> Result<()> {
        let (staging, aside) = (self.root.join(STAGING), self.root.join(ASIDE));
        let _ = fs::remove_dir_all(&aside);
        fs::create_dir_all(&aside)?;
        for (relative, path) in walk(home)? {
            relocate(&path, &aside.join(&relative)).with_context(|| format!("replacing {relative}"))?;
            drop_empty_parents(&path, home);
        }
        for relative in names {
            relocate(&staging.join(relative), &home.join(relative))
                .with_context(|| format!("restoring {relative}"))?;
        }
        Ok(())
    }

    /// Undoes a restore that did not finish, even one cut short by a power
    /// failure. Does nothing when there is none.
    pub fn recover(&self, home: &Path) -> Result<()> {
        let journal = self.root.join(JOURNAL);
        let names: Vec<String> = match fs::read(&journal) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("the restore journal is damaged")?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Leftovers of a restore that ended well or never began.
                let _ = fs::remove_dir_all(self.root.join(STAGING));
                let _ = fs::remove_dir_all(self.root.join(ASIDE));
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        let (staging, aside) = (self.root.join(STAGING), self.root.join(ASIDE));
        // A name that left the staging folder is in place. It goes back there
        // rather than away, so that this too can be cut short and run again.
        for relative in names.iter().filter(|name| is_inside(name)) {
            let (ready, target) = (staging.join(relative), home.join(relative));
            if !ready.exists() && target.is_file() {
                relocate(&target, &ready).with_context(|| format!("undoing {relative}"))?;
                drop_empty_parents(&target, home);
            }
        }
        if aside.exists() {
            for (relative, path) in all_files(&aside)? {
                relocate(&path, &home.join(&relative)).with_context(|| format!("putting back {relative}"))?;
            }
        }
        fs::remove_file(&journal)?;
        let _ = fs::remove_dir_all(staging);
        let _ = fs::remove_dir_all(aside);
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
            // The schedule lives in the same folder and is not an index.
            let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            if path.extension().is_some_and(|e| e == "json") && self.manifest_path(id).is_ok() {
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

    fn plenty(_: u64) -> Result<()> {
        Ok(())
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
        let first = store.create(&home, "a1".into(), Kind::Manual, "", &plenty, &|_, _| {}).unwrap();
        assert_eq!((first.files, first.bytes, first.new_bytes), (2, 6, 3));

        put(&home, "world/level.dat", "due");
        put(&home, "world/DIM1/new.mca", "nuovo");
        fs::remove_file(home.join("world/copy.dat")).unwrap();
        store.restore(&home, "a1", &plenty, &|_, _| {}).unwrap();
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
        store.create(&home, "a1".into(), Kind::Manual, "", &plenty, &|_, _| {}).unwrap();
        let blob = fs::read_dir(temp.0.join("store/blobs")).unwrap().next().unwrap().unwrap().path();
        fs::write(blob, "altro").unwrap();
        put(&home, "a", "dopo");
        put(&home, "b", "resta");
        assert!(store.restore(&home, "a1", &plenty, &|_, _| {}).is_err());
        assert_eq!(get(&home, "a").as_deref(), Some("dopo"));
        assert_eq!(get(&home, "b").as_deref(), Some("resta"));
    }

    #[test]
    fn pruning_keeps_manual_backups_and_shared_blobs() {
        let temp = Temp::new("prune");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        put(&home, "same", "comune");
        store.create(&home, "a0".into(), Kind::Manual, "", &plenty, &|_, _| {}).unwrap();
        for id in ["a1", "a2", "a3"] {
            put(&home, "changing", id);
            store.create(&home, id.into(), Kind::Auto, "", &plenty, &|_, _| {}).unwrap();
        }
        store.prune(Kind::Auto, 1).unwrap();
        let ids: Vec<String> = store.list().unwrap().into_iter().map(|i| i.id).collect();
        assert_eq!(ids, ["a3", "a0"]);
        assert_eq!(fs::read_dir(temp.0.join("store/blobs")).unwrap().count(), 2);
        store.restore(&home, "a0", &plenty, &|_, _| {}).unwrap();
        assert!(store.delete("../a0").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_does_not_stop_a_move() {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = Temp::new("held");
        put(&temp.0, "a", "x");
        let held = fs::File::options().read(true).share_mode(0).open(temp.0.join("a")).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(held);
        });
        relocate(&temp.0.join("a"), &temp.0.join("b")).unwrap();
        release.join().unwrap();
        assert_eq!(get(&temp.0, "b").as_deref(), Some("x"));
    }

    /// A folder where the backup has a file: the swap fails after it began.
    #[test]
    fn a_restore_that_fails_halfway_puts_everything_back() {
        let temp = Temp::new("rollback");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        put(&home, "a.dat", "vecchio a");
        put(&home, "world/z.dat", "vecchio z");
        store.create(&home, "a1".into(), Kind::Manual, "", &plenty, &|_, _| {}).unwrap();
        put(&home, "a.dat", "nuovo a");
        fs::remove_file(home.join("world/z.dat")).unwrap();
        // Skipped files are not moved, so this folder stays in the way.
        put(&home, "world/z.dat/session.lock", "x");
        put(&home, "world/region/r.mca", "nuovo r");

        let error = store.restore(&home, "a1", &plenty, &|_, _| {}).unwrap_err();
        assert!(error.to_string().contains("tornati al loro posto"), "{error:#}");
        assert_eq!(get(&home, "a.dat").as_deref(), Some("nuovo a"));
        assert_eq!(get(&home, "world/region/r.mca").as_deref(), Some("nuovo r"));
        assert!(!temp.0.join("store").join(JOURNAL).exists());
    }

    #[test]
    fn a_restore_cut_by_a_power_failure_is_undone() {
        for placed in [0, 1, 2] {
            let temp = Temp::new(&format!("power{placed}"));
            let (home, root) = (temp.0.join("home"), temp.0.join("store"));
            let store = Snapshots::new(root.clone());
            put(&home, "b.dat", "server");
            put(&root, "restore.tmp/a.dat", "backup");
            put(&root, "restore.tmp/b.dat", "backup");
            fs::write(root.join(JOURNAL), r#"["a.dat","b.dat"]"#).unwrap();
            if placed > 0 {
                relocate(&home.join("b.dat"), &root.join(ASIDE).join("b.dat")).unwrap();
                relocate(&root.join(STAGING).join("a.dat"), &home.join("a.dat")).unwrap();
            }
            if placed > 1 {
                relocate(&root.join(STAGING).join("b.dat"), &home.join("b.dat")).unwrap();
            }
            // The undoing itself is cut short once, after its first half.
            if placed > 1 {
                relocate(&home.join("b.dat"), &root.join(STAGING).join("b.dat")).unwrap();
                relocate(&root.join(ASIDE).join("b.dat"), &home.join("b.dat")).unwrap();
            }
            store.recover(&home).unwrap();
            assert_eq!(get(&home, "b.dat").as_deref(), Some("server"), "{placed}");
            assert!(!home.join("a.dat").exists() && !root.join(JOURNAL).exists());
        }
    }

    #[test]
    fn a_full_disk_stops_before_anything_changes() {
        let temp = Temp::new("full");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        let full = |_: u64| -> Result<()> { bail!("disk full") };
        put(&home, "a", "prima");
        assert!(store.create(&home, "a1".into(), Kind::Manual, "", &full, &|_, _| {}).is_err());
        assert!(store.list().unwrap().is_empty());
        store.create(&home, "a2".into(), Kind::Manual, "", &plenty, &|_, _| {}).unwrap();
        put(&home, "a", "dopo");
        assert!(store.restore(&home, "a2", &full, &|_, _| {}).is_err());
        assert_eq!(get(&home, "a").as_deref(), Some("dopo"));
    }

    #[test]
    fn a_schedule_does_not_keep_old_files_forever() {
        let temp = Temp::new("schedule");
        let (home, store) = (temp.0.join("home"), Snapshots::new(temp.0.join("store")));
        put(&temp.0.join("store"), "policy.json", r#"{"everyHours":1,"keep":1}"#);
        for id in ["a1", "a2", "a3"] {
            put(&home, "changing", id);
            store.create(&home, id.into(), Kind::Auto, "", &plenty, &|_, _| {}).unwrap();
        }
        store.prune(Kind::Auto, 1).unwrap();
        assert_eq!(fs::read_dir(temp.0.join("store/blobs")).unwrap().count(), 1);
    }
}
