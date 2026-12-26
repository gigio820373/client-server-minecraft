//! What the computer is like right now, applying a proposal on request with a
//! way back, and measuring a running server.

use crate::{instances::Manager, metrics::Series, snapshots::now, tuning::State};
use anyhow::{ensure, Context, Result};
use cairn_adaptive_tuner as tuner;
use cairn_protocol::rpc::BenchParams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const BACKUP: &str = "tuning-backup";
const BENCH: &str = "bench.json";
pub(crate) const SCENARIOS: [&str; 8] = [
    "Server vuoto",
    "Giocatori",
    "Farm agricole",
    "Farm di mob",
    "Villager",
    "Redstone",
    "Tramogge",
    "Generazione di chunk",
];

/// What the system says at this moment. `None` means it did not say.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Machine {
    pub system: Option<String>,
    pub threads: u32,
    pub physical_cores: Option<u32>,
    pub available_memory_mb: Option<u32>,
    pub cpu_percent: Option<f32>,
    pub free_disk_mb: Option<u64>,
    pub disk: Option<&'static str>,
    pub on_battery: Option<bool>,
    pub memory_pressure: Option<&'static str>,
}

fn disk_of(path: &Path) -> (Option<u64>, Option<&'static str>) {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let Some(disk) = disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
    else {
        return (None, None);
    };
    let kind = match disk.kind() {
        sysinfo::DiskKind::SSD => Some("SSD"),
        sysinfo::DiskKind::HDD => Some("disco meccanico"),
        sysinfo::DiskKind::Unknown(_) => None,
    };
    (Some(disk.available_space() / 1_048_576), kind)
}

/// Java's own file says which version it is.
fn java_version(program: &str) -> Option<String> {
    let release = Path::new(program).parent()?.parent()?.join("release");
    let text = std::fs::read_to_string(release).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("JAVA_VERSION="))?;
    Some(line.trim_matches('"').to_owned())
}

/// Times and number of the garbage collector's pauses in its log.
pub(crate) fn gc_pauses(text: &str) -> (u32, f32) {
    text.lines()
        .filter(|l| l.contains("GC(") && l.contains(") Pause"))
        .filter_map(|l| {
            l.trim_end().strip_suffix("ms")?.rsplit(' ').next()?.replace(',', ".").parse::<f32>().ok()
        })
        .fold((0, 0.0), |(n, total), ms| (n + 1, total + ms))
}

