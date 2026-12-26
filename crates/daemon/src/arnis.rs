//! "Create from the map": the server's world becomes a real place, built by
//! Arnis (https://github.com/louis-e/arnis, Apache-2.0) from OpenStreetMap.
//!
//! Arnis is downloaded from its official releases and run as it is. The world
//! there was before is moved aside, never deleted.

use crate::{instances::Manager, snapshots::now};
use anyhow::{bail, ensure, Context, Result};
use cairn_protocol::shim::Action;
use cairn_vault::{Digest, Remote};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};
use tokio::io::{AsyncBufReadExt, BufReader};

const LATEST: &str = "https://api.github.com/repos/louis-e/arnis/releases/latest";
const DOWNLOADS: &str = "https://github.com/louis-e/arnis/releases/download/";

/// Shown in the app, kept in the server folder and packed with the exported world.
const CREDITS: &str = "Mondo generato con Arnis di Louis Erbkamm (louis-e) e collaboratori, licenza Apache 2.0.\n\
https://github.com/louis-e/arnis - https://arnismc.com\n\
Dati della mappa (c) OpenStreetMap contributors, licenza ODbL: https://www.openstreetmap.org/copyright\n\
Building data by the Arnis project (uso non commerciale: https://tiles.arnisproject.com/entries/v1/TERMS.txt)\n\
Le altre fonti (altitudine, copertura del suolo) sono in \"License and Credits\" di Arnis.\n";

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// Most ground Arnis's data archive serves at real size.
const MAX_KM2: f64 = 25_000.0;

/// What to build: a rectangle drawn on the map and where players start in it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapRequest {
    /// south, west, north, east
    area: [f64; 4],
    /// latitude, longitude; the middle of the area when absent
    spawn: Option<[f64; 2]>,
    /// Also write a .zip for the phone app.
    #[serde(default)]
    export: bool,
}

impl MapRequest {
    /// Arnis's `--bbox` and the spawn point, after checking both.
    fn checked(&self) -> Result<(String, [f64; 2])> {
        let [south, west, north, east] = self.area;
        ensure!(south >= -80.0 && north <= 80.0 && west >= -180.0 && east <= 180.0, "zona fuori dal mondo");
        let height = (north - south) * 111.32;
        let width = (east - west) * 111.32 * ((south + north) / 2.0).to_radians().cos();
        ensure!(height >= 0.1 && width >= 0.1, "la zona deve avere almeno 100 metri per lato");
        ensure!(height * width <= MAX_KM2, "la zona supera il limite di Arnis: {MAX_KM2} km\u{b2}");
        let spawn = self.spawn.unwrap_or([(south + north) / 2.0, (west + east) / 2.0]);
        ensure!(
            (south..=north).contains(&spawn[0]) && (west..=east).contains(&spawn[1]),
            "il punto di partenza deve stare dentro la zona"
        );
        Ok((format!("{south:.6},{west:.6},{north:.6},{east:.6}"), spawn))
    }
}

/// The Italian name of the step in an Arnis line such as `[3/7] Fetching elevation...`.
fn step(line: &str) -> Option<(u64, &'static str)> {
    const STEPS: [&str; 7] = [
        "Scarico i dati della mappa",
        "Leggo la mappa",
        "Scarico altitudine e terreno",
        "Preparo strade ed edifici",
        "Costruisco la zona",
        "Modello il terreno",
        "Salvo il mondo",
    ];
    (1..=7).find(|n| line.contains(&format!("[{n}/7]"))).map(|n| (n, STEPS[n as usize - 1]))
}

/// The working folder of one run, removed when the run ends however it ends.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The folder Arnis created, recognised by its `level.dat`.
fn world_in(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).find(|p| p.join("level.dat").is_file())
}

/// `level-name` from server.properties, if it is a plain folder name.
fn level_name(properties: &str) -> String {
    properties
        .lines()
        .find_map(|l| l.strip_prefix("level-name="))
        .map(str::trim)
        .filter(|n| !n.is_empty() && !n.contains(['/', '\\', ':']) && !n.starts_with('.'))
        .unwrap_or("world")
        .to_owned()
}

