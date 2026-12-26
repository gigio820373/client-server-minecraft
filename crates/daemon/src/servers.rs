//! Turns "Paper 26.3, 4 GB" into an instance: provider -> Java -> vault -> disk.

use crate::instances::{random_hex, Manager};
use anyhow::{bail, ensure, Context, Result};
use cairn_core::{InstanceSpec, JavaRuntime, Lifecycle, ServerInfo};
use cairn_platform::{HostInfo, ProcessSpec};
use cairn_protocol::rpc::*;
use cairn_providers::Install;
use serde_json::{json, Value};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::io::AsyncRead;

/// Deletes a half-built instance if creation fails or is cancelled.
struct Cleanup<'a>(Option<&'a Path>);

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        if let Some(path) = self.0 {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Leaves the larger of 4 GB and a quarter of the RAM to the system.
pub(crate) fn memory_budget(host: &HostInfo, requested: Option<u32>) -> Result<u32> {
    let total = u32::try_from(host.total_ram_bytes / (1024 * 1024)).unwrap_or(u32::MAX);
    let reserve = 4096.max(total / 4);
    let memory = requested.unwrap_or_else(|| total.saturating_sub(reserve).clamp(1024, 4096));
    ensure!(memory >= 512, "at least 512 MB are required");
    ensure!(
        memory <= total.saturating_sub(1024),
        "{memory} MB leaves nothing to the system ({total} MB in total)"
    );
    Ok(memory)
}

/// Keys Cairn decides; the server fills in everything else on first start.
fn server_properties(port: u16, lan: bool) -> String {
    let ip = bind_ip(lan);
    format!("server-ip={ip}\nserver-port={port}\nenable-rcon=false\n")
}

pub(crate) fn bind_ip(lan: bool) -> &'static str {
    if lan {
        ""
    } else {
        "127.0.0.1"
    }
}

impl Manager {
    pub async fn versions(&self, provider: &str) -> Result<Vec<String>> {
        cairn_providers::provider(provider)?.versions(self.vault.http()).await
    }

