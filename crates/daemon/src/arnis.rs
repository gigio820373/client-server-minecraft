//! Worlds from real places, built by Arnis (https://github.com/louis-e/arnis,
//! Apache-2.0) from OpenStreetMap and other open data.
//!
//! Arnis is downloaded from its official releases, checked, and run as it is.
//! What it makes goes to the library of worlds and, if asked, into a server.

use crate::{
    arnis_options::{arguments, SETTINGS},
    instances::Manager,
    worlds::{clean_name, Held, LEVEL},
};
use anyhow::{bail, ensure, Context, Result};
use cairn_platform::{ProcessHandle, ProcessSpec};
use cairn_vault::{Digest, Remote};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

/// The release these options and this progress format were tried with. A newer
/// one needs a new look at `arnis_options` before changing it here.
pub(crate) const VERSION: &str = "3.6.0";
const DOWNLOADS: &str = "https://github.com/louis-e/arnis/releases/download";

/// Name, SHA-256 and size of the release for this system.
const ASSET: (&str, &str, u64) = if cfg!(windows) {
    ("arnis-windows.exe", "b176a640009a45f3966ae91b0c20bc815bd740071a687ecb0956502d30e8e4ea", 79_243_936)
} else {
    (
        "arnis-mac-universal.tar.gz",
        "931e138f1eba14a8a08883f50e2e8b8b0c0f39d54e6981450383138cb92e3ef0",
        84_708_095,
    )
};

/// Shown in the app and kept inside the world, so it travels with it.
const CREDITS: &str = "Mondo generato con Arnis di Louis Erbkamm (louis-e) e collaboratori, licenza Apache 2.0.\n\
https://github.com/louis-e/arnis - https://arnismc.com\n\
Dati della mappa (c) OpenStreetMap contributors, licenza ODbL: https://www.openstreetmap.org/copyright\n\
Building data by the Arnis project (uso non commerciale: https://tiles.arnisproject.com/entries/v1/TERMS.txt)\n\
Le altre fonti (altitudine, copertura del suolo, Overture Maps) sono in \"License and Credits\" di Arnis.\n";
const CREDITS_FILE: &str = "CREDITI-MAPPA.txt";

/// How the title of a job for a new map starts.
pub(crate) const JOB_TITLE: &str = "Mondo dalla mappa";

/// Most ground Arnis's data archive serves at real size.
const MAX_KM2: f64 = 25_000.0;
/// From here on a project is built in pieces, which can be resumed.
const PIECES_FROM_KM2: f64 = 4.0;
const MAX_SHAPES: usize = 50;
const MAX_POINTS: usize = 5000;
/// Work kept for another try is dropped after this long.
const KEEP_WORK: Duration = Duration::from_secs(14 * 24 * 3600);

/// latitude, longitude
type Point = [f64; 2];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[derive(Default)]
pub struct MapRequest {
    /// south, west, north, east
    area: Option<[f64; 4]>,
    /// Outlines to use instead of a rectangle.
    shapes: Vec<Vec<Point>>,
    /// The middle of the area when absent.
    spawn: Option<Point>,
    settings: Map<String, Value>,
    name: String,
    /// Start a One World project, which can grow later.
    project: bool,
    /// The project to add this area to.
    world_id: Option<String>,
    /// The server that gets the new world.
    instance_id: Option<String>,
    /// Also write a .zip in the Downloads folder.
    export: bool,
    /// Let a project rebuild land that players may have changed.
    overwrite: bool,
}

/// A request that makes sense, as Arnis wants it.
struct Plan {
    /// Rectangle around everything.
    bounds: [f64; 4],
    spawn: Point,
    km2: f64,
    /// East to west and north to south.
    blocks: [f64; 2],
    args: Vec<String>,
}

fn metres([south, west, north, east]: [f64; 4]) -> [f64; 2] {
    [(east - west) * 111_320.0 * ((south + north) / 2.0).to_radians().cos(), (north - south) * 111_320.0]
}

