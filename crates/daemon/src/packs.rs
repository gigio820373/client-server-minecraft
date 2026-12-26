//! Modpack import: a draft is downloaded and classified for review, then turned
//! into an instance. Excluded mods are kept aside, never deleted.

use crate::{
    instances::{random_hex, Manager},
    servers::ServerRequest,
};
use anyhow::{bail, ensure, Context, Result};
use cairn_core::{InstanceSpec, Lifecycle};
use cairn_modpack::{
    bytecode, classify_all, import, metadata, Decision, Mod, Pack, Rules, Source, Support, Verdict,
};
use cairn_protocol::rpc::*;
use cairn_vault::{hash_file, Digest, Remote};
use futures_util::{stream, FutureExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const QUARANTINE: &str = ".cairn/quarantine";
const MANIFEST: &str = ".cairn/mods.json";
/// CurseForge class id of mods; resource packs and shaders are skipped.
const CURSEFORGE_MODS: u64 = 6;

struct DraftFile {
    path: String,
    disk: PathBuf,
    /// Verified blob of the vault, safe to hardlink.
    immutable: bool,
}

pub struct Draft {
    pack: Pack,
    provider: String,
    minecraft: String,
    loader_version: Option<String>,
    files: Vec<DraftFile>,
    mods: Vec<ModEntry>,
    staging: PathBuf,
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.staging);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    pub file: String,
    pub ids: Vec<String>,
    pub name: String,
    pub quarantined: bool,
    /// Empty when there is nothing to say about the mod.
    pub reason: String,
    /// True when Cairn wants the user to decide.
    pub ask: bool,
}

fn mod_file(path: &str) -> Option<&str> {
    path.strip_prefix("mods/").filter(|name| !name.contains('/') && name.ends_with(".jar"))
}

impl Manager {
    fn rules_file(&self) -> PathBuf {
        self.dirs.data.join("sanitizer.json")
    }