    /// Compatibility rules live here, never in the GUI.
    pub async fn validate(&self, params: ComposeParams) -> Result<Validation> {
        let mut slots = Vec::new();
        let mut slot = |slot: &str, level: Level, message: String| {
            slots.push(Slot { slot: slot.into(), level, message })
        };
        let mut plan = Plan::default();
        let instances = self.store.lock().unwrap().list()?;
        let host = self.platform.host_info()?;

        let provider = params.provider.as_deref().map(cairn_providers::provider).transpose()?;
        match provider {
            Some(p) => slot("core", Level::Ok, format!("server {}", p.id())),
            None => slot("core", Level::Pending, "scegli il tipo di server".into()),
        }

        match (provider, params.version.as_deref().filter(|v| !v.is_empty())) {
            (Some(provider), Some(version)) => {
                match provider.resolve(self.vault.http(), version, None, params.experimental).await {
                    Ok(resolved) => {
                        let major = cairn_java::effective_major(resolved.java_major);
                        let native = cairn_java::arch_name(host.arch);
                        plan.java_major = Some(major);
                        plan.java_installed = self
                            .java_list()?
                            .iter()
                            .any(|r| r.major == major && r.arch == native && r.executable.is_file());
                        plan.server_bytes = resolved.server.size;
                        let build =
                            resolved.build.map(|b| format!(", {} {b}", provider.id())).unwrap_or_default();
                        let (level, note) = if params.experimental {
                            (Level::Warning, " (accetti build sperimentali)")
                        } else {
                            (Level::Ok, "")
                        };
                        slot("version", level, format!("Java {major}{build}{note}"));
                    }
                    Err(e) => slot("version", Level::Error, format!("{e:#}")),
                }
            }
            _ => slot("version", Level::Pending, "scegli la versione".into()),
        }

        match memory_budget(&host, params.memory_mb) {
            Ok(memory) => {
                plan.memory_mb = Some(memory);
                let total = host.total_ram_bytes / (1024 * 1024);
                let generous = u64::from(memory) <= total.saturating_sub(4096.max(total / 4));
                if generous {
                    slot("memory", Level::Ok, format!("{memory} MB su {total} MB"));
                } else {
                    slot("memory", Level::Warning, "resta poca RAM al sistema e al client".into());
                }
            }
            Err(e) => slot("memory", Level::Error, format!("{e:#}")),
        }

        let port = params.port.unwrap_or(25565);
        let address = if params.lan { "0.0.0.0" } else { "127.0.0.1" };
        let sharing = instances.iter().find(|i| i.server.as_ref().is_some_and(|s| s.port == port));
        if port < 1024 {
            slot("network", Level::Error, "usa una porta da 1024 in su".into());
        } else if std::net::TcpListener::bind((address, port)).is_err() {
            slot("network", Level::Warning, format!("la porta {port} ora è occupata"));
        } else if let Some(other) = sharing {
            slot("network", Level::Warning, format!("porta condivisa con '{}'", other.name));
        } else if params.lan {
            slot("network", Level::Warning, "visibile a tutta la rete locale".into());
        } else {
            slot("network", Level::Ok, "solo questo computer".into());
        }

        let name = params.name.trim();
        if name.is_empty() {
            slot("identity", Level::Pending, "dai un nome al server".into());
        } else if instances.iter().any(|i| i.name.eq_ignore_ascii_case(name)) {
            slot("identity", Level::Error, "esiste già un server con questo nome".into());
        } else if !params.accept_eula {
            slot("identity", Level::Pending, "l'EULA va accettata da te".into());
        } else {
            slot("identity", Level::Ok, "pronto".into());
        }

        let ready = slots.iter().all(|s| matches!(s.level, Level::Ok | Level::Warning));
        Ok(Validation { slots, plan, ready })
    }

    pub fn java_list(&self) -> Result<Vec<JavaRuntime>> {
        self.store.lock().unwrap().runtimes()
    }

    pub async fn java_import(&self, path: &str) -> Result<Value> {
        let host = self.platform.host_info()?;
        let (runtime, warning) = cairn_java::import(Path::new(path), &host).await?;
        self.store.lock().unwrap().save_runtime(&runtime)?;
        Ok(json!({ "runtime": runtime, "warning": warning }))
    }

    pub(crate) fn progress(&self, job: u64, stage: &str, done: u64, total: Option<u64>) {
        let update = self.jobs.update(job, |j| {
            j.stage = stage.into();
            j.done = done;
            j.total = total;
        });
        if let Some(job) = update {
            self.publish("job.progress", json!(job));
        }
    }

    pub(crate) fn finish(&self, job: u64, state: JobState, result: Option<Value>, error: Option<String>) {
        let update = self.jobs.update(job, |j| {
            j.state = state;
            j.result = result;
            j.error = error;
        });
        if let Some(job) = update {
            self.publish("job.progress", json!(job));
        }
    }

    pub fn create_server_job(self: &Arc<Self>, params: CreateServerParams) -> u64 {
        let job = self.jobs.add();
        let manager = self.clone();
        let task = tokio::spawn(async move {
            match manager.create_server(job, params).await {
                Ok(spec) => manager.finish(job, JobState::Done, Some(json!(spec)), None),
                Err(e) => manager.finish(job, JobState::Failed, None, Some(format!("{e:#}"))),
            }
        });
        self.jobs.attach(job, task.abort_handle());
        job
    }

    pub fn cancel_job(&self, job: u64) -> Result<()> {
        let handle = self.jobs.abort_handle(job).context("this job cannot be cancelled")?;
        // Mark first: a job that already finished keeps its outcome.
        self.finish(job, JobState::Cancelled, None, None);
        handle.abort();
        Ok(())
    }