/// Shoelace formula on a plane tangent to the area: plenty for an estimate.
fn shape_km2(shape: &[Point]) -> f64 {
    let middle = shape.iter().map(|p| p[0]).sum::<f64>() / shape.len() as f64;
    let flat = |p: &Point| (p[1] * 111.32 * middle.to_radians().cos(), p[0] * 111.32);
    let next = shape.iter().cycle().skip(1);
    let twice: f64 =
        shape.iter().zip(next).map(|(a, b)| (flat(a), flat(b))).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
    twice.abs() / 2.0
}

fn contains(shape: &[Point], [lat, lon]: Point) -> bool {
    let next = shape.iter().cycle().skip(1);
    shape
        .iter()
        .zip(next)
        .filter(|(a, b)| {
            (a[0] > lat) != (b[0] > lat) && lon < (b[1] - a[1]) * (lat - a[0]) / (b[0] - a[0]) + a[1]
        })
        .count()
        % 2
        == 1
}

impl MapRequest {
    fn number(&self, key: &str, default: f64) -> f64 {
        self.settings.get(key).and_then(Value::as_f64).unwrap_or(default)
    }

    fn on(&self, key: &str) -> bool {
        self.settings.get(key) == Some(&Value::Bool(true))
    }

    fn bounds(&self) -> Result<[f64; 4]> {
        if self.shapes.is_empty() {
            return self.area.context("disegna prima la zona");
        }
        ensure!(self.shapes.len() <= MAX_SHAPES, "al massimo {MAX_SHAPES} forme");
        ensure!(self.shapes.iter().map(Vec::len).sum::<usize>() <= MAX_POINTS, "la forma ha troppi punti");
        ensure!(self.shapes.iter().all(|s| s.len() >= 3), "una forma ha bisogno di almeno tre punti");
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for [lat, lon] in self.shapes.iter().flatten() {
            b = [b[0].min(*lat), b[1].min(*lon), b[2].max(*lat), b[3].max(*lon)];
        }
        Ok(b)
    }

    fn plan(&self) -> Result<Plan> {
        let one_world = self.project || self.world_id.is_some();
        let bounds = self.bounds()?;
        let [south, west, north, east] = bounds;
        ensure!(bounds.iter().all(|v| v.is_finite()), "coordinate non valide");
        ensure!(south >= -80.0 && north <= 80.0 && west >= -180.0 && east <= 180.0, "zona fuori dal mondo");
        ensure!(
            south < north && west < east,
            "zona vuota: il sud deve stare sotto il nord e l'ovest prima dell'est"
        );
        let [width, height] = metres(bounds);
        ensure!(height >= 100.0 && width >= 100.0, "la zona deve avere almeno 100 metri per lato");
        // Data is downloaded for the whole rectangle, whatever the shape.
        ensure!(height * width / 1e6 <= MAX_KM2, "la zona supera il limite di Arnis: {MAX_KM2} km\u{b2}");
        ensure!(!(one_world && !self.shapes.is_empty()), "un progetto One World usa solo zone rettangolari");

        let inside = |p: Point| {
            (south..=north).contains(&p[0])
                && (west..=east).contains(&p[1])
                && (self.shapes.is_empty() || self.shapes.iter().any(|s| contains(s, p)))
        };
        let middle = [(south + north) / 2.0, (west + east) / 2.0];
        // The middle of a crescent is outside it: look for the nearest point that is not.
        let nearest = || {
            let steps =
                (0..=40).flat_map(|i| (0..=40).map(move |j| (f64::from(i) / 40.0, f64::from(j) / 40.0)));
            steps
                .map(|(i, j)| [south + (north - south) * i, west + (east - west) * j])
                .filter(|p| inside(*p))
                .min_by(|a, b| {
                    let far = |p: &Point| (p[0] - middle[0]).powi(2) + (p[1] - middle[1]).powi(2);
                    far(a).total_cmp(&far(b))
                })
        };
        let spawn = match self.spawn {
            Some(spawn) => spawn,
            None if inside(middle) => middle,
            None => nearest().context("la forma è troppo sottile")?,
        };
        ensure!(inside(spawn), "il punto di partenza deve stare dentro la zona");

        let mut args = arguments(&self.settings, one_world.then_some(self.world_id.is_some()))?;
        if self.shapes.is_empty() {
            args.push(format!("--bbox={south:.6},{west:.6},{north:.6},{east:.6}"));
        }
        // A project keeps the spawn it was started with.
        if self.world_id.is_none() {
            args.push(format!("--spawn-lat={:.6}", spawn[0]));
            args.push(format!("--spawn-lng={:.6}", spawn[1]));
        }
        let km2 = if self.shapes.is_empty() {
            height * width / 1e6
        } else {
            self.shapes.iter().map(|s| shape_km2(s)).sum()
        };
        if one_world && km2 >= PIECES_FROM_KM2 {
            args.extend(["--unit-regions=auto", "--one-world-workers=1", "--stitch-map"].map(String::from));
        }
        let scale = self.number("scale", 1.0);
        Ok(Plan { bounds, spawn, km2, blocks: [width * scale, height * scale], args })
    }

