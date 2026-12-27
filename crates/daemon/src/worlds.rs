//! The worlds of every server and the ones kept aside in the library. A world
//! is always in one place: using it in a server moves it there, and the world
//! that server had goes to the library. Nothing is deleted except from the
//! trash, on request.

use crate::{
    data::Busy,
    guard,
    instances::{random_hex, Manager},
    snapshots::now,
};
use anyhow::{bail, ensure, Context, Result};
use cairn_protocol::{rpc::*, shim::Action};
use cairn_store::World;
use cairn_world::PARTS;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// What a world is called inside its library folder.
pub(crate) const LEVEL: &str = "world";
/// Folders being filled or emptied: never listed, removed on the next start.
const UNFINISHED: &str = ".cairn-";
/// The world as it was, while a longer version takes its place.
const REPLACED: &str = "replaced-";
/// Written by Arnis in the worlds it makes.
const PROJECT: &str = "arnis_one_world.json";
const MAP: &str = "arnis_world_map.png";

/// `level-name`, if it is a plain folder name; Minecraft's default otherwise.
pub(crate) fn level_name(properties: &str) -> String {
    guard::value(properties, "level-name")
        .map(guard::unescape)
        .filter(|name| {
            !name.starts_with('.')
                && !name.contains(['/', '\\'])
                && cairn_modpack::paths::safe_relative(name).is_ok()
        })
        .unwrap_or_else(|| "world".into())
}

/// Whether the server keeps the Nether and the End beside the world.
fn like_paper(provider: &str) -> bool {
    matches!(provider, "paper" | "purpur" | "folia")
}

/// Folders of `home` that are worlds of their own. The companions Paper makes
/// belong to the world they are named after.
fn worlds_in(home: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(home) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join("level.dat").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    let all = names.clone();
    names.retain(|name| {
        !PARTS[1..].iter().any(|s| name.strip_suffix(s).is_some_and(|main| all.iter().any(|o| o == main)))
    });
    names.sort();
    names
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            let letter = LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char;
            out.push(if i <= chunk.len() { letter } else { '=' });
        }
    }
    out
}

/// A folder that disappears unless the work that fills it succeeds.
pub(crate) struct Unfinished(Option<PathBuf>);

impl Unfinished {
    pub(crate) fn path(&self) -> &Path {
        self.0.as_deref().unwrap_or(Path::new(""))
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(folder) = self.0.take() {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// A world nobody else can touch until this is dropped.
pub(crate) struct Held {
    pub(crate) world: World,
    /// The folder that contains it and its name there.
    pub(crate) folder: PathBuf,
    pub(crate) level: String,
    pub(crate) busy: Busy,
}

impl Held {
    pub(crate) fn main(&self) -> PathBuf {
        self.folder.join(&self.level)
    }
}

pub(crate) fn clean_name(name: &str) -> Result<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
    ensure!(!name.is_empty(), "dai un nome al mondo");
    Ok(name)
}

/// A name that is safe for a file on every system.
fn file_name(name: &str) -> String {
    let plain: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let plain = plain.trim_matches(['.', ' ']);
    if cairn_modpack::paths::safe_relative(plain).is_ok() {
        plain.to_owned()
    } else {
        "mondo".into()
    }
}

fn downloads() -> Result<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    Ok(PathBuf::from(home.context("non trovo la cartella Download")?).join("Downloads"))
}

/// Region files that look cut short, in every part of a world.
fn check(held: &Held) -> Result<Value> {
    let mut damaged = Vec::new();
    for (suffix, path) in cairn_world::parts(&held.folder, &held.level) {
        let found = cairn_world::damaged_regions(&path)?;
        damaged.extend(found.into_iter().map(|f| format!("{}{suffix}/{f}", held.level)));
    }
    Ok(json!({ "damaged": damaged }))
}

/// Refuses a world that this server would ruin.
fn check_versions(held: &Held, server: &str, unknown: bool) -> Result<()> {
    let info = cairn_world::inspect(&held.main())?;
    match cairn_world::is_newer_than(&info, server) {
        Some(true) => bail!(
            "il mondo è della versione {}, più nuova del server ({server}): aprirlo lo rovinerebbe",
            info.version.unwrap_or_default()
        ),
        None if !unknown => bail!(
            "versione da confermare: non so se il mondo ({}) va bene per il server {server}",
            info.version.unwrap_or_else(|| "sconosciuta".into())
        ),
        _ => Ok(()),
    }
}

/// The areas of a One World project: number, limits (south, west, north, east)
/// and when they were made. `None` for any other world.
pub(crate) fn project_areas(main: &Path) -> Option<Vec<Value>> {
    let manifest: Value = serde_json::from_slice(&fs::read(main.join(PROJECT)).ok()?).ok()?;
    let areas = manifest["areas"].as_array()?.iter().map(|a| {
        json!({
            "id": a["id"],
            "area": [a["min_lat"], a["min_lon"], a["max_lat"], a["max_lon"]],
            "createdAt": a["generated_at"],
        })
    });
    Some(areas.collect())
}

impl Manager {
    fn library(&self) -> PathBuf {
        self.dirs.data.join("worlds")
    }