    /// A native managed runtime, installed on first use.
    async fn runtime_for(&self, job: u64, major: u16, allow_emulation: bool) -> Result<JavaRuntime> {
        let host = self.platform.host_info()?;
        let _guard = self.java_install.lock().await;
        let native = cairn_java::arch_name(host.arch);
        let existing = self
            .java_list()?
            .into_iter()
            .find(|r| r.major == major && (r.arch == native || allow_emulation) && r.executable.is_file());
        if let Some(runtime) = existing {
            return Ok(runtime);
        }
        let stage = format!("downloading Java {major}");
        self.progress(job, &stage, 0, None);
        let request = cairn_java::Request { major, host: &host, allow_emulation };
        let root = self.dirs.data.join("java");
        let runtime = cairn_java::install(&self.vault, &root, request, &|done, total| {
            self.progress(job, &stage, done, total)
        })
        .await?;
        self.store.lock().unwrap().save_runtime(&runtime)?;
        Ok(runtime)
    }

    /// Fetches again a Java that Cairn had installed and that is gone, for
    /// example removed by a clean-up program. The user's own is only reported.
    pub(crate) async fn restore_java(&self, spec: InstanceSpec) -> Result<InstanceSpec> {
        let Some(mut server) = spec.server.clone() else { return Ok(spec) };
        if Path::new(&spec.program).is_file() {
            return Ok(spec);
        }
        let known = self.java_list()?.into_iter().find(|r| r.id == server.java_id && r.managed);
        let Some(known) = known else {
            bail!("il Java scelto per questo server non c'è più: {}", spec.program);
        };
        let native = cairn_java::arch_name(self.platform.host_info()?.arch);
        let job = self.jobs.add();
        let runtime = match self.runtime_for(job, known.major, known.arch != native).await {
            Ok(runtime) => runtime,
            Err(e) => {
                self.finish(job, JobState::Failed, None, Some(format!("{e:#}")));
                return Err(e.context("il Java di questo server non c'è più e non riesco a riscaricarlo"));
            }
        };
        self.finish(job, JobState::Done, None, None);
        server.java_id = runtime.id;
        let program = runtime.executable.to_str().context("Java path is not valid Unicode")?.to_owned();
        self.store.lock().unwrap().set_java(&spec.id, &program, &server)?;
        self.audit(&spec.id, "java", &known.id, &server.java_id)?;
        Ok(InstanceSpec { program, server: Some(server), ..spec })
    }

    async fn create_server(&self, job: u64, params: CreateServerParams) -> Result<InstanceSpec> {
        let request = ServerRequest {
            name: params.name,
            provider: params.provider,
            version: params.version,
            loader_version: params.loader_version,
            memory_mb: params.memory_mb,
            port: params.port,
            lan: params.lan,
            accept_eula: params.accept_eula,
            experimental: params.experimental,
            allow_emulation: params.allow_emulation,
            lifecycle: params.lifecycle,
        };
        self.build_server(job, request, |_| Ok(())).await
    }

    /// Checks that need no network, so that mistakes fail before any download.
    pub(crate) fn check_new_server(&self, name: &str, accept_eula: bool, port: u16) -> Result<()> {
        ensure!(
            accept_eula,
            "the Minecraft EULA (https://aka.ms/MinecraftEULA) must be accepted by you first"
        );
        ensure!(!name.trim().is_empty(), "name is empty");
        ensure!(port >= 1024, "choose a port from 1024 up");
        let existing = self.store.lock().unwrap().list()?;
        ensure!(
            !existing.iter().any(|i| i.name.eq_ignore_ascii_case(name.trim())),
            "'{}' already exists",
            name.trim()
        );
        Ok(())
    }

