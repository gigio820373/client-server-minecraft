//! SQLite persistence with versioned migrations. Append new files to
//! `MIGRATIONS`; never edit a released one.

use anyhow::{Context, Result};
use cairn_core::{InstanceSpec, JavaRuntime, Lifecycle};
use rusqlite::{params, Connection, OptionalExtension, Row};
use rusqlite_migration::{Migrations, M};
use std::path::Path;

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_servers.sql"),
    include_str!("../migrations/0003_audit.sql"),
];

/// One change Cairn made to a server, for the user to read back.
#[derive(Debug, serde::Serialize)]
pub struct AuditEntry {
    pub at: i64,
    pub key: String,
    pub old: String,
    pub new: String,
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::init(db)
    }

    fn init(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        Migrations::new(MIGRATIONS.iter().map(|sql| M::up(sql)).collect())
            .to_latest(&mut db)
            .context("migrating the database")?;
        Ok(Self { db })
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
        Ok(())
    }

    pub fn set_args(&self, id: &str, args: &[String]) -> Result<()> {
        self.db.execute(
            "UPDATE instance SET args = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(args)?],
        )?;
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

    #[test]
    fn roundtrip_and_unique_name() {
        let store = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let spec = InstanceSpec {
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
        };
        store.insert(&spec).unwrap();
        assert_eq!(store.get("a").unwrap(), Some(spec.clone()));
        let clash = InstanceSpec { id: "b".into(), name: "survival".into(), ..spec };
        assert!(store.insert(&clash).is_err());
        store.delete("a").unwrap();
        assert!(store.list().unwrap().is_empty());
    }
}