    /// Removes what an interrupted import or deletion left behind, and puts
    /// back a world whose replacement never arrived.
    pub(crate) fn discard_unfinished_worlds(&self) {
        let Ok(entries) = fs::read_dir(self.library()) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(UNFINISHED) {
                let _ = fs::remove_dir_all(entry.path());
            }
            let Some(id) = name.strip_prefix(REPLACED) else { continue };
            // Without a record nobody can say where it belongs: it stays.
            let Ok(Some(world)) = self.store.lock().unwrap().world(id) else { continue };
            let (folder, level) = self.world_place(&world);
            let place = folder.join(level);
            let done = if place.exists() {
                fs::remove_dir_all(entry.path())
            } else {
                fs::rename(entry.path(), &place)
            };
            if let Err(e) = done {
                eprintln!("world {id}: {e}");
            }
        }
    }

    /// Puts `new` where the main folder of a held world is, whole or not at all.
    pub(crate) fn replace_world(&self, held: &Held, new: &Path) -> Result<()> {
        let aside = self.library().join(format!("{REPLACED}{}", held.world.id));
        ensure!(!aside.exists(), "una modifica precedente non è finita: riavvia Cairn");
        fs::create_dir_all(self.library())?;
        fs::rename(held.main(), &aside)?;
        if let Err(error) = fs::rename(new, held.main()) {
            fs::rename(&aside, held.main()).context("rimetto a posto il mondo")?;
            return Err(error.into());
        }
        // From here on the new one counts; leftovers go on the next start.
        let _ = fs::remove_dir_all(aside);
        Ok(())
    }

    fn world_place(&self, world: &World) -> (PathBuf, String) {
        match &world.place {
            Some((instance, folder)) => (self.home(instance), folder.clone()),
            None => (self.library().join(&world.id), LEVEL.into()),
        }
    }

    pub(crate) fn unfinished(&self) -> Result<Unfinished> {
        let folder = self.library().join(format!("{UNFINISHED}{}", random_hex(6)?));
        self.platform.create_private_dir(&folder)?;
        Ok(Unfinished(Some(folder)))
    }

    fn current_level(&self, id: &str) -> Result<String> {
        Ok(level_name(&guard::read(&self.home(id))?.unwrap_or_default()))
    }