    /// The settings of a Live One World, which has no edges: only where it
    /// starts. `known` for a project that already has its first area.
    pub(crate) fn live_arguments(&self, known: bool) -> Result<Vec<String>> {
        ensure!(self.shapes.is_empty(), "un progetto One World usa solo zone rettangolari");
        ensure!(self.number("flood-level", 0.0) == 0.0, "l'allagamento non si può usare dal vivo");
        ensure!(!self.on("mapillary-facades"), "le facciate da fotografie non si possono usare dal vivo");
        let mut args = crate::arnis_options::live_arguments(&self.settings, known)?;
        let middle = self.area.map(|[south, west, north, east]| [(south + north) / 2.0, (west + east) / 2.0]);
        match self.spawn.or(middle) {
            Some([lat, lon]) => {
                ensure!(lat.abs() <= 80.0 && lon.abs() <= 180.0, "coordinate non valide");
                args.push(format!("--spawn-lat={lat:.6}"));
                args.push(format!("--spawn-lng={lon:.6}"));
            }
            None => ensure!(known, "scegli sulla mappa da dove partire"),
        }
        Ok(args)
    }

    fn warnings(&self, plan: &Plan) -> Vec<String> {
        let mut all = Vec::new();
        // Memory and time follow the blocks, not the ground.
        let size = plan.blocks[0] * plan.blocks[1] / 1e6;
        all.extend(match size {
            s if s > 500.0 => {
                Some("Enorme: può richiedere ore, molti GB di memoria e disco, e potrebbe non riuscire.")
            }
            s if s > 200.0 => Some("Molto grande: parecchio tempo e più di 6 GB di memoria."),
            s if s > 100.0 => Some("Zona estesa: ci vorrà un po'."),
            _ => None,
        });
        if self.on("lidar") {
            all.push(if plan.km2 > 25.0 {
                "I dati LiDAR non si usano sopra 25 km\u{b2}."
            } else {
                "Con i dati LiDAR la prima volta si scaricano da 50 a 330 MB per km\u{b2}, dove ci sono."
            });
        }
        if self.number("scale", 1.0) < 0.3 {
            all.push("Sotto la scala 0,3 non ci sono edifici né strade.");
        }
        if self.on("zombie-outbreak") || self.on("disasters") {
            all.push("Invasione di zombi e disastri fanno partire il mondo in sopravvivenza.");
        }
        all.into_iter().map(str::to_owned).collect()
    }

    /// Who to thank, beyond what every world uses.
    fn sources(&self) -> Vec<&'static str> {
        let mut all = vec![
            "OpenStreetMap (ODbL)",
            "Mapterhorn e Copernicus",
            "ESA WorldCover",
            "Arnis (dati degli edifici)",
        ];
        if self.settings.get("overture") != Some(&Value::Bool(false)) {
            all.push("Overture Maps");
        }
        if self.on("lidar") {
            all.push("Rilievi laser degli enti pubblici della zona");
        }
        if self.on("mapillary-facades") {
            all.push("Mapillary");
        }
        all
    }
}