    fn rules(&self) -> Rules {
        let mut rules = Rules::builtin();
        rules.user = fs::read(self.rules_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        rules
    }

    /// Choices are remembered by mod id for the next import.
    fn remember(&self, choices: &[(Vec<String>, Decision)]) -> Result<()> {
        let mut user = self.rules().user;
        for (ids, decision) in choices {
            user.extend(ids.iter().map(|id| (id.to_ascii_lowercase(), *decision)));
        }
        Ok(self.platform.write_private(&self.rules_file(), &serde_json::to_vec_pretty(&user)?)?)
    }

    fn curseforge_key_file(&self) -> PathBuf {
        self.dirs.data.join("curseforge.key")
    }

    pub fn set_curseforge_key(&self, key: &str) -> Result<()> {
        let key = key.trim();
        if key.is_empty() {
            let _ = fs::remove_file(self.curseforge_key_file());
            return Ok(());
        }
        ensure!(
            key.len() < 200 && key.bytes().all(|b| b.is_ascii_graphic()),
            "that does not look like a key"
        );
        Ok(self.platform.write_private(&self.curseforge_key_file(), key.as_bytes())?)
    }

    pub fn inspect_job(self: &Arc<Self>, params: InspectParams) -> u64 {
        let job = self.jobs.add("Lettura del modpack");
        let manager = self.clone();
        let task = tokio::spawn(async move {
            match manager.inspect(job, params).await {
                Ok(summary) => manager.finish(job, JobState::Done, Some(summary), None),
                Err(e) => manager.finish(job, JobState::Failed, None, Some(format!("{e:#}"))),
            }
        });
        self.jobs.attach(job, task.abort_handle());
        job
    }

    async fn inspect(&self, job: u64, params: InspectParams) -> Result<Value> {
        let source = PathBuf::from(params.path.trim().trim_matches('"'));
        ensure!(source.exists(), "nothing found at {}", source.display());
        self.progress(job, "reading the modpack", 0, None);
        let mut pack = {
            let source = source.clone();
            tokio::task::spawn_blocking(move || import::read(&source)).await??
        };
        if !pack.curseforge.is_empty() {
            self.resolve_curseforge(job, &mut pack).await?;
        }

        let minecraft = params.minecraft.filter(|v| !v.is_empty()).or_else(|| pack.minecraft.clone());
        let minecraft = minecraft.context("this pack does not say which Minecraft version it needs")?;
        let (provider, loader_version) = match (params.loader.filter(|v| !v.is_empty()), &pack.loader) {
            (Some(kind), _) => (kind, None),
            (None, Some(loader)) => (loader.kind.clone(), loader.version.clone()),
            (None, None) => bail!("this pack does not say which mod loader it needs"),
        };
        let kind =
            metadata::Kind::from_id(&provider).with_context(|| format!("unknown loader '{provider}'"))?;

        let drafts = self.dirs.data.join("drafts");
        self.platform.create_private_dir(&drafts)?;
        let staging = drafts.join(random_hex(8)?);
        self.platform.create_private_dir(&staging)?;
        let mut draft = Draft {
            minecraft,
            provider,
            loader_version,
            files: Vec::new(),
            mods: Vec::new(),
            staging,
            pack: Pack::default(),
        };

        // Put every file on disk: downloads through the verified vault.
        let total = pack.files.len() as u64;
        let mut ready = 0;
        let requests: Vec<_> = pack
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| {
                self.fetch_file(file.source.clone(), source.clone(), draft.staging.join(index.to_string()))
                    .map(move |result| (index, result))
            })
            .collect();
        let mut fetched = stream::iter(requests).buffer_unordered(6);
        let mut disks = BTreeMap::new();
        while let Some((index, result)) = fetched.next().await {
            let (disk, immutable) = result?;
            ready += 1;
            self.progress(job, "downloading mods", ready, Some(total));
            disks.insert(index, (disk, immutable));
        }
        drop(fetched);
        for (index, (disk, immutable)) in disks {
            draft.files.push(DraftFile { path: pack.files[index].path.clone(), disk, immutable });
        }

        let platform = if params.ask_modrinth {
            self.progress(job, "asking Modrinth about server support", 0, None);
            match self.modrinth_support(&draft.files).await {
                Ok(found) => found,
                Err(e) => {
                    pack.warnings.push(format!("Modrinth non ha risposto: {e:#}"));
                    HashMap::new()
                }
            }
        } else {
            HashMap::new()
        };

        self.progress(job, "analysing mods", 0, None);
        let mut mods = Vec::new();
        for (file, declared) in draft.files.iter().zip(&pack.files) {
            let Some(name) = mod_file(&file.path) else { continue };
            let info =
                match fs::File::open(&file.disk).map_err(Into::into).and_then(|f| metadata::read(f, kind)) {
                    Ok(info) => info,
                    Err(e) => {
                        pack.warnings.push(format!("{name}: metadati illeggibili ({e:#})"));
                        Default::default()
                    }
                };
            let entry_class = matches!(kind, metadata::Kind::Forge | metadata::Kind::NeoForge)
                .then(|| fs::File::open(&file.disk).ok().and_then(bytecode::client_entrypoint))
                .flatten();
            mods.push(Mod {
                file: name.to_owned(),
                info,
                pack: declared.server,
                platform: platform.get(&file.path).copied().unwrap_or_default(),
                client_entrypoint: entry_class,
            });
        }
        let report = classify_all(&mods, &self.rules());
        draft.mods = mods
            .iter()
            .zip(&report.verdicts)
            .map(|(m, verdict)| {
                let (reason, ask) = match verdict {
                    Verdict::Keep => (String::new(), false),
                    Verdict::Quarantine { reason, .. } => (reason.clone(), false),
                    Verdict::Ask { reason, .. } => (reason.clone(), true),
                };
                let first = m.info.mods.first();
                ModEntry {
                    file: m.file.clone(),
                    ids: m.info.mods.iter().map(|d| d.id.clone()).collect(),
                    name: first
                        .map(|d| d.name.clone())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| m.file.clone()),
                    quarantined: verdict.default_decision() == Decision::Exclude,
                    reason,
                    ask,
                }
            })
            .collect();