    /// Records worlds that servers made by themselves and forgets those that
    /// were deleted by hand. Servers whose files are moving are left alone.
    fn sync_worlds(&self) -> Result<()> {
        let specs = self.store.lock().unwrap().list()?;
        for spec in specs.iter().filter(|s| s.server.is_some() || self.is_live(&s.id)) {
            if self.busy.lock().unwrap().contains_key(&spec.id) {
                continue;
            }
            let current = self.current_level(&spec.id)?;
            let found = worlds_in(&self.home(&spec.id));
            let store = self.store.lock().unwrap();
            let known = store.worlds()?;
            let here = |w: &World| w.place.as_ref().is_some_and(|(i, _)| *i == spec.id);
            for world in known.iter().filter(|w| here(w)) {
                if !world.place.as_ref().is_some_and(|(_, f)| found.contains(f)) {
                    store.delete_world(&world.id)?;
                }
            }
            for folder in found {
                let place = Some((spec.id.clone(), folder.clone()));
                if known.iter().any(|w| w.place == place) {
                    continue;
                }
                store.save_world(&World {
                    id: random_hex(12)?,
                    name: if folder == current { spec.name.clone() } else { folder },
                    origin: "server".into(),
                    place,
                    trashed_at: None,
                    created_at: now() as i64,
                })?;
            }
        }
        Ok(())
    }

    fn world_view(&self, world: &World, running: &[String], names: &[(String, String)]) -> Value {
        let (folder, level) = self.world_place(world);
        let main = folder.join(&level);
        let instance = world.place.as_ref().map(|(i, _)| i.clone());
        let current = instance.as_ref().is_some_and(|i| self.current_level(i).is_ok_and(|l| l == level));
        let info = cairn_world::inspect(&main);
        let size: Option<u64> = cairn_world::parts(&folder, &level)
            .into_iter()
            .map(|(_, path)| cairn_world::tree_size(&path).ok())
            .sum();
        let icon = cairn_world::icon(&main).and_then(|p| fs::read(p).ok()).map(|b| base64(&b));
        json!({
            "id": world.id,
            "name": world.name,
            "origin": world.origin,
            "createdAt": world.created_at,
            "trashedAt": world.trashed_at,
            "instanceName": names.iter().find(|(id, _)| Some(id) == instance.as_ref()).map(|(_, name)| name),
            "running": instance.as_ref().is_some_and(|i| running.contains(i)),
            "instanceId": instance,
            "current": current,
            "hasMap": main.join(MAP).is_file(),
            "areas": project_areas(&main),
            "sizeBytes": size,
            "icon": icon.map(|i| format!("data:image/png;base64,{i}")),
            "problem": info.as_ref().err().map(|e| format!("{e:#}")),
            "info": info.ok(),
        })
    }

    pub async fn worlds(self: &Arc<Self>) -> Result<Value> {
        let views = self.list().await?;
        let running: Vec<String> =
            views.iter().filter(|v| v.pid.is_some()).map(|v| v.spec.id.clone()).collect();
        let names: Vec<(String, String)> = views.into_iter().map(|v| (v.spec.id, v.spec.name)).collect();
        let manager = self.clone();
        // Counts the bytes of every world: not on the threads that answer.
        tokio::task::spawn_blocking(move || {
            manager.sync_worlds()?;
            let worlds = manager.store.lock().unwrap().worlds()?;
            Ok(json!(worlds.iter().map(|w| manager.world_view(w, &running, &names)).collect::<Vec<_>>()))
        })
        .await?
    }

    /// Takes a world for one operation. Its server must be stopped.
    pub(crate) async fn hold_world(self: &Arc<Self>, id: &str) -> Result<Held> {
        let find = || self.store.lock().unwrap().world(id)?.context("questo mondo non esiste più");
        let _guard = self.transition.lock().await;
        let busy = match find()?.place {
            Some((instance, _)) => {
                ensure!(self.ask(&instance, Action::Status).await.is_none(), "stop the server first");
                self.claim(&instance, true)?
            }
            None => self.claim(&format!("world:{id}"), true)?,
        };
        // Read again: it may have moved while we were taking it.
        let world = find()?;
        let (folder, level) = self.world_place(&world);
        ensure!(folder.join(&level).is_dir(), "i file di questo mondo non ci sono più");
        ensure!(!cairn_world::is_open(&folder.join(&level)), "il mondo è aperto in un altro programma");
        Ok(Held { world, folder, level, busy })
    }