/// The Italian name of a phase Arnis reports.
fn phase(name: &str) -> String {
    let name = name.trim_end_matches('.');
    let known = [
        ("Downloading", "Scarico i dati della mappa"),
        ("Waiting for", "Aspetto i dati della mappa"),
        ("Processing elevation", "Preparo l'altitudine"),
        ("Fetching", "Scarico altitudine e terreno"),
        ("Transforming", "Preparo la mappa"),
        ("Processing", "Preparo strade ed edifici"),
        ("Loading data", "Leggo i dati della mappa"),
        ("Building cells", "Costruisco la zona"),
        ("Carving caves", "Scavo le grotte"),
        ("Sprinkling", "Aggiungo i minerali"),
        ("Facades", "Preparo le facciate"),
        ("Writing facade", "Preparo le facciate"),
        ("Generating ground", "Modello il terreno"),
        ("Generating", "Costruisco la zona"),
        ("Saving", "Salvo il mondo"),
        ("Finalizing", "Salvo il mondo"),
        ("Replacing", "Sostituisco i chunk già esistenti"),
    ];
    known
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map_or_else(|| name.to_owned(), |(_, it)| (*it).to_owned())
}

/// Kills Arnis and the pieces it started, however the work ends.
struct Running(Box<dyn ProcessHandle>);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill_tree();
    }
}

/// The oldest Minecraft an Arnis world can be made for that this server reads.
fn oldest_for(server: &str) -> Result<&'static str> {
    let parts: Vec<u32> = server.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    [("1.21.4", vec![1, 21, 4]), ("1.21.1", vec![1, 21, 1]), ("1.20.1", vec![1, 20, 1])]
        .into_iter()
        .find(|(_, oldest)| parts >= *oldest)
        .map(|(name, _)| name)
        .context("per le mappe serve un server 1.20.1 o più recente")
}

/// Changes whenever any file of the world does.
fn fingerprint(folder: &Path) -> Result<String> {
    let mut pending = vec![folder.to_owned()];
    let mut lines = Vec::new();
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_dir() {
                pending.push(entry.path());
            } else {
                lines.push(format!("{:?} {} {:?}", entry.path(), meta.len(), meta.modified().ok()));
            }
        }
    }
    lines.sort();
    Ok(hash(&lines.join("\n")))
}