    /// `populate` adds content (mods, configs) before the instance is recorded;
    /// any failure removes the whole folder.
    pub(crate) async fn build_server(
        &self,
        job: u64,
        request: ServerRequest,
        populate: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<InstanceSpec> {
        self.check_new_server(&request.name, request.accept_eula, request.port)?;
        let name = request.name.trim().to_owned();
        let memory_mb = memory_budget(&self.platform.host_info()?, request.memory_mb)?;

        self.progress(job, "resolving version", 0, None);
        let resolved = cairn_providers::provider(&request.provider)?
            .resolve(
                self.vault.http(),
                &request.version,
                request.loader_version.as_deref(),
                request.experimental,
            )
            .await?;
        let major = cairn_java::effective_major(resolved.java_major);
        let runtime = self.runtime_for(job, major, request.allow_emulation).await?;

        let stage = "downloading server";
        self.progress(job, stage, 0, None);
        let jar =
            self.vault.fetch(&resolved.server, &|done, total| self.progress(job, stage, done, total)).await?;

        self.progress(job, "installing", 0, None);
        let id = random_hex(12)?;
        let home = self.home(&id);
        let mut cleanup = Cleanup(Some(&home));
        self.platform.create_private_dir(&home)?;
        match &resolved.install {
            Install::Jar => {
                self.platform.link_immutable(&jar, &home.join("server.jar"))?;
            }
            Install::Installer(args) => {
                self.progress(job, &format!("running the {} installer", request.provider), 0, None);
                self.run_installer(&runtime, &jar, args, &home).await?;
            }
        }
        populate(&home)?;
        if let Some((name, remote)) = &resolved.support_file {
            let blob = self.vault.fetch(remote, &|_, _| {}).await?;
            // Written rather than linked, so a restore can replace it.
            std::fs::write(home.join(name), std::fs::read(blob)?)?;
        }
        std::fs::write(home.join("eula.txt"), "# Accepted by the user in Cairn\neula=true\n")?;
        let properties = home.join("server.properties");
        let merged = merge_properties(
            &std::fs::read_to_string(&properties).unwrap_or_default(),
            &server_properties(request.port, request.lan),
        );
        std::fs::write(properties, merged)?;
        self.init_tuning(&id, request.memory_mb)?;

        // UTF-8 output, so the console survives accents on Windows.
        let mut args = vec![
            format!("-Xms{}M", memory_mb.min(1024)),
            format!("-Xmx{memory_mb}M"),
            "-Dfile.encoding=UTF-8".into(),
            "-Dstdout.encoding=UTF-8".into(),
            "-Dstderr.encoding=UTF-8".into(),
        ];
        args.extend(self.platform.jvm_args());
        args.extend(resolved.jvm_args);
        args.extend(cairn_providers::server_args(&request.provider, &home)?);
        let spec = InstanceSpec {
            id,
            name,
            program: runtime.executable.to_str().context("Java path is not valid Unicode")?.to_owned(),
            args,
            cwd: None,
            stop_command: "stop".into(),
            stop_timeout_secs: 90,
            lifecycle: request.lifecycle,
            server: Some(ServerInfo {
                provider: request.provider,
                version: resolved.version,
                build: resolved.build,
                java_id: runtime.id,
                memory_mb,
                port: request.port,
                lan: request.lan,
            }),
        };
        self.store.lock().unwrap().insert(&spec)?;
        cleanup.0 = None;
        Ok(spec)
    }

    /// Installers download libraries themselves; their output goes to
    /// `install.log`. Cancelling the job kills the whole process tree.
    async fn run_installer(
        &self,
        runtime: &JavaRuntime,
        installer: &Path,
        installer_args: &[String],
        home: &Path,
    ) -> Result<()> {
        // Java wants a .jar name; vault blobs have none.
        let jar = home.join("cairn-installer.jar");
        self.platform.link_immutable(installer, &jar)?;
        let mut args = self.platform.jvm_args();
        args.extend(["-jar".into(), "cairn-installer.jar".into()]);
        args.extend_from_slice(installer_args);
        let mut process = self.platform.spawn_supervised(&ProcessSpec {
            program: runtime.executable.to_str().context("Java path is not valid Unicode")?.to_owned(),
            args,
            cwd: home.to_owned(),
            env_remove: vec!["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS", "CLASSPATH"],
        })?;
        let io = process.take_io().context("installer has no output")?;
        let drain = |mut source: Box<dyn AsyncRead + Unpin + Send>, mut log: tokio::fs::File| {
            tokio::spawn(async move { tokio::io::copy(&mut source, &mut log).await })
        };
        let out = tokio::fs::File::create(home.join("install.log")).await?;
        let err = tokio::fs::File::create(home.join("install-errors.log")).await?;
        let readers = [drain(Box::new(io.stdout), out), drain(Box::new(io.stderr), err)];
        let code = tokio::time::timeout(Duration::from_secs(20 * 60), process.wait())
            .await
            .context("the installer did not finish within 20 minutes")??;
        for reader in readers {
            let _ = tokio::time::timeout(Duration::from_secs(5), reader).await;
        }
        let _ = std::fs::remove_file(&jar);
        if code != Some(0) {
            let log = std::fs::read_to_string(home.join("install.log")).unwrap_or_default();
            let tail: Vec<&str> = log.lines().rev().take(8).collect();
            bail!(
                "the installer failed (code {code:?}):\n{}",
                tail.into_iter().rev().collect::<Vec<_>>().join("\n")
            );
        }
        Ok(())
    }
}

pub(crate) struct ServerRequest {
    pub name: String,
    pub provider: String,
    pub version: String,
    pub loader_version: Option<String>,
    pub memory_mb: Option<u32>,
    pub port: u16,
    pub lan: bool,
    pub accept_eula: bool,
    pub experimental: bool,
    pub allow_emulation: bool,
    pub lifecycle: Lifecycle,
}

/// Rewrites only the keys Cairn owns in an existing server.properties.
pub(crate) fn apply_network(home: &Path, port: u16, lan: bool) -> Result<()> {
    let path = home.join("server.properties");
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    std::fs::write(path, merge_properties(&existing, &server_properties(port, lan)))?;
    Ok(())
}

/// Keeps the pack's settings, replacing the keys Cairn owns.
fn merge_properties(existing: &str, owned: &str) -> String {
    let key = |line: &str| line.split_once('=').map(|(k, _)| k.trim().to_owned());
    let keys: Vec<String> = owned.lines().filter_map(key).collect();
    let mut out: String = existing
        .lines()
        .filter(|l| !key(l).is_some_and(|k| keys.contains(&k) || k.starts_with("management-server")))
        .filter(|l| !key(l).is_some_and(|k| k.starts_with("rcon.") || k == "enable-query"))
        .map(|l| format!("{l}\n"))
        .collect();
    out.push_str(owned);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cairn_platform::Arch;

    #[test]
    fn memory_leaves_room_for_the_system() {
        let host = |gb: u64| HostInfo { os: "windows", arch: Arch::X86_64, total_ram_bytes: gb << 30 };
        assert_eq!(memory_budget(&host(32), None).unwrap(), 4096);
        assert_eq!(memory_budget(&host(6), None).unwrap(), 2048);
        assert_eq!(memory_budget(&host(4), None).unwrap(), 1024);
        assert!(memory_budget(&host(8), Some(8192)).is_err());
    }

    #[test]
    fn pack_properties_cannot_change_how_the_server_is_exposed() {
        let pack = "motd=Ciao\nserver-ip=0.0.0.0\nenable-rcon=true\nrcon.password=x\nmanagement-server-enabled=true\n";
        let merged = merge_properties(pack, &server_properties(25565, false));
        assert_eq!(merged, "motd=Ciao\nserver-ip=127.0.0.1\nserver-port=25565\nenable-rcon=false\n");
    }

    #[test]
    fn binds_to_loopback_unless_asked() {
        assert!(server_properties(25565, false).contains("server-ip=127.0.0.1\n"));
        assert!(server_properties(25565, true).contains("server-ip=\n"));
    }
}