    /// Bytes copied so far, or an error once the user cancelled.
    pub(crate) fn step(&self, job: u64, stage: &str, done: u64, total: u64) -> Result<()> {
        self.progress(job, stage, done, Some(total));
        ensure!(self.jobs.is_running(job), "annullato");
        Ok(())
    }

    /// Fills a new library folder with `fill`, checks it and lists it.
    async fn new_world(
        self: &Arc<Self>,
        job: u64,
        name: String,
        origin: &str,
        fill: impl FnOnce(&Self, &Path) -> Result<()> + Send + 'static,
    ) -> Result<Value> {
        let (manager, origin) = (self.clone(), origin.to_owned());
        self.jobs.will_ask(job);
        let (world, damaged) = tokio::task::spawn_blocking(move || {
            let folder = manager.unfinished()?;
            fill(&manager, folder.path())?;
            manager.list_world(job, folder, name, &origin)
        })
        .await??;
        Ok(json!({ "worldId": world.id, "name": world.name, "damaged": damaged }))
    }

    /// Checks a finished folder and makes it a world of the library. Returns
    /// it with the region files that look damaged.
    pub(crate) fn list_world(
        &self,
        job: u64,
        mut folder: Unfinished,
        name: String,
        origin: &str,
    ) -> Result<(World, Vec<String>)> {
        let info = cairn_world::inspect(&folder.path().join(LEVEL))?;
        let damaged = cairn_world::damaged_regions(&folder.path().join(LEVEL))?;
        ensure!(self.jobs.is_running(job), "annullato");
        self.jobs.no_way_back(job);
        let name = if name.trim().is_empty() { info.level_name.clone().unwrap_or_default() } else { name };
        let world = World {
            id: random_hex(12)?,
            name: clean_name(&name).unwrap_or_else(|_| "Mondo".into()),
            origin: origin.to_owned(),
            place: None,
            trashed_at: None,
            created_at: now() as i64,
        };
        let target = self.library().join(&world.id);
        fs::rename(folder.path(), &target)?;
        folder.0 = Some(target);
        self.store.lock().unwrap().save_world(&world)?;
        folder.0 = None;
        Ok((world, damaged))
    }

    /// The map Arnis drew: of the whole world, or of one area of a project.
    pub async fn world_map(&self, id: &str, area: Option<u32>) -> Result<Value> {
        let world = self.store.lock().unwrap().world(id)?.context("questo mondo non esiste più")?;
        let (folder, level) = self.world_place(&world);
        let main = folder.join(level);
        let file = match area {
            Some(area) => main.join(format!("arnis_one_world/previews/area-{area}.png")),
            None => main.join(MAP),
        };
        ensure!(file.is_file(), "questo mondo non ha una mappa");
        // An answer must fit in one message of the protocol, in Base64.
        let image = tokio::task::spawn_blocking(move || {
            for side in [768, 512, 320] {
                let image = cairn_world::thumbnail(&file, side)?;
                if image.len() < 700 * 1024 {
                    return Ok(image);
                }
            }
            bail!("la mappa è troppo grande da mostrare")
        })
        .await??;
        Ok(json!({ "image": format!("data:image/png;base64,{}", base64(&image)) }))
    }

    pub fn world_import(self: &Arc<Self>, params: WorldImportParams) -> Result<u64> {
        let source = PathBuf::from(params.source.trim().trim_matches('"'));
        ensure!(source.is_absolute() && source.exists(), "non trovo {}", source.display());
        let data = self.dirs.data.canonicalize()?;
        ensure!(
            !source.canonicalize()?.starts_with(data),
            "questo mondo è già dentro Cairn: usa Duplica, oppure crea un mondo da un backup"
        );
        Ok(self.run_job("Importazione di un mondo", |manager, job| async move {
            let name = params.name;
            manager
                .new_world(job, name, "import", move |manager, folder| {
                    let step = |done, total| manager.step(job, "Copio il mondo", done, total);
                    cairn_world::import(&source, folder, LEVEL, &|bytes| manager.room(bytes), &step)
                })
                .await
        }))
    }