fn hash(text: &str) -> String {
    Sha256::digest(text).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

impl Manager {
    fn arnis_work(&self) -> PathBuf {
        self.dirs.data.join("arnis")
    }

    fn mapillary_file(&self) -> PathBuf {
        self.dirs.data.join("mapillary.token")
    }

    /// Removes the unfinished work nobody came back to.
    pub(crate) fn discard_old_map_work(&self) {
        let Ok(entries) = std::fs::read_dir(self.arnis_work()) else { return };
        for entry in entries.flatten() {
            let modified = entry.metadata().and_then(|m| m.modified()).ok();
            if modified.and_then(|t| t.elapsed().ok()).is_some_and(|age| age > KEEP_WORK) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    pub fn map_options(&self) -> Value {
        json!({
            "version": VERSION,
            "settings": SETTINGS,
            "profiles": self.map_profiles(),
            "credits": CREDITS,
            "services": self.map_services(),
            "hasMapillaryToken": self.mapillary_file().is_file(),
            "maxKm2": MAX_KM2,
        })
    }

    pub fn set_mapillary_token(&self, token: &str) -> Result<()> {
        let token = token.trim();
        if token.is_empty() {
            let _ = std::fs::remove_file(self.mapillary_file());
            return Ok(());
        }
        ensure!(token.len() < 300 && token.bytes().all(|b| b.is_ascii_graphic()), "non sembra un token");
        Ok(self.platform.write_private(&self.mapillary_file(), token.as_bytes())?)
    }

    /// Everything that can be said before generating. An estimate, not a preview
    /// of the blocks.
    pub fn map_check(&self, request: &MapRequest) -> Result<Value> {
        let plan = request.plan()?;
        Ok(json!({
            "bounds": plan.bounds,
            "spawn": plan.spawn,
            "km2": plan.km2,
            "blocks": plan.blocks.map(f64::round),
            "warnings": request.warnings(&plan),
            "sources": request.sources(),
        }))
    }

    pub(crate) async fn arnis_program(&self, job: u64, folder: &Path) -> Result<PathBuf> {
        let (name, sha256, size) = ASSET;
        let remote = Remote {
            url: format!("{DOWNLOADS}/v{VERSION}/{name}"),
            digest: Digest::Sha256(sha256.into()),
            size: Some(size),
        };
        let blob = self
            .vault
            .fetch(&remote, &|done, total| self.progress(job, "Scarico Arnis", done, total))
            .await?;
        let program = folder.join(if cfg!(windows) { "arnis.exe" } else { "arnis-mac-universal" });
        if program.is_file() {
            return Ok(program);
        }
        if name.ends_with(".tar.gz") {
            let status = tokio::process::Command::new("tar")
                .arg("-xzf")
                .arg(&blob)
                .arg("-C")
                .arg(folder)
                .status()
                .await?;
            ensure!(status.success(), "non riesco ad aprire il pacchetto di Arnis");
        } else {
            self.platform.link_immutable(&blob, &program)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(program)
    }

    /// Runs Arnis to its end, or until the user cancels.
    async fn run_arnis(
        &self,
        job: u64,
        folder: &Path,
        program: &Path,
        args: Vec<String>,
        env: Vec<(String, String)>,
    ) -> Result<()> {
        let mut process = Running(self.platform.spawn_supervised(&ProcessSpec {
            program: program.to_str().context("the data folder is not valid Unicode")?.to_owned(),
            args,
            cwd: folder.to_owned(),
            // Only what the user set in Cairn counts.
            env_remove: vec!["MAPILLARY_TOKEN", "RAYON_NUM_THREADS"],
            env,
            interruptible: false,
        })?);
        let mut io = process.0.take_io().context("Arnis non parte")?;
        drop(io.stdin);
        let tail = tokio::spawn(async move {
            // Kept short: it only explains a failure.
            let (mut kept, mut buffer) = (Vec::new(), vec![0; 8192]);
            while let Ok(read @ 1..) = io.stderr.read(&mut buffer).await {
                kept.extend_from_slice(&buffer[..read]);
                let extra = kept.len().saturating_sub(4000);
                kept.drain(..extra);
            }
            let text = String::from_utf8_lossy(&kept).into_owned();
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            lines[lines.len().saturating_sub(4)..].join("\n")
        });
        let outcome = self.follow_arnis(job, io.stdout).await;
        if outcome.is_err() {
            // Windows keeps the files of a program locked until it is really gone.
            let _ = process.0.kill_tree();
            let _ = tokio::time::timeout(Duration::from_secs(10), process.0.wait()).await;
        }
        let failure = outcome?;
        let code = process.0.wait().await?;
        let errors = tail.await.unwrap_or_default();
        if code != Some(0) || failure.is_some() {
            bail!("Arnis si è fermato: {}", failure.unwrap_or(errors));
        }
        Ok(())
    }

    /// Reads Arnis's records until it closes its output. Returns the error it
    /// reported, if any; fails when the user cancels.
    async fn follow_arnis(
        &self,
        job: u64,
        output: impl tokio::io::AsyncRead + Unpin,
    ) -> Result<Option<String>> {
        let mut lines = BufReader::new(output).split(b'\n');
        let mut stage = "Avvio Arnis".to_owned();
        let (mut percent, mut pieces, mut failure) = (0.0f64, None, None);
        self.progress(job, &stage, 0, Some(100));
        let mut look = tokio::time::interval(Duration::from_millis(300));
        loop {
            let line = tokio::select! {
                line = lines.next_segment() => line?,
                _ = look.tick() => {
                    ensure!(self.jobs.is_running(job), "annullato");
                    continue;
                }
            };
            let Some(line) = line else { break };
            let Ok(record) = serde_json::from_slice::<Value>(&line) else { continue };
            match record["type"].as_str() {
                Some("phase") => stage = phase(record["name"].as_str().unwrap_or_default()),
                Some("piece") => {
                    pieces = record["of"].as_u64().map(|of| (record["piece"].as_u64().unwrap_or(0) + 1, of))
                }
                Some("error") => {
                    let message = record["message"].as_str().unwrap_or_default();
                    failure = Some(if record["kind"] == "network" {
                        format!("un servizio di mappe non risponde, riprova più tardi ({message})")
                    } else {
                        message.to_owned()
                    });
                }
                _ => {}
            }
            percent = record["progress"].as_f64().unwrap_or(percent).max(percent);
            let shown = pieces
                .map_or_else(|| stage.clone(), |(piece, of)| format!("{stage} (cella {piece} di {of})"));
            self.progress(job, &shown, percent as u64, Some(100));
        }
        Ok(failure)
    }

    pub async fn map_job(self: &Arc<Self>, mut request: MapRequest) -> Result<u64> {
        if let Some(instance) = &request.instance_id {
            let server = self.spec(instance)?.server.context("this instance is not a Minecraft server")?;
            let oldest = oldest_for(&server.version)?;
            if request.project || request.world_id.is_some() {
                ensure!(oldest == "1.21.4", "un progetto One World vuole un server 1.21.4 o più recente");
            } else {
                request.settings.entry("mc-version").or_insert_with(|| json!(oldest));
            }
        }
        let plan = request.plan()?;
        ensure!(
            !request.on("mapillary-facades") || self.mapillary_file().is_file(),
            "le facciate da fotografie vogliono un token di Mapillary"
        );
        let held = match &request.world_id {
            Some(id) => {
                let held = self.hold_world(id).await?;
                ensure!(held.world.trashed_at.is_none(), "questo mondo è nel cestino: prima ripristinalo");
                ensure!(
                    crate::worlds::project_areas(&held.main()).is_some(),
                    "questo mondo non è un progetto One World"
                );
                Some(held)
            }
            None => None,
        };
        let title = match &held {
            Some(held) => format!("Nuova zona: {}", held.world.name),
            None => {
                format!("{JOB_TITLE}: {}", clean_name(&request.name).unwrap_or_else(|_| "senza nome".into()))
            }
        };
        Ok(self.run_job(&title, |manager, job| async move {
            manager.jobs.will_ask(job);
            // Two at once would fight over memory and the services' patience.
            let _turn = loop {
                if let Ok(turn) = manager.arnis_turn.try_lock() {
                    break turn;
                }
                manager.progress(job, "Aspetto che finisca l'altra mappa", 0, None);
                tokio::time::sleep(Duration::from_millis(300)).await;
                ensure!(manager.jobs.is_running(job), "annullato");
            };
            manager.map_build(job, &request, plan, held).await
        }))
    }

    async fn map_build(
        self: &Arc<Self>,
        job: u64,
        request: &MapRequest,
        plan: Plan,
        held: Option<Held>,
    ) -> Result<Value> {
        let one_world = request.project || held.is_some();
        let base = held.as_ref().map(|h| h.main());
        let print = match &base {
            Some(base) => fingerprint(base)?,
            None => String::new(),
        };
        // The same request over the same world finds what an earlier try left.
        let key = hash(&format!("{VERSION}{print}{:?}{:?}", plan.args, request.shapes));
        let work = self.arnis_work().join(&key);
        let output = work.join("output");
        let level = output.join(LEVEL);
        // Written once the folder holds a whole project to work on.
        let ready = work.join("ready");
        let pieces = plan.args.iter().any(|a| a.starts_with("--unit-regions"));
        let resumed = pieces && ready.is_file();
        if !resumed {
            let _ = std::fs::remove_dir_all(&work);
        }
        self.platform.create_private_dir(&output)?;
        let cleanup =
            Cleanup { work: work.clone(), pieces: pieces.then(|| level.join("arnis_one_world/jobs")) };
        let program = self.arnis_program(job, &work).await?;

        if let (Some(base), false) = (&base, resumed) {
            let (manager, base, level) = (self.clone(), base.clone(), level.clone());
            tokio::task::spawn_blocking(move || {
                let step = |done, total| manager.step(job, "Copio il progetto", done, total);
                cairn_world::copy_tree(&base, &level, &|bytes| manager.room(bytes), &step)
            })
            .await??;
        }
        std::fs::write(&ready, "")?;

        let mut args = plan.args;
        args.extend(["--progress=json", "--no-update-check", "--map-preview"].map(String::from));
        args.push(format!(
            "--output-dir={}",
            output.to_str().context("the data folder is not valid Unicode")?
        ));
        if one_world {
            args.extend(["--one-world".to_owned(), format!("--world-name={LEVEL}")]);
        }
        if !request.shapes.is_empty() {
            let file = work.join("zona.geojson");
            std::fs::write(&file, geojson(&request.shapes).to_string())?;
            args.push(format!(
                "--polygon-file={}",
                file.to_str().context("the data folder is not valid Unicode")?
            ));
        }
        let env = match std::fs::read_to_string(self.mapillary_file()) {
            Ok(token) if request.on("mapillary-facades") => vec![("MAPILLARY_TOKEN".to_owned(), token)],
            _ => Vec::new(),
        };
        self.run_arnis(job, &work, &program, args, env).await?;

        let made = world_in(&output).context("Arnis non ha creato il mondo")?;
        std::fs::write(made.join(CREDITS_FILE), CREDITS)?;
        let mut kept = None;
        let (id, damaged) = match held {
            Some(held) => {
                kept = self.extend_project(job, &held, &made, request.overwrite).await?;
                (held.world.id.clone(), Vec::new())
            }
            None => {
                let folder = self.unfinished()?;
                cairn_world::rename(&made, &folder.path().join(LEVEL))?;
                let (world, damaged) = self.list_world(job, folder, request.name.clone(), "arnis")?;
                (world.id, damaged)
            }
        };
        drop(cleanup);

        // The world is safe in the library: what follows can fail without losing it.
        let mut problem = None;
        if let (Some(instance), None) = (&request.instance_id, &request.world_id) {
            self.progress(job, "Metto il mondo nel server", 0, None);
            problem = self.world_enters(instance, &id).await.err().map(|e| format!("{e:#}"));
        }
        let exported = match request.export {
            true => match self.export_now(job, &id).await {
                Ok(path) => Some(path),
                Err(e) => {
                    problem.get_or_insert(format!("copia .zip non riuscita: {e:#}"));
                    None
                }
            },
            false => None,
        };
        Ok(
            json!({ "kept": kept, "worldId": id, "damaged": damaged, "exported": exported, "problem": problem, "credits": CREDITS }),
        )
    }

    /// Puts the grown copy of a project in the place of the original, unless
    /// something already built would change without the user's consent.
    async fn extend_project(
        self: &Arc<Self>,
        job: u64,
        held: &Held,
        made: &Path,
        overwrite: bool,
    ) -> Result<Option<String>> {
        self.progress(job, "Confronto con quello che c'era", 0, None);
        let (old, new) = (held.main(), made.to_owned());
        let changed = tokio::task::spawn_blocking(move || cairn_world::changed_chunks(&old, &new)).await??;
        ensure!(
            changed == 0 || overwrite,
            "la nuova zona cambierebbe {changed} chunk già esistenti, comprese le costruzioni dei giocatori: \
             non ho cambiato niente. Scegli una zona che non si sovrappone, oppure autorizza la sostituzione"
        );
        cairn_world::inspect(made)?;
        ensure!(self.jobs.is_running(job), "annullato");
        self.jobs.no_way_back(job);
        if let Some((instance, _)) = &held.world.place {
            self.back_up_before_change(&held.busy, "prima di aggiungere una zona").await?;
            self.audit(instance, "world", &held.world.name, "nuova zona dalla mappa")?;
        }
        self.replace_world(held, made, changed > 0)
    }
}

/// Removes the work folder, unless a project left pieces to go on from.
struct Cleanup {
    work: PathBuf,
    /// Where Arnis keeps the state of a job made of pieces.
    pieces: Option<PathBuf>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        // Success moved the world out, state included.
        let unfinished = self.pieces.as_ref().is_some_and(|jobs| jobs.is_dir());
        if !(unfinished && self.work.join("ready").is_file()) {
            // A virus scanner may still be looking at what was just written.
            for _ in 0..10 {
                if std::fs::remove_dir_all(&self.work).is_ok() || !self.work.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// The folder Arnis created, recognised by its `level.dat`.
fn world_in(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).find(|p| p.join("level.dat").is_file())
}

/// GeoJSON puts the longitude first and closes every ring.
fn geojson(shapes: &[Vec<Point>]) -> Value {
    let rings: Vec<Value> = shapes
        .iter()
        .map(|shape| {
            let ring: Vec<Point> = shape.iter().chain(shape.first()).map(|[lat, lon]| [*lon, *lat]).collect();
            json!([ring])
        })
        .collect();
    json!({ "type": "FeatureCollection", "features": [
        { "type": "Feature", "properties": {}, "geometry": { "type": "MultiPolygon", "coordinates": rings } }
    ] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(value: Value) -> MapRequest {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn checks_the_drawn_area() {
        let plan =
            |area: [f64; 4], spawn: Option<Point>| request(json!({ "area": area, "spawn": spawn })).plan();
        let good = plan([45.46, 9.18, 45.47, 9.20], None).unwrap();
        assert!(good.args.contains(&"--bbox=45.460000,9.180000,45.470000,9.200000".to_owned()));
        assert!((good.spawn[0] - 45.465).abs() < 1e-9 && (good.km2 - 1.738).abs() < 0.01);
        assert!(plan([45.46, 9.18, 45.47, 9.20], Some([46.0, 9.19])).is_err());
        assert!(plan([45.0, 9.0, 45.0001, 9.2], None).is_err());
        assert!(plan([40.0, 5.0, 45.0, 10.0], None).is_err());
        assert!(plan([45.47, 9.18, 45.46, 9.20], None).is_err());
        assert!(request(json!({})).plan().is_err());
        assert!(serde_json::from_value::<MapRequest>(json!({ "outputDir": "x" })).is_err());
    }

    #[test]
    fn a_shape_gets_a_spawn_inside_it() {
        // A "U": the middle of its rectangle is outside.
        let u = json!([
            [45.0, 9.0],
            [45.03, 9.0],
            [45.03, 9.01],
            [45.01, 9.01],
            [45.01, 9.02],
            [45.03, 9.02],
            [45.03, 9.03],
            [45.0, 9.03]
        ]);
        let asked = request(json!({ "shapes": [u] }));
        let plan = asked.plan().unwrap();
        assert!(contains(&asked.shapes[0], plan.spawn), "{:?}", plan.spawn);
        assert!(!plan.args.iter().any(|a| a.starts_with("--bbox")));
        let whole = metres(plan.bounds);
        assert!(plan.km2 < whole[0] * whole[1] / 1e6 * 0.8);
        let written = geojson(&asked.shapes);
        let ring = written["features"][0]["geometry"]["coordinates"][0][0].as_array().unwrap();
        assert_eq!((ring.len(), &ring[0], &ring[8]), (9, &json!([9.0, 45.0]), &json!([9.0, 45.0])));
        assert!(request(json!({ "shapes": [[[45.0, 9.0], [45.1, 9.1]]] })).plan().is_err());
        assert!(request(json!({ "shapes": [asked.shapes[0]], "project": true })).plan().is_err());
    }

    #[test]
    fn a_live_world_needs_only_a_start() {
        let live = |value: Value, known: bool| request(value).live_arguments(known);
        assert!(live(json!({}), false).is_err() && live(json!({}), true).is_ok());
        let args =
            live(json!({ "area": [45.0, 9.0, 45.2, 9.2], "settings": { "winter": true } }), false).unwrap();
        assert!(
            args.contains(&"--spawn-lat=45.100000".to_owned()) && args.contains(&"--winter=true".to_owned())
        );
        assert!(!args.iter().any(|a| a.starts_with("--bbox")));
        assert!(live(json!({ "spawn": [45.0, 9.0], "settings": { "flood-level": 5 } }), false).is_err());
    }

    #[test]
    fn large_projects_are_built_in_pieces() {
        let pieces = |area: [f64; 4], project: bool| {
            let plan = request(json!({ "area": area, "project": project })).plan().unwrap();
            plan.args.iter().any(|a| a == "--unit-regions=auto")
        };
        assert!(pieces([45.40, 9.10, 45.45, 9.20], true));
        assert!(!pieces([45.40, 9.10, 45.45, 9.20], false) && !pieces([45.46, 9.18, 45.47, 9.20], true));
    }

    #[test]
    fn worlds_are_made_for_the_server_that_asked() {
        for (server, oldest) in
            [("26.3", "1.21.4"), ("1.21.4", "1.21.4"), ("1.21.3", "1.21.1"), ("1.20.6", "1.20.1")]
        {
            assert_eq!(oldest_for(server).unwrap(), oldest, "{server}");
        }
        assert!(oldest_for("1.20").is_err() && oldest_for("1.19.4").is_err());
        assert_eq!(phase("Saving world..."), "Salvo il mondo");
        assert_eq!(phase("Something new..."), "Something new");
    }
}
