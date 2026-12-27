//! Backups, diagnosis, metrics and the quick fixes they offer.

use crate::{
    diagnose,
    instances::{random_hex, Manager},
    metrics::{Sample, Series},
    snapshots::{now, Info, Kind, Snapshots},
};
use anyhow::{bail, ensure, Context, Result};
use cairn_protocol::{rpc::*, shim::Action};
use serde_json::{json, Value};
use std::{path::Path, path::PathBuf, sync::Arc, time::Duration};
use tokio::time::{sleep, Instant};

const POLICY: &str = "policy.json";
/// Left free for the system and for running servers, which break on a full disk.
const DISK_RESERVE: u64 = 512 * 1024 * 1024;
const SAVE_TIMEOUT: Duration = Duration::from_secs(90);

/// Marks an instance whose files are being copied or replaced.
pub(crate) struct Busy {
    manager: Arc<Manager>,
    id: String,
    /// A restore must also keep the server from starting.
    exclusive: bool,
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.manager.busy.lock().unwrap().remove(&self.id);
    }
}

impl Manager {
    fn backup_root(&self, id: &str) -> PathBuf {
        self.dirs.data.join("snapshots").join(id)
    }

    pub(crate) fn snapshots(&self, id: &str) -> Snapshots {
        Snapshots::new(self.backup_root(id))
    }

    /// Refuses to fill the disk that holds the servers and the backups.
    pub(crate) fn room(&self, needed: u64) -> Result<()> {
        room_on(self.platform.as_ref(), &self.dirs.data, needed)
    }

    /// Undoes a restore that was cut short, before anything uses the files.
    pub(crate) fn recover_restore(&self, id: &str) -> Result<()> {
        self.snapshots(id)
            .recover(&self.home(id))
            .context("un ripristino era rimasto a metà e non riesco ad annullarlo")
    }

    pub(crate) fn claim(self: &Arc<Self>, id: &str, exclusive: bool) -> Result<Busy> {
        let mut busy = self.busy.lock().unwrap();
        ensure!(!busy.contains_key(id), "another backup or restore is running for this server");
        busy.insert(id.to_owned(), exclusive);
        Ok(Busy { manager: self.clone(), id: id.to_owned(), exclusive })
    }

    /// Refused while the files are being replaced.
    pub(crate) fn ensure_not_restoring(&self, id: &str) -> Result<()> {
        ensure!(
            self.busy.lock().unwrap().get(id) != Some(&true),
            "the server files are being changed (restore or mod change): wait a moment"
        );
        Ok(())
    }