/// A measurement in progress, fed by the sampler.
pub(crate) struct Run {
    pub scenario: String,
    pub seconds: u64,
    pub until: u64,
    pub gc_from: u64,
    pub ticks: Vec<(Option<f32>, f32)>,
    pub cpu: Vec<f32>,
    pub memory: u64,
    pub players: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Measure {
    pub at: u64,
    pub scenario: String,
    pub seconds: u64,
    pub samples: usize,
    pub tps: Option<f32>,
    pub tick_average: Option<f32>,
    pub tick_p95: Option<f32>,
    pub tick_worst: Option<f32>,
    pub cpu_percent: Option<f32>,
    pub memory_peak_mb: Option<u64>,
    pub gc_pauses: Option<u32>,
    pub gc_total_ms: Option<f32>,
    pub players: usize,
}

fn mean(values: &[f32]) -> Option<f32> {
    (!values.is_empty()).then(|| values.iter().sum::<f32>() / values.len() as f32)
}

impl Run {
    pub(crate) fn finish(self, at: u64, gc: Option<(u32, f32)>) -> Measure {
        let average: Vec<f32> = self.ticks.iter().filter_map(|t| t.0).collect();
        let p95: Vec<f32> = self.ticks.iter().map(|t| t.1).collect();
        let tick_average = mean(&average);
        Measure {
            at,
            scenario: self.scenario,
            seconds: self.seconds,
            samples: self.ticks.len(),
            // At most 20 ticks a second; fewer only when one takes over 50 ms.
            tps: tick_average.map(|ms| if ms <= 50.0 { 20.0 } else { 1000.0 / ms }),
            tick_average,
            tick_p95: mean(&p95),
            tick_worst: p95.iter().copied().reduce(f32::max),
            cpu_percent: mean(&self.cpu),
            memory_peak_mb: (self.memory > 0).then_some(self.memory / 1_048_576),
            gc_pauses: gc.map(|g| g.0),
            gc_total_ms: gc.map(|g| g.1),
            players: self.players,
        }
    }
}

/// Newest first.
pub(crate) fn measures(home: &Path) -> Vec<Measure> {
    std::fs::read(home.join(BENCH)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub(crate) fn keep_measure(home: &Path, measure: Measure) -> Result<()> {
    let mut all = measures(home);
    all.insert(0, measure);
    all.truncate(20);
    std::fs::write(home.join(BENCH), serde_json::to_vec_pretty(&all)?)?;
    Ok(())
}

/// Closes a measurement whose time is up.
pub(crate) fn close_run(home: &Path, series: &mut Series) -> Result<()> {
    if series.run.as_ref().is_none_or(|r| now() < r.until) {
        return Ok(());
    }
    let run = series.run.take().context("measurement")?;
    let gc = std::fs::read(home.join("gc.log")).ok().map(|bytes| {
        let from = usize::try_from(run.gc_from).unwrap_or(0);
        // A shorter file started over while we were measuring.
        gc_pauses(&String::from_utf8_lossy(bytes.get(from..).unwrap_or(&bytes)))
    });
    keep_measure(home, run.finish(now(), gc))
}

/// What is saved before a proposal is written.
#[derive(Serialize, Deserialize)]
struct Before {
    args: Vec<String>,
    memory_mb: u32,
    tuning: Option<String>,
    properties: Option<String>,
}

fn newest_backup(home: &Path) -> Option<PathBuf> {
    std::fs::read_dir(home.join(BACKUP))
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .max_by_key(|p| p.file_stem().and_then(|s| s.to_str()?.parse::<u64>().ok()))
}

impl Manager {
    pub(crate) fn machine(&self) -> Machine {
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        system.refresh_cpu_usage();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        system.refresh_cpu_usage();
        let available = system.available_memory() / 1_048_576;
        let (free_disk_mb, disk) = disk_of(&self.dirs.data);
        Machine {
            system: sysinfo::System::long_os_version(),
            threads: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
            physical_cores: system.physical_core_count().map(|n| n as u32),
            available_memory_mb: (available > 0).then(|| u32::try_from(available).unwrap_or(u32::MAX)),
            cpu_percent: Some(system.global_cpu_usage()).filter(|p| p.is_finite()),
            free_disk_mb,
            disk,
            on_battery: self.platform.on_battery(),
            memory_pressure: self.platform.memory_pressure(),
        }
    }

    pub(crate) fn optimize_view(&self, id: &str, state: &State) -> Result<Value> {
        let home = self.home(id);
        let spec = self.spec(id)?;
        let running = self
            .metrics
            .lock()
            .unwrap()
            .get(id)
            .and_then(|s| s.run.as_ref().map(|r| r.until.saturating_sub(now())));
        Ok(json!({
            "allowGameplay": state.allow_gameplay,
            "slowMs": state.slow_ms(),
            "calmMs": state.calm_ms(),
            "machine": self.machine(),
            "java": java_version(&spec.program),
            "canRestore": newest_backup(&home).is_some(),
            "scenarios": SCENARIOS,
            "measuring": running,
            "measures": measures(&home),
        }))
    }

    /// Writes the proposal now, keeping a copy of what was there.
    pub async fn tuner_apply(&self, id: &str) -> Result<()> {
        let spec = self.spec(id)?;
        let server = spec.server.clone().context("this instance is not a Minecraft server")?;
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, cairn_protocol::shim::Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        let home = self.home(id);
        let read = |name: &str| std::fs::read_to_string(home.join(name)).ok();
        let before = Before {
            args: spec.args.clone(),
            memory_mb: server.memory_mb,
            tuning: read(crate::tuning::FILE),
            properties: read("server.properties"),
        };
        std::fs::create_dir_all(home.join(BACKUP))?;
        std::fs::write(home.join(BACKUP).join(format!("{}.json", now())), serde_json::to_vec(&before)?)?;
        let mut state = self.tuning(id);
        // Asking to apply is consent to replace what is there now.
        state.written.clear();
        self.save_tuning(id, &state)?;
        self.write_plan(spec, state)?;
        Ok(())
    }

    /// Puts back what was there before the last apply, and leaves it alone.
    pub async fn tuner_restore(&self, id: &str) -> Result<()> {
        let mut spec = self.spec(id)?;
        let mut server = spec.server.take().context("this instance is not a Minecraft server")?;
        let _guard = self.transition.lock().await;
        ensure!(self.ask(id, cairn_protocol::shim::Action::Status).await.is_none(), "stop the server first");
        self.ensure_not_restoring(id)?;
        let home = self.home(id);
        let file = newest_backup(&home).context("there is nothing to put back")?;
        let before: Before = serde_json::from_slice(&std::fs::read(&file)?)?;
        if let Some(properties) = &before.properties {
            std::fs::write(home.join("server.properties"), properties)?;
        }
        server.memory_mb = before.memory_mb;
        {
            let store = self.store.lock().unwrap();
            store.set_args(id, &before.args)?;
            store.set_server(id, &server)?;
        }
        let mut state: State =
            before.tuning.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        // Otherwise the next start would write the proposal again.
        state.mode = tuner::Mode::Manual;
        self.save_tuning(id, &state)?;
        std::fs::remove_file(file)?;
        self.audit(id, "tuner", "applied", "restored")
    }

    /// Watches the running server for a while. It adds no load of its own.
    pub async fn tuner_bench(&self, params: BenchParams) -> Result<()> {
        let id = &params.instance_id;
        ensure!(SCENARIOS.contains(&params.scenario.as_str()), "unknown scenario");
        ensure!((30..=600).contains(&params.seconds), "choose between 30 seconds and 10 minutes");
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        ensure!(crate::metrics::has_tick_query(&server.version), "this needs Minecraft 1.20.3 or newer");
        let gc_from = std::fs::metadata(self.home(id).join("gc.log")).map_or(0, |m| m.len());
        let mut all = self.metrics.lock().unwrap();
        let series = all.get_mut(id).context("start the server first")?;
        ensure!(series.ready(), "wait for the server to finish starting");
        ensure!(series.run.is_none(), "already measuring");
        series.run = Some(Run {
            scenario: params.scenario,
            seconds: params.seconds,
            until: now() + params.seconds,
            gc_from,
            ticks: Vec::new(),
            cpu: Vec::new(),
            memory: 0,
            players: 0,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_collector_log() {
        let log = "[t] GC(0) Pause Young (Normal) (G1 Evacuation Pause) 90M->30M(512M) 12.500ms\n\
                   [t] GC(1) Concurrent Mark Cycle 40.000ms\n[t] GC(2) Pause Remark 60M->60M(512M) 7,500ms\n";
        assert_eq!(gc_pauses(log), (2, 20.0));
    }

    #[test]
    fn a_measure_says_only_what_it_saw() {
        let run = |ticks| Run {
            scenario: "Redstone".into(),
            seconds: 60,
            until: 0,
            gc_from: 0,
            ticks,
            cpu: vec![],
            memory: 0,
            players: 1,
        };
        let measure = run(vec![(Some(20.0), 30.0), (Some(80.0), 90.0)]).finish(5, None);
        assert_eq!(
            (measure.tick_average, measure.tick_worst, measure.tps),
            (Some(50.0), Some(90.0), Some(20.0))
        );
        let empty = run(vec![]).finish(6, None);
        assert_eq!((empty.tps, empty.cpu_percent, empty.gc_pauses), (None, None, None));
        let home = std::env::temp_dir().join(format!("cairn-bench-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        keep_measure(&home, measure.clone()).unwrap();
        assert_eq!(measures(&home), [measure]);
        std::fs::remove_dir_all(home).unwrap();
    }
}