    pub async fn world_duplicate(self: &Arc<Self>, params: WorldNameParams) -> Result<u64> {
        let held = self.hold_world(&params.world_id).await?;
        let name = clean_name(&params.name)?;
        Ok(self.run_job(&format!("Copia di {}", held.world.name), |manager, job| async move {
            manager
                .new_world(job, name, "copy", move |manager, folder| {
                    let (all, mut before) = (cairn_world::parts(&held.folder, &held.level), 0);
                    let sizes =
                        all.iter().map(|(_, p)| cairn_world::tree_size(p)).collect::<Result<Vec<_>>>()?;
                    let total = sizes.iter().sum();
                    manager.room(total)?;
                    for ((suffix, path), size) in all.iter().zip(sizes) {
                        let step = |done, _| manager.step(job, "Copio il mondo", before + done, total);
                        let target = folder.join(format!("{LEVEL}{suffix}"));
                        cairn_world::copy_tree(path, &target, &|_| Ok(()), &step)?;
                        before += size;
                    }
                    Ok(())
                })
                .await
        }))
    }

    pub async fn world_from_backup(self: &Arc<Self>, params: WorldFromBackupParams) -> Result<u64> {
        self.spec(&params.instance_id)?;
        let name = clean_name(&params.name)?;
        let level = self.current_level(&params.instance_id)?;
        let busy = self.claim(&params.instance_id, false)?;
        Ok(self.run_job("Mondo da un backup", |manager, job| async move {
            manager
                .new_world(job, name, "backup", move |manager, folder| {
                    let _busy = busy;
                    let rename = |file: &str| {
                        PARTS.iter().find_map(|suffix| {
                            let rest = file.strip_prefix(&level)?.strip_prefix(suffix)?.strip_prefix('/')?;
                            Some(format!("{LEVEL}{suffix}/{rest}"))
                        })
                    };
                    let step = |done, total| manager.step(job, "Copio il mondo", done, total);
                    let snapshots = manager.snapshots(&params.instance_id);
                    snapshots.extract(&params.backup_id, folder, &rename, &|bytes| manager.room(bytes), &step)
                })
                .await
        }))
    }

    pub async fn world_export(self: &Arc<Self>, params: WorldExportParams) -> Result<u64> {
        let folder = match params.folder.filter(|f| !f.trim().is_empty()) {
            Some(folder) => PathBuf::from(folder.trim()),
            None => downloads()?,
        };
        ensure!(folder.is_absolute() && folder.is_dir(), "la cartella {} non c'è", folder.display());
        let held = self.hold_world(&params.world_id).await?;
        Ok(self.run_job(&format!("Esportazione di {}", held.world.name), |manager, job| async move {
            manager.jobs.will_ask(job);
            manager.export_held(job, held, folder).await
        }))
    }

    /// Writes a world in the user's Downloads and returns the file.
    pub(crate) async fn export_now(self: &Arc<Self>, job: u64, id: &str) -> Result<Value> {
        let held = self.hold_world(id).await?;
        Ok(self.export_held(job, held, downloads()?).await?["path"].take())
    }

    async fn export_held(self: &Arc<Self>, job: u64, held: Held, folder: PathBuf) -> Result<Value> {
        let manager = self.clone();
        tokio::task::spawn_blocking(move || {
            let info = cairn_world::inspect(&held.folder.join(&held.level))?;
            let manifest = json!({
                "format": 1,
                "name": held.world.name,
                "origin": held.world.origin,
                "exportedAt": now(),
                "cairn": env!("CARGO_PKG_VERSION"),
                "info": info,
            });
            let target = folder.join(format!("{} {:x}.zip", file_name(&held.world.name), now()));
            let step = |done, total| manager.step(job, "Preparo l'archivio", done, total);
            let room = |bytes| crate::data::room_on(manager.platform.as_ref(), &folder, bytes);
            cairn_world::export(&held.folder, &held.level, &manifest, &target, &room, &step)?;
            Ok(json!({ "path": target }))
        })
        .await?
    }

