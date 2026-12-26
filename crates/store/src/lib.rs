//! SQLite persistence with versioned migrations. Append new files to
//! `MIGRATIONS`; never edit a released one.

use anyhow::{Context, Result};
use cairn_core::{InstanceSpec, JavaRuntime, Lifecycle};
use rusqlite::{params, Connection, OptionalExtension, Row};
use rusqlite_migration::{Migrations, M};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_servers.sql"),
    include_str!("../migrations/0003_audit.sql"),
    include_str!("../migrations/0004_worlds.sql"),
];

const COPY: &str = ".copy";

/// A complete, compact copy; the old one is replaced only once it is ready.
fn copy_to(db: &Connection, target: &Path) -> Result<()> {
    let partial = beside(target, ".tmp");
    match fs::remove_file(&partial) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    db.execute("VACUUM INTO ?1", [partial.to_str().context("the data folder is not valid Unicode")?])?;
    sync(&partial)?;
    fs::rename(partial, target)?;
    Ok(())
}

/// One change Cairn made to a server, for the user to read back.
#[derive(Debug, serde::Serialize)]
pub struct AuditEntry {
    pub at: i64,
    pub key: String,
    pub old: String,
    pub new: String,
}

/// A world Cairn knows, in a server (`place`) or in its own library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub id: String,
    pub name: String,
    /// How it came: "new", "import", "copy", "backup", "arnis" or "server".
    pub origin: String,
    /// The server and the folder it has there.
    pub place: Option<(String, String)>,
    pub trashed_at: Option<i64>,
    pub created_at: i64,
}

fn world_from_row(row: &Row) -> rusqlite::Result<World> {
    let instance: Option<String> = row.get("instance_id")?;
    let folder: Option<String> = row.get("folder")?;
    Ok(World {
        id: row.get("id")?,
        name: row.get("name")?,
        origin: row.get("origin")?,
        place: instance.zip(folder),
        trashed_at: row.get("trashed_at")?,
        created_at: row.get("created_at")?,
    })
}

pub struct Store {
    db: Connection,
    path: Option<PathBuf>,
    /// The damaged file that `open` had to set aside, if any.
    pub damaged: Option<Damaged>,
}

/// What happened to a database that could not be read. Nothing is deleted.
#[derive(Debug, Clone)]
pub struct Damaged {
    pub kept_as: PathBuf,
    /// False when there was no usable copy and the list of servers is empty.
    pub copy_used: bool,
}

/// `cairn.db` -> `cairn.db.<suffix>`
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// A connection to a file that SQLite can read from end to end.
fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    let verdict: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if verdict == "ok" {
        return Ok(db);
    }
    let code = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
    Err(rusqlite::Error::SqliteFailure(code, Some(verdict)))
}

/// Locked or unreadable for lack of permission is not damaged.
fn is_damage(error: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    matches!(error.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase))
}