fn add_folder(zip: &mut zip::ZipWriter<std::fs::File>, root: &Path, folder: &Path) -> Result<()> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            add_folder(zip, root, &path)?;
        } else {
            let name = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            zip.start_file(name, options)?;
            std::io::copy(&mut std::fs::File::open(&path)?, zip)?;
        }
    }
    Ok(())
}

/// A copy to carry to the phone or tablet app.
fn export(world: &Path, target: &Path) -> Result<()> {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(target)?);
    add_folder(&mut zip, world, world)?;
    zip.start_file("CREDITI-MAPPA.txt", zip::write::SimpleFileOptions::default())?;
    zip.write_all(CREDITS.as_bytes())?;
    zip.finish()?;
    Ok(())
}

impl Manager {
    /// The Arnis program, checked against the digest GitHub records for it.
    async fn arnis_program(&self, job: u64, work: &Path) -> Result<PathBuf> {
        let release: Release = self.vault.http().json(LATEST).await.context("cerco Arnis su GitHub")?;
        let wanted = if cfg!(windows) { "arnis-windows.exe" } else { "arnis-mac-universal" };
        let asset = release
            .assets
            .into_iter()
            .find(|a| a.name.starts_with(wanted))
            .with_context(|| format!("questa versione di Arnis non ha {wanted}"))?;
        ensure!(asset.browser_download_url.starts_with(DOWNLOADS), "indirizzo inatteso per Arnis");
        let sha256 = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
        let remote = Remote {
            url: asset.browser_download_url.clone(),
            digest: Digest::Sha256(sha256.context("Arnis senza impronta di controllo")?.to_owned()),
            size: Some(asset.size),
        };
        let blob = self
            .vault
            .fetch(&remote, &|done, total| self.progress(job, "Scarico Arnis", done, total))
            .await?;

        let program = work.join(if cfg!(windows) { "arnis.exe" } else { "arnis-mac-universal" });
        if asset.name.ends_with(".tar.gz") {
            let status = tokio::process::Command::new("tar")
                .arg("-xzf")
                .arg(&blob)
                .arg("-C")
                .arg(work)
                .status()
                .await?;
            ensure!(status.success(), "non riesco ad aprire il pacchetto di Arnis");
        } else {
            std::fs::copy(&blob, &program)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(program)
    }

    pub fn arnis_job(self: &Arc<Self>, id: &str, request: MapRequest) -> Result<u64> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let (bbox, spawn) = request.checked()?;
        // Arnis worlds open from 1.21.4 on.
        let mut parts = server.version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        let recent = match (parts.next(), parts.next(), parts.next()) {
            (Some(1), Some(minor), patch) => minor > 21 || (minor == 21 && patch.unwrap_or(0) >= 4),
            (Some(major), _, _) => major >= 26,
            _ => false,
        };
        ensure!(recent, "per le mappe serve un server 1.21.4 o più recente");
        let busy = self.claim(id, true)?;
        let job = self.jobs.add();
        let manager = self.clone();
        let id = id.to_owned();
        let task = tokio::spawn(async move {
            let result = manager.arnis_build(job, &id, &bbox, spawn, request.export, &busy).await;
            drop(busy);
            match result {
                Ok(value) => manager.finish(job, cairn_protocol::rpc::JobState::Done, Some(value), None),
                Err(e) => {
                    manager.finish(job, cairn_protocol::rpc::JobState::Failed, None, Some(format!("{e:#}")));
                }
            }
        });
        self.jobs.attach(job, task.abort_handle());
        Ok(job)
    }