    /// Looks for region files cut short, without changing anything.
    pub async fn world_check(self: &Arc<Self>, id: &str) -> Result<u64> {
        let held = self.hold_world(id).await?;
        let title = format!("Controllo di {}", held.world.name);
        Ok(self
            .run_job(&title, |_, _| async move { tokio::task::spawn_blocking(move || check(&held)).await? }))
    }

    /// Shows the world in the system's file manager. Always a folder, so
    /// nothing in it can be run by mistake.
    pub fn world_open(&self, id: &str) -> Result<()> {
        let world = self.store.lock().unwrap().world(id)?.context("questo mondo non esiste più")?;
        let (folder, level) = self.world_place(&world);
        let main = folder.join(level);
        ensure!(main.is_dir(), "i file di questo mondo non ci sono più");
        let program = if cfg!(windows) { "explorer" } else { "/usr/bin/open" };
        std::process::Command::new(program).arg(main).spawn().context("non riesco ad aprire la cartella")?;
        Ok(())
    }

    pub fn world_rename(&self, id: &str, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        let store = self.store.lock().unwrap();
        let world = store.world(id)?.context("questo mondo non esiste più")?;
        store.save_world(&World { name, ..world })
    }

    /// Moves a server's world to the library.
    fn shelve(&self, held_folder: &Path, world: &World, level: &str) -> Result<()> {
        cairn_world::move_parts(held_folder, level, &self.library().join(&world.id), LEVEL)?;
        let saved = self.store.lock().unwrap().save_world(&World { place: None, ..world.clone() });
        saved.or_else(|error| {
            cairn_world::move_parts(&self.library().join(&world.id), LEVEL, held_folder, level)?;
            Err(error)
        })
    }

    /// Takes a world out of its server, which makes a new one on its next start.
    pub async fn world_detach(self: &Arc<Self>, id: &str) -> Result<u64> {
        self.sync_worlds()?;
        let held = self.hold_world(id).await?;
        let (instance, _) = held.world.place.clone().context("questo mondo non è in un server")?;
        Ok(self.run_job(&format!("Tolgo {} dal server", held.world.name), |manager, _| async move {
            manager.back_up_before_change(&held.busy, "prima di togliere il mondo").await?;
            manager.shelve(&held.folder, &held.world, &held.level)?;
            manager.audit(&instance, "world", &held.world.name, "")?;
            Ok(json!({ "worldId": held.world.id }))
        }))
    }

    /// Puts a library world in a server. The one it had goes to the library.
    pub async fn world_attach(self: &Arc<Self>, params: WorldAttachParams) -> Result<u64> {
        self.sync_worlds()?;
        let instance = params.instance_id;
        let server = self.spec(&instance)?.server.context("this instance is not a Minecraft server")?;
        let held = self.hold_world(&params.world_id).await?;
        ensure!(held.world.place.is_none(), "questo mondo è già in un server: prima toglilo da lì");
        ensure!(held.world.trashed_at.is_none(), "questo mondo è nel cestino: prima ripristinalo");
        check_versions(&held, &server.version, params.unknown_version)?;
        let busy = self.claim_stopped(&instance).await?;
        Ok(self.run_job(&format!("Metto {} nel server", held.world.name), |manager, _| async move {
            manager.enter(&instance, &busy, &held, like_paper(&server.provider)).await?;
            Ok(json!({ "worldId": held.world.id }))
        }))
    }