/// Moves the database out of the way together with its journal, which must not
/// be replayed over the copy that takes its place.
fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let kept_as = beside(path, &format!(".damaged-{now}"));
    for suffix in ["-wal", "-shm", ""] {
        match fs::rename(beside(path, suffix), beside(&kept_as, suffix)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(kept_as)
}

/// Puts the last good copy in place, whole or not at all.
fn bring_back(copy: &Path, path: &Path) -> Result<()> {
    let partial = beside(path, ".tmp");
    fs::copy(copy, &partial)?;
    sync(&partial)?;
    fs::rename(partial, path)?;
    Ok(())
}

fn sync(path: &Path) -> io::Result<()> {
    fs::File::options().write(true).open(path)?.sync_all()
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let copy = beside(path, COPY);
        // SQLite would create a missing file and call it fine.
        let copy_is_good = || copy.is_file() && connect(&copy).is_ok();
        // Gone or empty is a new installation only when there is no copy: it is
        // also what a power failure leaves while the copy is coming back.
        let blank = fs::metadata(path).map_or(true, |m| m.len() == 0);
        let failure = if blank { None } else { connect(path).err() };
        let lost = match &failure {
            Some(e) => is_damage(e),
            None => blank && copy_is_good(),
        };
        let mut damaged = None;
        if lost {
            let kept_as = set_aside(path).with_context(|| format!("setting aside {}", path.display()))?;
            let copy_used = copy_is_good();
            if copy_used {
                bring_back(&copy, path)?;
            }
            damaged = Some(Damaged { kept_as, copy_used });
        } else if let Some(e) = failure {
            return Err(e).with_context(|| format!("opening {}", path.display()));
        }
        let db = connect(path).with_context(|| format!("opening {}", path.display()))?;
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if (1..MIGRATIONS.len()).contains(&(version as usize)) {
            // The way back, should an update go wrong.
            copy_to(&db, &beside(path, &format!(".v{version}")))
                .context("copying the database before updating it")?;
        }
        let mut store = Self::init(db)?;
        (store.path, store.damaged) = (Some(path.to_owned()), damaged);
        store.keep_copy();
        Ok(store)
    }

    /// Refreshes the copy that `open` falls back on. A server never fails to be
    /// created because this did.
    fn keep_copy(&self) {
        let Some(path) = &self.path else { return };
        if let Err(e) = copy_to(&self.db, &beside(path, COPY)) {
            eprintln!("copying the database: {e:#}");
        }
    }

    fn init(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        Migrations::new(MIGRATIONS.iter().map(|sql| M::up(sql)).collect())
            .to_latest(&mut db)
            .context("migrating the database")?;
        Ok(Self { db, path: None, damaged: None })
    }

    pub fn insert(&self, spec: &InstanceSpec) -> Result<()> {
        let lifecycle = match spec.lifecycle {
            Lifecycle::StopWithDaemon => "stop_with_daemon",
            Lifecycle::KeepRunning => "keep_running",
        };
        self.db
            .execute(
                "INSERT INTO instance (id, name, program, args, cwd, stop_command, stop_timeout_secs, lifecycle, server_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    spec.id,
                    spec.name,
                    spec.program,
                    serde_json::to_string(&spec.args)?,
                    spec.cwd,
                    spec.stop_command,
                    i64::try_from(spec.stop_timeout_secs)?,
                    lifecycle,
                    spec.server.as_ref().map(serde_json::to_string).transpose()?,
                ],
            )
            .with_context(|| format!("creating instance '{}'", spec.name))?;
        self.keep_copy();
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<InstanceSpec>> {
        Ok(self.db.query_row("SELECT * FROM instance WHERE id = ?1", [id], from_row).optional()?)
    }

    pub fn list(&self) -> Result<Vec<InstanceSpec>> {
        let mut statement = self.db.prepare("SELECT * FROM instance ORDER BY created_at, name")?;
        let rows = statement.query_map([], from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_server(&self, id: &str, server: &cairn_core::ServerInfo) -> Result<()> {
        self.db.execute(
            "UPDATE instance SET server_json = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(server)?],
        )?;
        self.keep_copy();
        Ok(())
    }

    pub fn set_args(&self, id: &str, args: &[String]) -> Result<()> {
        self.db.execute(
            "UPDATE instance SET args = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(args)?],
        )?;
        Ok(())
    }

    /// Points a server at another Java. Read again here: the rest may have
    /// changed while that Java was being downloaded.
    pub fn set_java(&self, id: &str, program: &str, java_id: &str) -> Result<()> {
        let mut server = self.get(id)?.and_then(|spec| spec.server).context("no such instance")?;
        server.java_id = java_id.to_owned();
        self.db.execute(
            "UPDATE instance SET program = ?2, server_json = ?3 WHERE id = ?1",
            params![id, program, serde_json::to_string(&server)?],
        )?;
        self.keep_copy();
        Ok(())
    }

    pub fn audit(&self, instance: &str, key: &str, old: &str, new: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO config_audit_log (at, instance_id, key, old, new)
             VALUES (unixepoch(), ?1, ?2, ?3, ?4)",
            params![instance, key, old, new],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn audit_log(&self, instance: &str, limit: u32) -> Result<Vec<AuditEntry>> {
        let mut statement = self.db.prepare(
            "SELECT at, key, old, new FROM config_audit_log
             WHERE instance_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![instance, limit], |r| {
            Ok(AuditEntry { at: r.get(0)?, key: r.get(1)?, old: r.get(2)?, new: r.get(3)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM instance WHERE id = ?1", [id])?;
        self.keep_copy();
        Ok(())
    }

    pub fn worlds(&self) -> Result<Vec<World>> {
        let mut statement = self.db.prepare("SELECT * FROM world ORDER BY created_at DESC, rowid DESC")?;
        let rows = statement.query_map([], world_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn world(&self, id: &str) -> Result<Option<World>> {
        Ok(self.db.query_row("SELECT * FROM world WHERE id = ?1", [id], world_from_row).optional()?)
    }

    /// Adds the world, or records where it is now. `created_at` never changes.
    pub fn save_world(&self, world: &World) -> Result<()> {
        let (instance, folder) = world.place.clone().unzip();
        self.db.execute(
            "INSERT INTO world (id, name, origin, instance_id, folder, trashed_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, instance_id = excluded.instance_id,
                 folder = excluded.folder, trashed_at = excluded.trashed_at",
            params![world.id, world.name, world.origin, instance, folder, world.trashed_at, world.created_at],
        )?;
        self.keep_copy();
        Ok(())
    }

    pub fn delete_world(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM world WHERE id = ?1", [id])?;
        self.keep_copy();
        Ok(())
    }

    pub fn save_runtime(&self, runtime: &JavaRuntime) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO java_runtime (id, vendor, major, version, arch, executable, managed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                runtime.id,
                runtime.vendor,
                runtime.major,
                runtime.version,
                runtime.arch,
                runtime.executable.to_str().context("Java path is not valid Unicode")?,
                runtime.managed,
            ],
        )?;
        Ok(())
    }

    pub fn delete_runtime(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM java_runtime WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Managed runtimes first, then the most recent.
    pub fn runtimes(&self) -> Result<Vec<JavaRuntime>> {
        let mut statement = self.db.prepare(
            "SELECT * FROM java_runtime ORDER BY major, managed DESC, installed_at DESC, rowid DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(JavaRuntime {
                id: row.get("id")?,
                vendor: row.get("vendor")?,
                major: row.get("major")?,
                version: row.get("version")?,
                arch: row.get("arch")?,
                executable: row.get::<_, String>("executable")?.into(),
                managed: row.get("managed")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn from_row(row: &Row) -> rusqlite::Result<InstanceSpec> {
    let args: String = row.get("args")?;
    let lifecycle: String = row.get("lifecycle")?;
    Ok(InstanceSpec {
        id: row.get("id")?,
        name: row.get("name")?,
        program: row.get("program")?,
        args: serde_json::from_str(&args).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
        cwd: row.get("cwd")?,
        stop_command: row.get("stop_command")?,
        stop_timeout_secs: row.get::<_, i64>("stop_timeout_secs")?.max(0) as u64,
        server: row
            .get::<_, Option<String>>("server_json")?
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
            })?,
        lifecycle: if lifecycle == "keep_running" {
            Lifecycle::KeepRunning
        } else {
            Lifecycle::StopWithDaemon
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> InstanceSpec {
        InstanceSpec {
            id: "a".into(),
            name: "Survival".into(),
            program: "java".into(),
            args: vec!["-jar".into(), "server con spazi è.jar".into()],
            cwd: None,
            stop_command: "stop".into(),
            stop_timeout_secs: 60,
            lifecycle: Lifecycle::KeepRunning,
            server: Some(cairn_core::ServerInfo {
                provider: "paper".into(),
                version: "26.3".into(),
                build: Some("278".into()),
                java_id: "temurin-25".into(),
                memory_mb: 2048,
                port: 25565,
                lan: false,
            }),
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cairn store è {name} {}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_damaged_database_comes_back_from_its_copy() {
        let dir = folder("damaged");
        let path = dir.join("cairn.db");
        let store = Store::open(&path).unwrap();
        assert!(store.damaged.is_none());
        store.insert(&sample()).unwrap();
        drop(store);

        fs::write(&path, "not a database, much longer than a header ".repeat(40)).unwrap();
        let store = Store::open(&path).unwrap();
        assert_eq!(store.get("a").unwrap(), Some(sample()));
        let damaged = store.damaged.clone().unwrap();
        assert!(damaged.copy_used);
        assert!(fs::read_to_string(damaged.kept_as).unwrap().starts_with("not a database"));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// What a power failure leaves while the copy is coming back.
    #[test]
    fn a_missing_or_empty_database_never_replaces_the_copy() {
        for empty in [false, true] {
            let dir = folder(&format!("blank{empty}"));
            let path = dir.join("cairn.db");
            let store = Store::open(&path).unwrap();
            store.insert(&sample()).unwrap();
            drop(store);
            fs::remove_file(&path).unwrap();
            if empty {
                fs::write(&path, "").unwrap();
            }
            for first in [true, false] {
                let store = Store::open(&path).unwrap();
                assert_eq!(store.list().unwrap().len(), 1);
                assert_eq!(store.damaged.is_some(), first);
            }
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn without_a_copy_the_damaged_file_is_kept_and_cairn_opens() {
        let dir = folder("nocopy");
        let path = dir.join("cairn.db");
        fs::write(&path, "x".repeat(5000)).unwrap();
        let store = Store::open(&path).unwrap();
        assert!(store.list().unwrap().is_empty());
        let damaged = store.damaged.clone().unwrap();
        assert!(!damaged.copy_used && damaged.kept_as.exists());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_update_keeps_the_database_it_started_from() {
        let dir = folder("update");
        let path = dir.join("cairn.db");
        let mut old = Connection::open(&path).unwrap();
        Migrations::new(vec![M::up(MIGRATIONS[0])]).to_latest(&mut old).unwrap();
        drop(old);
        drop(Store::open(&path).unwrap());
        let version = |file: &Path| -> i64 {
            Connection::open(file).unwrap().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
        };
        assert_eq!((version(&dir.join("cairn.db.v1")), version(&path)), (1, MIGRATIONS.len() as i64));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_world_moves_and_goes_with_its_server() {
        let store = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        store.insert(&sample()).unwrap();
        let mut world = World {
            id: "w".into(),
            name: "Città".into(),
            origin: "import".into(),
            place: None,
            trashed_at: Some(5),
            created_at: 3,
        };
        store.save_world(&world).unwrap();
        // The trash and a server exclude each other.
        world.place = Some(("a".into(), "world".into()));
        assert!(store.save_world(&world).is_err());
        world.trashed_at = None;
        store.save_world(&world).unwrap();
        assert_eq!(store.world("w").unwrap(), Some(world.clone()));
        let other = World { id: "x".into(), ..world };
        assert!(store.save_world(&other).is_err());
        store.delete("a").unwrap();
        assert!(store.worlds().unwrap().is_empty());
    }

    #[test]
    fn roundtrip_and_unique_name() {
        let store = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let spec = sample();
        store.insert(&spec).unwrap();
        assert_eq!(store.get("a").unwrap(), Some(spec.clone()));
        let clash = InstanceSpec { id: "b".into(), name: "survival".into(), ..spec.clone() };
        assert!(store.insert(&clash).is_err());
        let server = cairn_core::ServerInfo { java_id: "temurin-26".into(), ..spec.server.clone().unwrap() };
        store.set_java("a", "java26", "temurin-26").unwrap();
        let moved = store.get("a").unwrap().unwrap();
        assert_eq!((moved.program.as_str(), moved.server), ("java26", Some(server)));
        assert_eq!(moved.args, spec.args);

        store.delete("a").unwrap();
        assert!(store.list().unwrap().is_empty());
    }
}