        let draft_id = job;
        let summary = json!({
            "draftId": draft_id,
            "format": pack.format,
            "name": pack.name,
            "minecraft": draft.minecraft,
            "loader": draft.provider,
            "loaderVersion": draft.loader_version,
            "mods": draft.mods,
            "missing": report.missing.iter().map(|(id, by)| json!({ "id": id, "requiredBy": by })).collect::<Vec<_>>(),
            "warnings": pack.warnings,
        });
        draft.pack = pack;
        let mut drafts = self.drafts.lock().unwrap();
        // Keep only the latest few reviews around.
        while drafts.len() >= 3 {
            drafts.pop_first();
        }
        drafts.insert(draft_id, Arc::new(draft));
        Ok(summary)
    }

    /// Where a pack file is on disk, and whether it can be shared.
    async fn fetch_file(&self, from: Source, archive: PathBuf, staged: PathBuf) -> Result<(PathBuf, bool)> {
        Ok(match from {
            Source::Download(remote) => (self.vault.fetch(&remote, &|_, _| {}).await?, true),
            Source::Local(path) => (path, false),
            Source::Archive(name) => {
                import::extract_entry(&archive, &name, &staged)?;
                (staged, false)
            }
        })
    }

    /// Server support as published on Modrinth, looked up by file hash.
    async fn modrinth_support(&self, files: &[DraftFile]) -> Result<HashMap<String, Support>> {
        let mut by_hash = HashMap::new();
        for file in files.iter().filter(|f| mod_file(&f.path).is_some()) {
            let sha1 = hash_file(&file.disk, &Digest::Sha1(String::new()))?;
            by_hash.insert(sha1, file.path.clone());
        }
        if by_hash.is_empty() {
            return Ok(HashMap::new());
        }
        let body = json!({ "hashes": by_hash.keys().collect::<Vec<_>>(), "algorithm": "sha1" });
        let versions: HashMap<String, Value> =
            self.vault.http().post_json("https://api.modrinth.com/v2/version_files", &[], &body).await?;
        let projects: Vec<&str> = versions.values().filter_map(|v| v["project_id"].as_str()).collect();
        let mut support = HashMap::new();
        for chunk in projects.chunks(100) {
            // Ids are alphanumeric; this is the URL-encoded JSON array.
            let ids: Vec<String> = chunk
                .iter()
                .filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric()))
                .map(|id| format!("%22{id}%22"))
                .collect();
            let url = format!("https://api.modrinth.com/v2/projects?ids=%5B{}%5D", ids.join("%2C"));
            let list: Vec<Value> = self.vault.http().json(&url).await?;
            for project in list {
                let side = match project["server_side"].as_str() {
                    Some("required") => Support::Required,
                    Some("optional") => Support::Optional,
                    Some("unsupported") => Support::Unsupported,
                    _ => Support::Unknown,
                };
                if let Some(id) = project["id"].as_str() {
                    support.insert(id.to_owned(), side);
                }
            }
        }
        Ok(by_hash
            .into_iter()
            .filter_map(|(sha1, path)| {
                let project = versions.get(&sha1)?["project_id"].as_str()?;
                Some((path, *support.get(project)?))
            })
            .collect())
    }

    /// CurseForge packs only list ids: names, hashes and links need their API,
    /// which requires the user's own key. Mods whose authors forbid third-party
    /// downloads are reported with their page instead.
    async fn resolve_curseforge(&self, job: u64, pack: &mut Pack) -> Result<()> {
        let key = fs::read_to_string(self.curseforge_key_file())
            .context("CurseForge packs need your own API key: add it first (console.curseforge.com)")?;
        self.progress(job, "asking CurseForge for the file list", 0, None);
        let headers = [("x-api-key", key.trim())];
        let http = self.vault.http();
        let ids: Vec<u64> = pack.curseforge.iter().map(|(_, file)| *file).collect();
        let files: Value = http
            .post_json("https://api.curseforge.com/v1/mods/files", &headers, &json!({ "fileIds": ids }))
            .await?;
        let ids: Vec<u64> = pack.curseforge.iter().map(|(project, _)| *project).collect();
        let projects: Value =
            http.post_json("https://api.curseforge.com/v1/mods", &headers, &json!({ "modIds": ids })).await?;
        let projects: HashMap<u64, &Value> = projects["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p["id"].as_u64()?, p)))
            .collect();
        for file in files["data"].as_array().context("unexpected CurseForge answer")? {
            let project = file["modId"].as_u64().and_then(|id| projects.get(&id));
            if project.is_some_and(|p| p["classId"].as_u64() != Some(CURSEFORGE_MODS)) {
                continue;
            }
            let name = file["fileName"].as_str().context("file without a name")?;
            let relative = format!("mods/{name}");
            ensure!(
                cairn_modpack::paths::safe_relative(&relative).is_ok() && mod_file(&relative).is_some(),
                "unexpected file name from CurseForge: {name}"
            );
            let tags: Vec<&str> =
                file["gameVersions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let server = if tags.contains(&"Client") && !tags.contains(&"Server") {
                Support::Unsupported
            } else {
                Support::Unknown
            };
            let sha1 = file["hashes"].as_array().into_iter().flatten().find(|h| h["algo"] == 1);
            let sha1 = sha1.and_then(|h| h["value"].as_str());
            match (file["downloadUrl"].as_str(), sha1) {
                (Some(url), Some(sha1)) => {
                    let remote = Remote {
                        url: url.replace(' ', "%20"),
                        digest: Digest::Sha1(sha1.to_owned()),
                        size: file["fileLength"].as_u64(),
                    };
                    pack.files.push(cairn_modpack::PackFile {
                        path: relative,
                        source: Source::Download(remote),
                        server,
                    });
                }
                _ => {
                    let page =
                        project.and_then(|p| p["links"]["websiteUrl"].as_str()).unwrap_or("curseforge.com");
                    pack.warnings.push(format!(
                        "{name}: l'autore non permette il download automatico. Scaricalo da {page}/files/{} e mettilo in mods/ del server",
                        file["id"]
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn create_from_pack_job(self: &Arc<Self>, params: CreateFromPackParams) -> u64 {
        let job = self.jobs.add("Nuovo server da modpack");
        let manager = self.clone();
        let task = tokio::spawn(async move {
            match manager.create_from_pack(job, params).await {
                Ok(spec) => manager.finish(job, JobState::Done, Some(json!(spec)), None),
                Err(e) => manager.finish(job, JobState::Failed, None, Some(format!("{e:#}"))),
            }
        });
        self.jobs.attach(job, task.abort_handle());
        job
    }

    async fn create_from_pack(&self, job: u64, params: CreateFromPackParams) -> Result<InstanceSpec> {
        let draft = self.drafts.lock().unwrap().get(&params.draft_id).cloned();
        let draft = draft.context("this review expired: read the modpack again")?;
        let mut mods = draft.mods.clone();
        let mut choices = Vec::new();
        for (file, decision) in &params.decisions {
            let entry =
                mods.iter_mut().find(|m| &m.file == file).with_context(|| format!("no mod '{file}'"))?;
            let decision = match decision.as_str() {
                "keep" => Decision::Keep,
                "exclude" => Decision::Exclude,
                other => bail!("unknown decision '{other}'"),
            };
            let exclude = decision == Decision::Exclude;
            if entry.quarantined != exclude {
                entry.quarantined = exclude;
                entry.reason = "scelta tua".into();
                choices.push((entry.ids.clone(), decision));
            }
            entry.ask = false;
        }

        let request = ServerRequest {
            name: params.name,
            provider: draft.provider.clone(),
            version: draft.minecraft.clone(),
            loader_version: draft.loader_version.clone(),
            memory_mb: params.memory_mb,
            port: params.port,
            lan: params.lan,
            accept_eula: params.accept_eula,
            experimental: false,
            allow_emulation: false,
            lifecycle: Lifecycle::default(),
        };
        let spec = self.build_server(job, request, |home| self.populate(home, &draft, &mods)).await?;
        self.remember(&choices)?;
        Ok(spec)
    }

    fn populate(&self, home: &Path, draft: &Draft, mods: &[ModEntry]) -> Result<()> {
        for file in &draft.files {
            let entry = mod_file(&file.path).and_then(|name| mods.iter().find(|m| m.file == name));
            let relative = match entry {
                Some(m) if m.quarantined => format!("{QUARANTINE}/{}", m.file),
                _ => file.path.clone(),
            };
            let target = home.join(cairn_modpack::paths::safe_relative(&relative)?);
            fs::create_dir_all(target.parent().context("target without a folder")?)?;
            // Installers may have written a default the pack replaces.
            if target.exists() {
                fs::remove_file(&target)?;
            }
            // Mods are never edited, so they can share storage with the cache.
            if file.immutable && entry.is_some() {
                self.platform.link_immutable(&file.disk, &target)?;
            } else {
                fs::copy(&file.disk, &target).with_context(|| format!("copying {}", file.path))?;
            }
        }
        fs::create_dir_all(home.join(".cairn"))?;
        fs::write(home.join(MANIFEST), serde_json::to_vec_pretty(mods)?)?;
        Ok(())
    }

    pub fn mods(&self, id: &str) -> Result<Vec<ModEntry>> {
        self.spec(id)?;
        match fs::read(self.home(id).join(MANIFEST)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Quarantines or restores one mod of a stopped server.
    pub async fn set_mod(
        self: &std::sync::Arc<Self>,
        id: &str,
        file: &str,
        enabled: bool,
    ) -> Result<Vec<ModEntry>> {
        let (busy, mut mods) = {
            // Under the same lock as `start`, so the two cannot overlap.
            let _guard = self.transition.lock().await;
            ensure!(
                self.ask(id, cairn_protocol::shim::Action::Status).await.is_none(),
                "stop the server first"
            );
            let busy = self.claim(id, true)?;
            (busy, self.mods(id)?)
        };
        // Only names listed in our manifest ever reach the file system.
        let entry = mods.iter_mut().find(|m| m.file == file).context("no such mod")?;
        if entry.quarantined != enabled {
            return Ok(mods);
        }
        self.back_up_before_change(&busy, "prima di modificare le mod").await?;
        let home = self.home(id);
        let (active, aside) = (home.join("mods").join(file), home.join(QUARANTINE).join(file));
        let (from, to) = if enabled { (aside, active) } else { (active, aside) };
        fs::create_dir_all(to.parent().context("mod folder")?)?;
        fs::rename(&from, &to).with_context(|| format!("moving {file}"))?;
        entry.quarantined = !enabled;
        entry.reason = "scelta tua".into();
        entry.ask = false;
        let choice = if enabled { Decision::Keep } else { Decision::Exclude };
        let ids = entry.ids.clone();
        fs::write(home.join(MANIFEST), serde_json::to_vec_pretty(&mods)?)?;
        self.remember(&[(ids, choice)])?;
        let state = |on: bool| if on { "attiva" } else { "in quarantena" };
        self.audit(id, &format!("mod {file}"), state(!enabled), state(enabled))?;
        Ok(mods)
    }
}