    /// Saves the server before its content changes. One backup covers several
    /// changes made while the server has not run in between.
    pub(crate) async fn back_up_before_change(self: &Arc<Self>, busy: &Busy, note: &str) -> Result<()> {
        let snapshots = self.snapshots(&busy.id);
        let ran = std::fs::metadata(self.home(&busy.id).join("last-exit.json"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let covered =
            snapshots.list()?.first().is_some_and(|b| b.kind == Kind::BeforeChange && b.created_at > ran);
        if covered {
            return Ok(());
        }
        let job = self.jobs.add("Backup di sicurezza");
        match self.back_up(job, busy, Kind::BeforeChange, note).await {
            Ok(info) => self.finish(job, JobState::Done, Some(json!(info)), None),
            Err(e) => {
                self.finish(job, JobState::Failed, None, Some(format!("{e:#}")));
                return Err(e.context("nothing was changed: the backup made first failed"));
            }
        }
        tokio::task::spawn_blocking(move || snapshots.prune(Kind::BeforeChange, 10)).await?
    }

    pub fn backups(&self, id: &str) -> Result<Value> {
        self.spec(id)?;
        Ok(json!({ "backups": self.snapshots(id).list()?, "policy": self.policy(id) }))
    }

    fn policy(&self, id: &str) -> BackupPolicy {
        std::fs::read(self.backup_root(id).join(POLICY))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn set_policy(&self, id: &str, policy: BackupPolicy) -> Result<()> {
        self.spec(id)?;
        ensure!(policy.every_hours <= 24 * 30, "the interval is over a month");
        ensure!((1..=500).contains(&policy.keep), "keep between 1 and 500 backups");
        let root = self.backup_root(id);
        std::fs::create_dir_all(&root)?;
        std::fs::write(root.join(POLICY), serde_json::to_vec(&policy)?)?;
        Ok(())
    }

    pub async fn delete_backup(self: &Arc<Self>, id: &str, backup: &str) -> Result<()> {
        self.spec(id)?;
        let _busy = self.claim(id, false)?;
        let (snapshots, backup) = (self.snapshots(id), backup.to_owned());
        tokio::task::spawn_blocking(move || snapshots.delete(&backup)).await?
    }

    /// Runs as a job. It is cancellable only if the work says so with
    /// `jobs.will_ask`, so a copy is never cut in half.
    pub(crate) fn run_job<F>(self: &Arc<Self>, title: &str, work: impl FnOnce(Arc<Self>, u64) -> F) -> u64
    where
        F: std::future::Future<Output = Result<Value>> + Send + 'static,
    {
        let job = self.jobs.add(title);
        let task = work(self.clone(), job);
        let manager = self.clone();
        tokio::spawn(async move {
            match task.await {
                Ok(result) => manager.finish(job, JobState::Done, Some(result), None),
                Err(e) => manager.finish(job, JobState::Failed, None, Some(format!("{e:#}"))),
            }
        });
        job
    }

    pub fn backup_job(self: &Arc<Self>, params: BackupCreateParams) -> Result<u64> {
        self.spec(&params.instance_id)?;
        let busy = self.claim(&params.instance_id, false)?;
        Ok(self.run_job("Backup", |manager, job| async move {
            let info = manager.back_up(job, &busy, Kind::Manual, params.note.trim()).await?;
            Ok(json!(info))
        }))
    }

    /// Copies the server's files, pausing its own saving while it runs.
    async fn back_up(self: &Arc<Self>, job: u64, busy: &Busy, kind: Kind, note: &str) -> Result<Info> {
        let id = busy.id.clone();
        let spec = self.spec(&id)?;
        let running = self.ask(&id, Action::Status).await.is_some();
        // Arnis writes land at any moment and its console takes no orders.
        ensure!(
            !(running && self.is_live(&id)),
            "ferma prima il Live One World: mentre è acceso il mondo cambia di continuo"
        );
        let _paused = match (running && spec.server.is_some(), busy.exclusive) {
            (true, false) => Some(self.pause_saving(job, &id).await?),
            _ => None,
        };
        let (snapshots, home) = (self.snapshots(&id), self.home(&id));
        let manager = self.clone();
        let backup = format!("{:x}-{}", now(), random_hex(3)?);
        let note: String = note.chars().take(200).collect();
        tokio::task::spawn_blocking(move || {
            snapshots.create(&home, backup, kind, &note, &|bytes| manager.room(bytes), &|done, total| {
                manager.progress(job, "saving files", done, total)
            })
        })
        .await?
    }

    async fn pause_saving(self: &Arc<Self>, job: u64, id: &str) -> Result<SavingPaused> {
        self.progress(job, "asking the server to save", 0, None);
        let log = self.home(id).join("console.log");
        let mut from = std::fs::metadata(&log).map_or(0, |m| m.len());
        self.command(id, "save-off".into()).await?;
        // From here on, saving is switched back on however we leave.
        let paused = SavingPaused { manager: self.clone(), id: id.to_owned() };
        self.command(id, "save-all flush".into()).await?;
        let deadline = Instant::now() + SAVE_TIMEOUT;
        loop {
            let (lines, next) = crate::instances::read_lines(&log, from)?;
            from = next;
            let saved = lines.iter().any(|l| {
                crate::metrics::split_line(l).is_some_and(|(p, t)| {
                    // "Saved the world" is what versions before 1.13 print.
                    p.ends_with("INFO") && matches!(t, "Saved the game" | "Saved the world")
                })
            });
            if saved {
                return Ok(paused);
            }
            if Instant::now() >= deadline {
                bail!("the server did not confirm the save: try again once it has finished starting");
            }
            sleep(Duration::from_millis(100)).await;
        }
    }

    pub async fn restore_job(self: &Arc<Self>, id: &str, backup: &str) -> Result<u64> {
        self.spec(id)?;
        let busy = {
            // Under the same lock as `start`, so the two cannot overlap.
            let _guard = self.transition.lock().await;
            ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
            self.claim(id, true)?
        };
        let backup = backup.to_owned();
        ensure!(self.snapshots(id).list()?.iter().any(|b| b.id == backup), "no such backup");
        Ok(self.run_job("Ripristino", |manager, job| async move {
            let id = busy.id.clone();
            manager.back_up(job, &busy, Kind::BeforeRestore, "prima del ripristino").await?;
            let (snapshots, home) = (manager.snapshots(&id), manager.home(&id));
            let progress = manager.clone();
            let source = backup.clone();
            tokio::task::spawn_blocking(move || {
                snapshots.restore(&home, &source, &|bytes| progress.room(bytes), &|done, total| {
                    progress.progress(job, "restoring", done, total)
                })
            })
            .await??;
            manager.adopt_properties(&id)?;
            manager.audit(&id, "restore", "", &backup)?;
            drop(busy);
            Ok(Value::Null)
        }))
    }

    /// A restored server.properties must not change how the server is exposed.
    fn adopt_properties(&self, id: &str) -> Result<()> {
        let Some(server) = self.spec(id)?.server else { return Ok(()) };
        crate::servers::apply_network(&self.home(id), server.port, server.lan)
    }

    /// Called once a minute: backs up running servers whose turn has come.
    pub async fn scheduled_backups(self: &Arc<Self>) -> Result<()> {
        let specs = self.store.lock().unwrap().list()?;
        for spec in specs {
            let policy = self.policy(&spec.id);
            if policy.every_hours == 0
                || self.is_live(&spec.id)
                || self.ask(&spec.id, Action::Status).await.is_none()
            {
                continue;
            }
            let snapshots = self.snapshots(&spec.id);
            let newest = snapshots.list()?.into_iter().find(|b| b.kind == Kind::Auto);
            let due = newest.is_none_or(|b| now() >= b.created_at + u64::from(policy.every_hours) * 3600);
            if !due {
                continue;
            }
            let Ok(busy) = self.claim(&spec.id, false) else { continue };
            let job = self.jobs.add(&format!("Backup automatico: {}", spec.name));
            match self.back_up(job, &busy, Kind::Auto, "").await {
                Ok(info) => {
                    self.finish(job, JobState::Done, Some(json!(info)), None);
                    let keep = policy.keep as usize;
                    tokio::task::spawn_blocking(move || snapshots.prune(Kind::Auto, keep)).await??;
                }
                Err(e) => {
                    eprintln!("scheduled backup of '{}': {e:#}", spec.name);
                    self.finish(job, JobState::Failed, None, Some(format!("{e:#}")));
                }
            }
        }
        Ok(())
    }

    pub fn diagnose(&self, id: &str) -> Result<Value> {
        self.spec(id)?;
        let log = diagnose::read_tail(&self.home(id).join("console.log")).context("reading the console")?;
        Ok(json!(diagnose::analyse(&diagnose::rules(&self.dirs.data), &log)))
    }

    /// Takes one sample of every running server.
    pub async fn sample_metrics(&self) -> Result<()> {
        let mut running = Vec::new();
        for view in self.list().await? {
            if let Some(pid) = view.pid {
                running.push((view.spec.id, pid));
            }
        }
        let pids: Vec<u32> = running.iter().map(|(_, pid)| *pid).collect();
        let samples: Vec<(u32, Sample)> = self.probe.lock().unwrap().sample(&pids, now());
        let measured: Vec<String> = self.measurable(running.iter().map(|(id, _)| id.as_str()))?;
        let running_ids: Vec<String> = running.iter().map(|(id, _)| id.clone()).collect();
        let mut ask = Vec::new();
        let mut answered = Vec::new();
        {
            let mut all = self.metrics.lock().unwrap();
            all.retain(|id, _| running.iter().any(|(r, _)| r == id));
            for (id, pid) in running {
                let series: &mut Series = all.entry(id.clone()).or_default();
                series.follow(pid);
                if let Some((_, sample)) = samples.iter().find(|(p, _)| *p == pid) {
                    series.push(*sample);
                }
                let log = self.home(&id).join("console.log");
                if !std::mem::replace(&mut series.caught_up, true) {
                    // An engine that restarts finds "Done" and who joined there.
                    let earlier = std::fs::read(cairn_platform::previous_log(&log)).unwrap_or_default();
                    let lines: Vec<String> =
                        String::from_utf8_lossy(&earlier).lines().map(str::to_owned).collect();
                    series.read_console(&lines);
                }
                let (lines, next) = crate::instances::read_lines(&log, series.log_offset)?;
                let ticks = series.ticks_read;
                series.read_console(&lines);
                if series.bridge && series.ticks_read != ticks {
                    answered.push(id.clone());
                }
                series.log_offset = next;
                if measured.contains(&id) && series.due_for_tick_query(now()) {
                    ask.push(id);
                }
            }
        }
        for id in running_ids {
            let spec = self.spec(&id)?;
            if let Some(server) = spec.server.filter(|s| s.lan) {
                // No network is not an error: there is nobody to tell.
                let _ = cairn_network::announce_on_lan(&spec.name, server.port);
            }
        }
        for id in answered {
            self.govern(&id).await?;
        }
        for id in ask {
            // A server that just stopped is not an error.
            let _ = self.command(&id, "tick query".into()).await;
        }
        Ok(())
    }

    /// Servers in automatic mode whose version understands `tick query`.
    fn measurable<'a>(&self, running: impl Iterator<Item = &'a str>) -> Result<Vec<String>> {
        let mut found = Vec::new();
        for id in running {
            let supported = self.spec(id)?.server.is_some_and(|s| crate::metrics::has_tick_query(&s.version));
            if supported && self.tuning(id).mode == cairn_adaptive_tuner::Mode::Auto {
                found.push(id.to_owned());
            }
        }
        Ok(found)
    }

    pub fn metrics(&self, id: &str) -> Result<Value> {
        let spec = self.spec(id)?;
        let all = self.metrics.lock().unwrap();
        let series = all.get(id);
        Ok(json!({
            "samples": series.map(|s| s.samples.iter().collect::<Vec<_>>()).unwrap_or_default(),
            "players": series.map(|s| s.players.iter().collect::<Vec<_>>()).unwrap_or_default(),
            "memoryLimitMb": spec.server.map(|s| s.memory_mb),
            "tick": series.and_then(|s| s.tick),
            "governor": series
                .and_then(|s| s.governor.as_ref())
                .map(|g| json!({ "view": g.view, "simulation": g.simulation })),
        }))
    }

    pub async fn set_memory(&self, id: &str, memory_mb: u32) -> Result<()> {
        let mut spec = self.spec(id)?;
        let mut server = spec.server.take().context("this is not a Minecraft server")?;
        let memory = crate::servers::memory_budget(&self.platform.host_info()?, Some(memory_mb))?;
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        for arg in &mut spec.args {
            if arg.starts_with("-Xms") {
                *arg = format!("-Xms{}M", memory.min(1024));
            } else if arg.starts_with("-Xmx") {
                *arg = format!("-Xmx{memory}M");
            }
        }
        let before = std::mem::replace(&mut server.memory_mb, memory);
        {
            let store = self.store.lock().unwrap();
            store.set_args(id, &spec.args)?;
            store.set_server(id, &server)?;
        }
        self.pin(id, cairn_adaptive_tuner::MEMORY, memory)?;
        self.audit(id, "memory", &before.to_string(), &memory.to_string())
    }

    pub async fn set_port(&self, id: &str, port: u16) -> Result<()> {
        let mut server = self.spec(id)?.server.context("this is not a Minecraft server")?;
        ensure!(port >= 1024, "choose a port from 1024 up");
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        // The old router mapping would point nowhere.
        self.release_port(id);
        crate::servers::apply_network(&self.home(id), port, server.lan)?;
        let before = std::mem::replace(&mut server.port, port);
        self.store.lock().unwrap().set_server(id, &server)?;
        self.audit(id, "port", &before.to_string(), &port.to_string())
    }
}

pub(crate) fn room_on(platform: &dyn cairn_platform::PlatformAdapter, dir: &Path, needed: u64) -> Result<()> {
    // When the system cannot tell, the write itself will.
    platform.free_space(dir).map_or(Ok(()), |free| enough_room(needed, free))
}

fn enough_room(needed: u64, free: u64) -> Result<()> {
    const MB: u64 = 1024 * 1024;
    ensure!(
        free >= needed.saturating_add(DISK_RESERVE),
        "spazio su disco insufficiente: servono {} MB liberi, ce ne sono {}",
        needed.saturating_add(DISK_RESERVE).div_ceil(MB),
        free / MB
    );
    Ok(())
}

struct SavingPaused {
    manager: Arc<Manager>,
    id: String,
}

impl Drop for SavingPaused {
    fn drop(&mut self) {
        let (manager, id) = (self.manager.clone(), std::mem::take(&mut self.id));
        tokio::spawn(async move {
            if let Err(e) = manager.command(&id, "save-on".into()).await {
                eprintln!("could not switch saving back on for {id}: {e:#}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_space_is_always_left_free() {
        assert!(enough_room(100, DISK_RESERVE + 100).is_ok());
        assert!(enough_room(101, DISK_RESERVE + 100).is_err());
        assert!(enough_room(u64::MAX, u64::MAX - 1).is_err());
    }
}