    /// Takes a server for a change of its files; it must be stopped.
    async fn claim_stopped(self: &Arc<Self>, instance: &str) -> Result<Busy> {
        let _guard = self.transition.lock().await;
        ensure!(self.ask(instance, Action::Status).await.is_none(), "stop the server first");
        self.claim(instance, true)
    }

    async fn enter(self: &Arc<Self>, instance: &str, busy: &Busy, held: &Held, paper: bool) -> Result<()> {
        self.back_up_before_change(busy, "prima di cambiare mondo").await?;
        let old = self.swap_world(instance, held, paper)?;
        self.audit(instance, "world", &old.map(|w| w.name).unwrap_or_default(), &held.world.name)
    }

    /// Puts a world that was just made in a server.
    pub(crate) async fn world_enters(self: &Arc<Self>, instance: &str, id: &str) -> Result<()> {
        self.sync_worlds()?;
        let server = self.spec(instance)?.server.context("this instance is not a Minecraft server")?;
        let held = self.hold_world(id).await?;
        check_versions(&held, &server.version, true)?;
        let busy = self.claim_stopped(instance).await?;
        self.enter(instance, &busy, &held, like_paper(&server.provider)).await
    }

    /// The world a server is using now, if it has one.
    fn current_world(&self, instance: &str) -> Result<Option<World>> {
        let place = Some((instance.to_owned(), self.current_level(instance)?));
        Ok(self.store.lock().unwrap().worlds()?.into_iter().find(|w| w.place == place))
    }

    /// Returns the world that was there. Any failure puts both back.
    fn swap_world(&self, instance: &str, held: &Held, paper: bool) -> Result<Option<World>> {
        let (home, level) = (self.home(instance), self.current_level(instance)?);
        let old = self.current_world(instance)?;
        if let Some(old) = &old {
            self.shelve(&home, old, &level)?;
        }
        let enter = || -> Result<()> {
            // Leftovers without a level.dat are not a world, but may be somebody's.
            cairn_world::move_parts(&held.folder, &held.level, &home, &level)?;
            let place = Some((instance.to_owned(), level.clone()));
            let ready = cairn_world::adapt(&home, &level, paper)
                .and_then(|()| self.store.lock().unwrap().save_world(&World { place, ..held.world.clone() }));
            ready.or_else(|error| {
                cairn_world::move_parts(&home, &level, &held.folder, &held.level)?;
                Err(error)
            })
        };
        if let Err(error) = enter() {
            if let Some(old) = &old {
                cairn_world::move_parts(&self.library().join(&old.id), LEVEL, &home, &level)?;
                self.store.lock().unwrap().save_world(old)?;
            }
            return Err(error.context("il mondo di prima è rimasto al suo posto"));
        }
        // Empty by now; a failure only leaves an empty folder.
        let _ = fs::remove_dir(&held.folder);
        Ok(old)
    }

    /// Moves a held library world into an instance that has none.
    pub(crate) fn lend_world(&self, instance: &str, held: &Held) -> Result<()> {
        let home = self.home(instance);
        cairn_world::move_parts(&held.folder, &held.level, &home, LEVEL)?;
        let place = Some((instance.to_owned(), LEVEL.to_owned()));
        let saved = self.store.lock().unwrap().save_world(&World { place, ..held.world.clone() });
        if let Err(error) = saved {
            cairn_world::move_parts(&home, LEVEL, &held.folder, &held.level)?;
            return Err(error);
        }
        let _ = fs::remove_dir(&held.folder);
        Ok(())
    }

