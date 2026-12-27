//! Instance lifecycle. The source of truth for "is it running" is the shim
//! answering on its endpoint; the files in `run/` let a new daemon find it.

use anyhow::{bail, ensure, Context, Result};
use cairn_core::{InstanceSpec, InstanceState, Lifecycle};
use cairn_platform::{previous_log, rotate_log, AppDirs, PlatformAdapter, ProcessIdentity};
use cairn_protocol::{rpc::*, shim::*};
use cairn_store::Store;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::{
    collections::HashMap,
    io::SeekFrom,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::broadcast,
    time::{sleep, timeout, Instant},
};

const LOG_CHUNK: u64 = 256 * 1024;
const SHIM_LOG_LIMIT: u64 = 1024 * 1024;
const MINECRAFT_FAILURES: &[&str] = &[
    "This crash report has been saved to",
    "Failed to start the minecraft server",
    "Encountered an unexpected exception",
    "FAILED TO BIND TO PORT",
];

pub struct Manager {
    pub(crate) platform: Arc<dyn PlatformAdapter>,
    pub(crate) dirs: AppDirs,
    shim: PathBuf,
    pub(crate) store: Mutex<Store>,
    pub(crate) vault: cairn_vault::Vault,
    /// Something the user must know about this start.
    notice: Option<String>,
    pub(crate) jobs: crate::jobs::Jobs,
    pub(crate) bots: Mutex<crate::bots::Bots>,
    pub(crate) remote: crate::remote::Hub,
    pub(crate) link: crate::link::Link,
    pub(crate) playit: Mutex<HashMap<String, crate::playit::Heard>>,
    /// Modpacks read and waiting for the user's review.
    pub(crate) drafts: Mutex<std::collections::BTreeMap<u64, Arc<crate::packs::Draft>>>,
    /// One Java install at a time: two servers may need the same runtime.
    pub(crate) java_install: tokio::sync::Mutex<()>,
    /// Open connections to the CairnAdmin plugin, by server.
    pub(crate) admin: Mutex<HashMap<String, Arc<crate::admin::Client>>>,
    pub(crate) map: crate::map_services::MapServices,
    /// One map at a time.
    pub(crate) arnis_turn: tokio::sync::Mutex<()>,
    /// Serialises start/delete/refresh so run files never change under them.
    pub(crate) transition: tokio::sync::Mutex<HashMap<String, Watch>>,
    /// Instances being backed up (false) or restored (true).
    pub(crate) busy: Mutex<HashMap<String, bool>>,
    pub(crate) probe: Mutex<crate::metrics::Probe>,
    pub(crate) metrics: Mutex<HashMap<String, crate::metrics::Series>>,
    events: broadcast::Sender<Event>,
    seq: AtomicU64,
}

#[derive(Clone, Copy)]
pub(crate) struct Watch {
    state: InstanceState,
    log_offset: u64,
}