    async fn arnis_build(
        self: &Arc<Self>,
        job: u64,
        id: &str,
        bbox: &str,
        spawn: [f64; 2],
        export_zip: bool,
        busy: &crate::data::Busy,
    ) -> Result<Value> {
        ensure!(self.ask(id, Action::Status).await.is_none(), "ferma prima il server");
        let home = self.home(id);
        // A fresh folder every time: nothing of an earlier run can be mistaken for this one.
        // Outside the server folder, so backups do not copy it.
        let folder = Work(self.dirs.data.join(format!("arnis-{}", crate::instances::random_hex(6)?)));
        let work = &folder.0;
        let output = work.join("output");
        std::fs::create_dir_all(&output)?;
        let program = self.arnis_program(job, work).await?;

        self.progress(job, "Avvio Arnis", 0, None);
        let mut child = tokio::process::Command::new(&program)
            .arg("--output-dir")
            .arg(&output)
            .args(["--bbox", bbox, "--christmas", "off", "--no-update-check"])
            .arg(format!("--spawn-lat={:.6}", spawn[0]))
            .arg(format!("--spawn-lng={:.6}", spawn[1]))
            .current_dir(work)
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Cancelling the job stops Arnis too.
            .kill_on_drop(true)
            .spawn()
            .context("Arnis non parte")?;
        let stdout = child.stdout.take().context("output")?;
        let mut stderr = child.stderr.take().context("errors")?;
        let errors = tokio::spawn(async move {
            let mut text = Vec::new();
            let _ = tokio::io::AsyncReadExt::read_to_end(&mut stderr, &mut text).await;
            let text = String::from_utf8_lossy(&text).into_owned();
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            lines[lines.len().saturating_sub(4)..].join("\n")
        });
        let mut lines = BufReader::new(stdout).split(b'\n');
        while let Some(line) = lines.next_segment().await? {
            if let Some((n, name)) = step(&String::from_utf8_lossy(&line)) {
                self.progress(job, name, n - 1, Some(7));
            }
        }
        let status = child.wait().await?;
        let errors = errors.await.unwrap_or_default();
        ensure!(status.success(), "Arnis si è fermato: {errors}");
        let world = world_in(&output).context("Arnis non ha creato il mondo")?;

        self.back_up_before_change(busy, "prima della mappa").await?;
        self.progress(job, "Metto il mondo nel server", 0, None);
        let properties = std::fs::read_to_string(home.join("server.properties")).unwrap_or_default();
        let level = level_name(&properties);
        let stamp = now();
        for suffix in ["", "_nether", "_the_end"] {
            let old = home.join(format!("{level}{suffix}"));
            if old.exists() {
                std::fs::rename(&old, home.join(format!("{level}{suffix}-prima-della-mappa-{stamp:x}")))?;
            }
        }
        std::fs::rename(&world, home.join(&level))?;
        std::fs::write(home.join("CREDITI-MAPPA.txt"), CREDITS)?;

        // Best effort: the server already has its world.
        let downloads = export_zip
            .then(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }))
            .flatten()
            .map(|h| PathBuf::from(h).join("Downloads"));
        let target = downloads.map(|d| d.join(format!("Cairn mappa {stamp:x}.zip")));
        let exported = match target {
            Some(target) => {
                let (from, to) = (home.join(&level), target.clone());
                let done = tokio::task::spawn_blocking(move || export(&from, &to)).await?;
                done.is_ok().then(|| target.display().to_string())
            }
            None => None,
        };
        Ok(json!({ "exported": exported, "credits": CREDITS }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_drawn_area() {
        let request = |area, spawn| MapRequest { area, spawn, export: false };
        let (bbox, spawn) = request([45.46, 9.18, 45.47, 9.20], None).checked().unwrap();
        assert_eq!(bbox, "45.460000,9.180000,45.470000,9.200000");
        assert!((spawn[0] - 45.465).abs() < 1e-9 && (spawn[1] - 9.19).abs() < 1e-9);
        assert!(request([45.46, 9.18, 45.47, 9.20], Some([46.0, 9.19])).checked().is_err());
        assert!(request([45.0, 9.0, 45.0001, 9.2], None).checked().is_err());
        assert!(request([40.0, 5.0, 45.0, 10.0], None).checked().is_err());
    }

    #[test]
    fn reads_steps_and_level_name() {
        assert_eq!(step("[3/7] Fetching elevation..."), Some((3, "Scarico altitudine e terreno")));
        assert_eq!(step("hello"), None);
        assert_eq!(level_name("level-name=citta\n"), "citta");
        assert_eq!(level_name("level-name=../fuori\n"), "world");
    }
}