    /// Sets the current world aside: the server makes a new one, from `seed`.
    pub async fn world_fresh(self: &Arc<Self>, params: WorldFreshParams) -> Result<u64> {
        self.sync_worlds()?;
        let instance = params.instance_id;
        let seed = params.seed.trim().to_owned();
        ensure!(seed.chars().count() <= 200 && !seed.contains(char::is_control), "il seed non è valido");
        self.spec(&instance)?.server.context("this instance is not a Minecraft server")?;
        let busy = self.claim_stopped(&instance).await?;
        Ok(self.run_job("Nuovo mondo", |manager, _| async move {
            manager.back_up_before_change(&busy, "prima di un mondo nuovo").await?;
            let home = manager.home(&instance);
            let properties =
                guard::read_for_edit(&home)?.context("server.properties is missing or not valid UTF-8")?;
            let old = manager.current_world(&instance)?;
            if let Some(old) = &old {
                manager.shelve(&home, old, &level_name(&properties))?;
            }
            guard::write(&home, &guard::set_value(&properties, "level-seed", &guard::escape(&seed)))?;
            let before = guard::value(&properties, "level-seed").unwrap_or_default().to_owned();
            manager.audit(&instance, "level-seed", &before, &seed)?;
            Ok(json!({ "shelved": old.map(|w| w.id) }))
        }))
    }

    pub async fn world_trash(self: &Arc<Self>, id: &str, trashed: bool) -> Result<()> {
        let held = self.hold_world(id).await?;
        ensure!(held.world.place.is_none(), "questo mondo è in un server: prima toglilo da lì");
        let trashed_at = trashed.then(|| now() as i64);
        self.store.lock().unwrap().save_world(&World { trashed_at, ..held.world.clone() })
    }

    /// The only place where a world is really deleted. `name` is what the user
    /// typed to confirm.
    pub async fn world_purge(self: &Arc<Self>, id: &str, name: &str) -> Result<()> {
        let world = self.store.lock().unwrap().world(id)?.context("questo mondo non esiste più")?;
        ensure!(world.trashed_at.is_some(), "prima sposta il mondo nel cestino");
        ensure!(name.trim() == world.name, "il nome scritto non è quello del mondo");
        let _busy = self.claim(&format!("world:{id}"), true)?;
        let doomed = Unfinished(Some(self.library().join(format!("{UNFINISHED}{}", random_hex(6)?))));
        match fs::rename(self.library().join(id), doomed.path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.store.lock().unwrap().delete_world(id)?;
        tokio::task::spawn_blocking(move || drop(doomed)).await?;
        Ok(())
    }

    pub async fn backup_verify(self: &Arc<Self>, params: BackupParams) -> Result<u64> {
        self.spec(&params.instance_id)?;
        let busy = self.claim(&params.instance_id, false)?;
        Ok(self.run_job("Verifica di un backup", |manager, job| async move {
            manager.jobs.will_ask(job);
            tokio::task::spawn_blocking(move || {
                let _busy = busy;
                let step = |done, total| manager.step(job, "Rileggo il backup", done, total);
                let damaged = manager.snapshots(&params.instance_id).verify(&params.backup_id, &step)?;
                Ok(json!({ "damaged": damaged }))
            })
            .await?
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_names_stay_inside_the_server() {
        assert_eq!(level_name("level-name=citt\\u00E0\n"), "città");
        assert_eq!(level_name("level-name = Il mio mondo\n"), "Il mio mondo");
        for bad in ["", "level-name=\n", "level-name=../fuori\n", "level-name=a/b\n", "level-name=.cairn\n"] {
            assert_eq!(level_name(bad), "world", "{bad}");
        }
    }

    #[test]
    fn companions_are_not_worlds_of_their_own() {
        let home = std::env::temp_dir().join(format!("cairn-worlds-{}", std::process::id()));
        for name in ["world", "world_nether", "lobby", "arena_nether", "plugins"] {
            fs::create_dir_all(home.join(name)).unwrap();
            if name != "plugins" {
                fs::write(home.join(name).join("level.dat"), "x").unwrap();
            }
        }
        assert_eq!(worlds_in(&home), ["arena_nether", "lobby", "world"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn names_become_safe_files() {
        assert_eq!(file_name("Città: 1/2"), "Città_ 1_2");
        assert_eq!(file_name("CON"), "mondo");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