pub fn random_hex(bytes: usize) -> Result<String> {
    let mut buf = vec![0; bytes];
    getrandom::getrandom(&mut buf).map_err(|e| anyhow::anyhow!("no system randomness: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

pub(crate) struct Files {
    launch: PathBuf,
    child: PathBuf,
    exit: PathBuf,
    pub(crate) log: PathBuf,
    home: PathBuf,
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

impl Manager {
    pub fn new(platform: Arc<dyn PlatformAdapter>, dirs: AppDirs, shim: PathBuf) -> Result<Self> {
        let store = Store::open(&dirs.database())?;
        let notice = store.damaged.as_ref().map(|d| {
            let outcome = if d.copy_used {
                "Ho ripreso l'ultima copia buona."
            } else {
                "Non c'era una copia: i server non compaiono, ma le loro cartelle sono intatte."
            };
            format!(
                "L'elenco dei server era danneggiato. {outcome} Il file rovinato è qui: {}",
                d.kept_as.display()
            )
        });
        let (adapter, data) = (platform.clone(), dirs.data.clone());
        let vault = cairn_vault::Vault::open(dirs.data.join("vault"), cairn_vault::Http::new()?)?
            .with_room(Box::new(move |bytes| crate::data::room_on(adapter.as_ref(), &data, bytes)));
        // Drafts do not survive a restart.
        let _ = std::fs::remove_dir_all(dirs.data.join("drafts"));
        cairn_java::discard_leftovers(&dirs.data.join("java"));
        Ok(Self {
            vault,
            notice,
            drafts: Default::default(),
            jobs: Default::default(),
            bots: Default::default(),
            remote: Default::default(),
            link: Default::default(),
            playit: Default::default(),
            java_install: Default::default(),
            arnis_turn: Default::default(),
            admin: Default::default(),
            map: crate::map_services::MapServices::new()?,
            busy: Default::default(),
            probe: Default::default(),
            metrics: Default::default(),
            platform,
            dirs,
            shim,
            store: Mutex::new(store),
            transition: Default::default(),
            events: broadcast::channel(1024).0,
            seq: AtomicU64::new(0),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn info(&self) -> Result<serde_json::Value> {
        let host = self.platform.host_info()?;
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL_VERSION,
            "os": host.os,
            "arch": format!("{:?}", host.arch),
            "totalRamBytes": host.total_ram_bytes,
            "dataDir": self.dirs.data,
            "pid": std::process::id(),
            "notice": self.notice,
        }))
    }

    pub(crate) fn home(&self, id: &str) -> PathBuf {
        self.files(id).home
    }

    pub(crate) fn files(&self, id: &str) -> Files {
        let home = self.dirs.instances().join(id);
        let run = self.dirs.run();
        Files {
            launch: run.join(format!("{id}.launch.json")),
            child: run.join(format!("{id}.child.json")),
            exit: home.join("last-exit.json"),
            log: home.join("console.log"),
            home,
        }
    }

    pub(crate) fn spec(&self, id: &str) -> Result<InstanceSpec> {
        // Ids reach the file system only after matching a database row.
        self.store.lock().unwrap().get(id)?.context("no such instance")
    }

    pub async fn create(&self, params: CreateParams) -> Result<InstanceSpec> {
        ensure!(!params.name.trim().is_empty(), "name is empty");
        ensure!(!params.program.is_empty(), "program is empty");
        ensure!(!params.stop_command.contains(['\n', '\r']), "stop command must be one line");
        ensure!(params.stop_timeout_secs <= 3600, "stop timeout is over one hour");
        let spec = InstanceSpec {
            id: random_hex(12)?,
            name: params.name.trim().to_owned(),
            program: params.program,
            args: params.args,
            cwd: params.cwd,
            stop_command: params.stop_command,
            stop_timeout_secs: params.stop_timeout_secs,
            lifecycle: params.lifecycle,
            server: None,
        };
        self.store.lock().unwrap().insert(&spec)?;
        self.platform.create_private_dir(&self.files(&spec.id).home)?;
        Ok(spec)
    }

    /// One request to the shim; `None` when nothing is listening.
    pub(crate) async fn ask(&self, id: &str, action: Action) -> Option<ShimReply> {
        let launch: LaunchFile = read_json(&self.files(id).launch)?;
        let exchange = async {
            let mut stream = BufReader::new(self.platform.connect(&launch.endpoint).await.ok()?);
            let mut request = serde_json::to_vec(&ShimRequest { token: launch.token, action }).ok()?;
            request.push(b'\n');
            stream.write_all(&request).await.ok()?;
            let mut line = String::new();
            stream.read_line(&mut line).await.ok()?;
            serde_json::from_str::<ShimReply>(&line).ok()
        };
        timeout(Duration::from_secs(3), exchange).await.ok()?
    }

    async fn state_of(&self, id: &str) -> (InstanceState, Option<u32>, Option<i32>) {
        if let Some(reply) = self.ask(id, Action::Status).await {
            let state = if reply.stopping { InstanceState::Stopping } else { InstanceState::Running };
            return (state, Some(reply.pid), None);
        }
        let files = self.files(id);
        match read_json::<ExitRecord>(&files.exit) {
            Some(exit) if !exit.failed && (exit.requested || exit.code == Some(0)) => {
                (InstanceState::Stopped, None, exit.code)
            }
            Some(exit) => (InstanceState::Crashed, None, exit.code),
            // Run files without an exit record: the shim was killed.
            None if files.launch.exists() => (InstanceState::Crashed, None, None),
            None => (InstanceState::Stopped, None, None),
        }
    }

    pub async fn view(&self, id: &str) -> Result<InstanceView> {
        let spec = self.spec(id)?;
        let _guard = self.transition.lock().await;
        let (state, pid, exit_code) = self.state_of(id).await;
        Ok(InstanceView { live: self.live_view(id), spec, state, pid, exit_code })
    }

    pub async fn list(&self) -> Result<Vec<InstanceView>> {
        let specs = self.store.lock().unwrap().list()?;
        let _guard = self.transition.lock().await;
        let mut views = Vec::with_capacity(specs.len());
        for spec in specs {
            let (state, pid, exit_code) = self.state_of(&spec.id).await;
            views.push(InstanceView { live: self.live_view(&spec.id), spec, state, pid, exit_code });
        }
        Ok(views)
    }

    pub async fn start(&self, id: &str) -> Result<InstanceView> {
        // Before the lock: a download must not hold up the other servers.
        self.restore_java(id).await?;
        self.restore_live(id).await?;
        let mut watched = self.transition.lock().await;
        let mut spec = self.spec(id)?;
        ensure!(self.ask(id, Action::Status).await.is_none(), "instance is already running");
        self.ensure_not_restoring(id)?;
        self.recover_restore(id)?;
        self.finish_moves_of(id)?;
        self.prepare_properties(&spec)?;
        if let Some(server) = &spec.server {
            crate::guard::ensure_safe_to_expose(&self.home(id), server.lan)?;
            let address = if server.lan { "0.0.0.0" } else { "127.0.0.1" };
            // Fail with a clear message instead of a stack trace from the game.
            std::net::TcpListener::bind((address, server.port))
                .with_context(|| format!("port {} is already in use", server.port))?;
            spec = self.apply_tuning(spec)?;
            self.prepare_bridge(&spec)?;
            self.prepare_admin(id)?;
            self.add_crossplay_args(&mut spec)?;
            self.add_helper_args(&mut spec);
            self.remember_properties(id)?;
        }
        let files = self.files(id);
        self.reap(&files)?;
        self.platform.create_private_dir(&files.home)?;
        let _ = std::fs::remove_file(&files.exit);
        let _ = std::fs::remove_file(&files.log);
        let _ = std::fs::remove_file(previous_log(&files.log));

        let launch = LaunchFile {
            endpoint: self.platform.endpoint(&self.dirs, id)?,
            token: random_hex(32)?,
            program: spec.program.clone(),
            args: spec.args.clone(),
            cwd: spec.cwd.clone().map_or_else(|| files.home.clone(), PathBuf::from),
            stop_command: spec.stop_command.clone(),
            stop_timeout_secs: spec.stop_timeout_secs,
            env: self.live_env(id)?,
            failure_markers: spec
                .server
                .iter()
                .flat_map(|_| MINECRAFT_FAILURES.iter().map(|m| (*m).to_owned()))
                .collect(),
            log_path: files.log.clone(),
            child_path: files.child.clone(),
            exit_path: files.exit.clone(),
        };
        self.platform.write_private(&files.launch, &serde_json::to_vec(&launch)?)?;
        let launch_path = files.launch.to_str().context("data directory is not valid Unicode")?;
        let shim_log = files.home.join("shim.log");
        let _ = rotate_log(&shim_log, SHIM_LOG_LIMIT);
        self.platform
            .spawn_detached(&self.shim, &[launch_path], &shim_log)
            .with_context(|| format!("starting {}", self.shim.display()))?;

        let deadline = Instant::now() + Duration::from_secs(10);
        let (state, pid, exit_code) = loop {
            if let Some(exit) = read_json::<ExitRecord>(&files.exit) {
                if let Some(error) = exit.error {
                    self.reap(&files)?;
                    bail!("{error}");
                }
                break self.state_of(id).await;
            }
            if let Some(reply) = self.ask(id, Action::Status).await {
                break (InstanceState::Running, Some(reply.pid), None);
            }
            ensure!(Instant::now() < deadline, "the supervisor did not start in time");
            sleep(Duration::from_millis(30)).await;
        };
        watched.insert(id.to_owned(), Watch { state: InstanceState::Stopped, log_offset: 0 });
        Ok(InstanceView { live: self.live_view(id), spec, state, pid, exit_code })
    }

    async fn send(&self, id: &str, action: Action) -> Result<()> {
        self.spec(id)?;
        let reply = self.ask(id, action).await.context("instance is not running")?;
        ensure!(reply.ok, "{}", reply.error.unwrap_or_default());
        Ok(())
    }

    /// Returns at once; follow `instance.state` to see it finish.
    pub async fn stop(&self, id: &str) -> Result<()> {
        self.send(id, Action::Stop).await
    }

    pub async fn kill(&self, id: &str) -> Result<()> {
        self.send(id, Action::Kill).await
    }

    pub async fn command(&self, id: &str, line: String) -> Result<()> {
        ensure!(!line.contains(['\n', '\r']), "command must be one line");
        self.send(id, Action::Command { line }).await
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        self.spec(id)?;
        let mut watched = self.transition.lock().await;
        ensure!(self.ask(id, Action::Status).await.is_none(), "stop the instance first");
        ensure!(!self.busy.lock().unwrap().contains_key(id), "wait for the backup to finish");
        // Never leave a port open for a server that no longer exists.
        self.release_port(id);
        self.bots_stop(id);
        let files = self.files(id);
        self.reap(&files)?;
        self.store.lock().unwrap().delete(id)?;
        watched.remove(id);
        // Only our own folder; a custom `cwd` is never touched.
        if files.home.exists() {
            std::fs::remove_dir_all(&files.home)?;
        }
        Ok(())
    }

    /// Removes the run files of a dead shim, killing whatever it left behind.
    fn reap(&self, files: &Files) -> Result<()> {
        if let Some(child) = read_json::<ChildRecord>(&files.child) {
            if !files.exit.exists() {
                let identity = ProcessIdentity { pid: child.pid, started_at: child.started_at };
                if self.platform.kill_orphan(identity)? {
                    eprintln!("killed orphaned server process {}", child.pid);
                }
                // Remember that this run ended badly.
                let record = ExitRecord { code: None, requested: false, failed: true, error: None };
                self.platform.write_private(&files.exit, &serde_json::to_vec(&record)?)?;
            }
        }
        for path in [&files.child, &files.launch] {
            if let Err(e) = std::fs::remove_file(path) {
                ensure!(e.kind() == std::io::ErrorKind::NotFound, "removing {}: {e}", path.display());
            }
        }
        Ok(())
    }

    pub(crate) fn log_path(&self, id: &str) -> PathBuf {
        self.files(id).log
    }

    pub async fn logs(&self, id: &str, from_offset: u64) -> Result<LogsResult> {
        self.spec(id)?;
        read_log(&self.files(id).log, from_offset).await
    }

    pub(crate) fn publish(&self, topic: &str, data: serde_json::Value) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        // Errors only mean that nobody is subscribed.
        let _ = self.events.send(Event { topic: topic.into(), seq, data });
    }

    /// Reattaches to live shims, publishes changes and cleans up dead ones.
    pub async fn refresh(&self) {
        let specs = match self.store.lock().unwrap().list() {
            Ok(specs) => specs,
            Err(e) => return eprintln!("refresh: {e:#}"),
        };
        let mut watched = self.transition.lock().await;
        for spec in specs {
            let id = spec.id;
            let files = self.files(&id);
            if !files.launch.exists() {
                continue;
            }
            let (state, ..) = self.state_of(&id).await;
            // A reattached instance streams only what is written from now on.
            let mut watch = watched.get(&id).copied().unwrap_or_else(|| Watch {
                state: InstanceState::Stopped,
                log_offset: std::fs::metadata(&files.log).map_or(0, |m| m.len()),
            });
            if let Ok(log) = read_log(&files.log, watch.log_offset).await {
                if !log.lines.is_empty() {
                    watch.log_offset = log.next_offset;
                    self.publish("instance.log", json!({ "instanceId": id, "lines": log.lines }));
                }
            }
            if state != watch.state {
                watch.state = state;
                self.publish("instance.state", json!({ "instanceId": id, "state": state }));
            }
            if matches!(state, InstanceState::Stopped | InstanceState::Crashed) {
                self.release_port(&id);
                if let Err(e) = self.reap(&files) {
                    eprintln!("cleanup of {id}: {e:#}");
                }
                watched.remove(&id);
            } else {
                watched.insert(id, watch);
            }
        }
    }

    /// A half-restored server is worse than a slow exit.
    pub async fn finish_copies(&self) {
        // A map can take hours, and what it did is kept for another time.
        self.jobs.cancel_all_asking();
        let deadline = Instant::now() + Duration::from_secs(10 * 60);
        while !self.busy.lock().unwrap().is_empty() && Instant::now() < deadline {
            sleep(Duration::from_millis(200)).await;
        }
    }

    /// Orderly daemon exit: stops everything that must not outlive us.
    pub async fn shutdown(&self) -> Result<()> {
        let mut waiting = Vec::new();
        for view in self.list().await? {
            let active = matches!(view.state, InstanceState::Running | InstanceState::Stopping);
            if active && view.spec.lifecycle == Lifecycle::StopWithDaemon {
                self.stop(&view.spec.id).await.ok();
                waiting.push(view.spec);
            }
        }
        for spec in waiting {
            // The shim escalates to a kill on its own; wait slightly longer.
            let deadline = Instant::now() + Duration::from_secs(spec.stop_timeout_secs + 20);
            while self.ask(&spec.id, Action::Status).await.is_some() && Instant::now() < deadline {
                sleep(Duration::from_millis(100)).await;
            }
        }
        self.refresh().await;
        Ok(())
    }
}

/// Complete lines starting at `from`, at most `LOG_CHUNK` bytes.
async fn read_log(path: &Path, from: u64) -> Result<LogsResult> {
    let path = path.to_owned();
    let (lines, next_offset) = tokio::task::spawn_blocking(move || read_lines(&path, from)).await??;
    Ok(LogsResult { lines, next_offset })
}

/// Like `read_log`, for callers outside the async runtime's file API.
pub(crate) fn read_lines(path: &Path, from: u64) -> Result<(Vec<String>, u64)> {
    use std::io::{Read, Seek};
    let open = |path: &Path| -> Result<Option<(std::fs::File, u64)>> {
        match std::fs::File::open(path) {
            Ok(file) => {
                let length = file.metadata()?.len();
                Ok(Some((file, length)))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
    let Some((mut file, length)) = open(path)? else {
        return Ok((Vec::new(), 0));
    };
    let mut start = from;
    // Where a reader goes on once this file is finished.
    let mut previous_length = None;
    if from > length {
        // A shorter file: the instance restarted, or the console was split and
        // the previous part may still hold lines nobody read.
        start = 0;
        if let Some((older, older_length)) = open(&previous_log(path))? {
            if older_length > from {
                (file, start, previous_length) = (older, from, Some(older_length));
            }
        }
    }
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(LOG_CHUNK).read_to_end(&mut bytes)?;
    let Some(end) = bytes.iter().rposition(|b| *b == b'\n') else {
        return Ok((Vec::new(), if previous_length.is_some() { 0 } else { start }));
    };
    // The final line feed stays in: without it `lines` would keep the carriage
    // return of a Windows log on the last line.
    let lines = String::from_utf8_lossy(&bytes[..=end]).lines().map(str::to_owned).collect();
    let next = start + end as u64 + 1;
    Ok((lines, if previous_length.is_some_and(|l| next >= l) { 0 } else { next }))
}

#[cfg(test)]
mod windows_log {
    #[test]
    fn last_line_has_no_carriage_return() {
        let path = std::env::temp_dir().join(format!("cairn-crlf-{}.log", std::process::id()));
        std::fs::write(&path, "one\r\nSaved the game\r\n").unwrap();
        let (lines, next) = super::read_lines(&path, 0).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(lines, ["one", "Saved the game"]);
        assert_eq!(next, 21);
    }

    #[test]
    fn lines_before_a_split_are_still_read() {
        let dir = std::env::temp_dir().join(format!("cairn-split-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("console.log");
        std::fs::write(&path, "one\ntwo\n").unwrap();
        let (_, next) = super::read_lines(&path, 0).unwrap();
        std::fs::write(super::previous_log(&path), "one\ntwo\nthree\n").unwrap();
        std::fs::write(&path, "four\n").unwrap();
        let (lines, next) = super::read_lines(&path, next).unwrap();
        assert_eq!((lines, next), (vec!["three".to_owned()], 0));
        assert_eq!(super::read_lines(&path, next).unwrap().0, ["four"]);
        // Nothing left unread before the split: straight to the new part.
        assert_eq!(super::read_lines(&path, 14).unwrap().0, ["four"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
