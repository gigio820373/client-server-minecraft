//! Keeps the user's tuning choices next to the instance and applies the plan
//! when the server starts.

use crate::{guard, instances::Manager};
use anyhow::{ensure, Context, Result};
use cairn_adaptive_tuner as tuner;
use cairn_core::{InstanceSpec, ServerInfo};
use cairn_protocol::rpc::TunerSetParams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf};

pub(crate) const FILE: &str = "tuning.json";
const BRIDGE: &str = "plugins/CairnBridge.jar";
const BRIDGE_JAR: &[u8] = include_bytes!("../bridge/CairnBridge.jar");

/// The bridge is a Paper plugin, and it only helps where tick times are read.
fn can_govern(server: &ServerInfo) -> bool {
    cairn_providers::runs_paper_plugins(&server.provider) && crate::metrics::has_tick_query(&server.version)
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    pub mode: tuner::Mode,
    pub preset: tuner::Preset,
    pub settings: BTreeMap<String, tuner::Setting>,
    /// What the tuner last wrote into server.properties, to notice hand edits.
    pub written: BTreeMap<String, u32>,
    /// Adjust distances while the server runs. Opt in: it installs a plugin.
    pub governor: bool,
    /// False, the default, preserves vanilla behaviour.
    pub allow_gameplay: bool,
    /// The governor's thresholds in ms per tick; 0 means the usual ones.
    pub slow: u32,
    pub calm: u32,
}

/// Simulation distance decides how far farms and redstone keep working.
fn preserved(state: &State, key: &str) -> bool {
    key == tuner::SIMULATION && !state.allow_gameplay && state.setting(key) == tuner::Setting::Auto
}

impl State {
    pub fn slow_ms(&self) -> u32 {
        if self.slow == 0 {
            45
        } else {
            self.slow
        }
    }

    pub fn calm_ms(&self) -> u32 {
        if self.calm == 0 {
            30
        } else {
            self.calm
        }
    }

    pub fn setting(&self, key: &str) -> tuner::Setting {
        self.settings.get(key).copied().unwrap_or_default()
    }
}

impl Manager {
    fn tuning_path(&self, id: &str) -> PathBuf {
        self.home(id).join(FILE)
    }

    /// No file means manual: existing servers are never changed unasked.
    pub(crate) fn tuning(&self, id: &str) -> State {
        std::fs::read(self.tuning_path(id))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save_tuning(&self, id: &str, state: &State) -> Result<()> {
        std::fs::write(self.tuning_path(id), serde_json::to_vec_pretty(state)?)?;
        Ok(())
    }

    /// The plan for this computer as it is now.
    fn plan_for(&self, id: &str, state: &State) -> Result<tuner::Plan> {
        let machine = self.machine();
        let preset = match state.preset {
            tuner::Preset::Smart
                if machine.on_battery == Some(true)
                    || matches!(machine.memory_pressure, Some("warning" | "critical")) =>
            {
                tuner::Preset::Eco
            }
            preset => preset,
        };
        let mut plan = tuner::plan(&self.hardware()?, self.mod_count(id), preset);
        // What a running server already holds is not taken by others.
        let own =
            self.metrics.lock().unwrap().get(id).and_then(|s| s.samples.back()).map_or(0, |s| s.memory_bytes);
        if let Some(available) =
            machine.available_memory_mb.map(|a| a + u32::try_from(own / 1_048_576).unwrap_or(0))
        {
            tuner::fit_memory(&mut plan, available);
        }
        Ok(plan)
    }

    /// What would be written for `key`: the user's choice first; farms keep
    /// their reach unless gameplay changes were allowed.
    fn target(&self, state: &State, plan: &tuner::Plan, key: &str, current: Option<u32>) -> u32 {
        let setting = state.setting(key);
        if preserved(state, key) {
            // Minecraft's own default when the file does not say.
            return current.unwrap_or(10);
        }
        setting.resolve(plan.value(key))
    }

    fn hardware(&self) -> Result<tuner::Hardware> {
        let total = self.platform.host_info()?.total_ram_bytes / (1024 * 1024);
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let cores = self.platform.cpu_cores();
        let (performance_cores, efficiency_cores) = cores.unwrap_or((logical.div_ceil(2), 0));
        Ok(tuner::Hardware {
            performance_cores,
            efficiency_cores,
            cores_known: cores.is_some(),
            total_memory_mb: u32::try_from(total).unwrap_or(u32::MAX),
        })
    }

    fn mod_count(&self, id: &str) -> usize {
        std::fs::read_dir(self.home(id).join("mods")).map_or(0, |entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|x| x == "jar"))
                .count()
        })
    }

    /// A new server is tuned automatically; what was chosen for it stays.
    pub(crate) fn init_tuning(&self, id: &str, memory_mb: Option<u32>) -> Result<()> {
        let mut state = State { mode: tuner::Mode::Auto, ..State::default() };
        if let Some(value) = memory_mb {
            state.settings.insert(tuner::MEMORY.into(), tuner::Setting::Pinned { value });
        }
        if let Some(properties) = guard::read(&self.home(id))? {
            for key in [tuner::VIEW, tuner::SIMULATION] {
                if let Some(value) = guard::value(&properties, key).and_then(|v| v.parse().ok()) {
                    state.settings.insert(key.into(), tuner::Setting::Pinned { value });
                }
            }
        }
        self.save_tuning(id, &state)
    }

    /// Called by `start`: the plugin is there only while it is wanted.
    pub(crate) fn prepare_bridge(&self, spec: &InstanceSpec) -> Result<()> {
        let Some(server) = &spec.server else { return Ok(()) };
        let state = self.tuning(&spec.id);
        let jar = self.home(&spec.id).join(BRIDGE);
        let governed = state.mode == tuner::Mode::Auto && state.governor && can_govern(server);
        // It is also what closes the door to Bedrock players mid-game.
        let paper = cairn_providers::runs_paper_plugins(&server.provider)
            && (self.has_crossplay(&spec.id) || self.has_helper(&spec.id));
        if governed || paper {
            std::fs::create_dir_all(jar.parent().context("plugins folder")?)?;
            std::fs::write(jar, BRIDGE_JAR)?;
        } else if jar.exists() {
            std::fs::remove_file(jar)?;
        }
        Ok(())
    }

    /// Judges the latest tick times and, if needed, tells the server.
    pub(crate) async fn govern(&self, id: &str) -> Result<()> {
        // A spec that just went away has nothing to govern.
        let paper = self.spec(id)?.server.is_some_and(|s| cairn_providers::runs_paper_plugins(&s.provider));
        let state = self.tuning(id);
        if state.mode != tuner::Mode::Auto || !state.governor {
            return Ok(());
        }
        let properties = guard::read(&self.home(id))?.unwrap_or_default();
        let bounds = |key: &str, floor: u32| {
            // Minecraft's own default when the file does not say.
            let launched = guard::value(&properties, key).and_then(|v| v.parse().ok()).unwrap_or(10);
            state.setting(key).bounds(launched, floor)
        };
        let (view, mut simulation) = (bounds(tuner::VIEW, 6), bounds(tuner::SIMULATION, 4));
        if !state.allow_gameplay {
            simulation.min = simulation.max;
        }
        let mut chunky = None;
        let change = {
            let mut all = self.metrics.lock().unwrap();
            let Some(series) = all.get_mut(id) else { return Ok(()) };
            let Some(tick) = series.tick else { return Ok(()) };
            // Making the world ahead can wait while the server struggles.
            if series.chunky && !series.chunky_held && tick.p95 > state.slow_ms() as f32 {
                (series.chunky_held, chunky) = (true, Some("chunky pause"));
            } else if series.chunky_held && tick.p95 < state.calm_ms() as f32 {
                (series.chunky_held, chunky) = (false, Some("chunky continue"));
            }
            if series.bridge && paper {
                let governor = series.governor.get_or_insert_with(|| {
                    tuner::Governor::new(view, simulation).with_thresholds(state.slow_ms(), state.calm_ms())
                });
                let before = (governor.view, governor.simulation);
                governor.observe(tick.p95, crate::snapshots::now()).map(|after| (before, after))
            } else {
                None
            }
        };
        if let Some(line) = chunky {
            let _ = self.command(id, line.into()).await;
        }
        if let Some(((old_view, old_sim), (view, simulation))) = change {
            // A server that just stopped is not an error.
            if self.command(id, format!("cairnbridge distance {view} {simulation}")).await.is_ok() {
                let before = format!("{old_view}/{old_sim}");
                self.audit(id, "governor view/simulation", &before, &format!("{view}/{simulation}"))?;
            }
        }
        Ok(())
    }

    /// Called by `start`, under its lock. Returns the spec to launch.
    pub(crate) fn apply_tuning(&self, spec: InstanceSpec) -> Result<InstanceSpec> {
        let state = self.tuning(&spec.id);
        if spec.server.is_none() || state.mode != tuner::Mode::Auto {
            return Ok(spec);
        }
        self.write_plan(spec, state)
    }

    pub(crate) fn write_plan(&self, mut spec: InstanceSpec, mut state: State) -> Result<InstanceSpec> {
        let Some(mut server) = spec.server.clone() else { return Ok(spec) };
        let hardware = self.hardware()?;
        let plan = self.plan_for(&spec.id, &state)?;

        let ceiling = hardware.total_memory_mb.saturating_sub(1024).max(1024);
        let memory = state.setting(tuner::MEMORY).resolve(plan.memory_mb).clamp(512, ceiling);
        if let Some(at) = spec.args.iter().position(|a| a.starts_with("-Xmx")) {
            let mut args = spec.args.clone();
            args[at] = format!("-Xmx{memory}M");
            for arg in &mut args {
                if arg.starts_with("-Xms") {
                    *arg = format!("-Xms{}M", memory.min(1024));
                }
            }
            args.retain(|a| !tuner::GC_FLAGS.contains(&a.as_str()));
            let at = args.iter().position(|a| a.starts_with("-Xmx")).map_or(0, |i| i + 1);
            args.splice(at..at, tuner::GC_FLAGS.map(str::to_owned));
            let before = std::mem::replace(&mut server.memory_mb, memory);
            spec.args = args;
            spec.server = Some(server);
            {
                let store = self.store.lock().unwrap();
                store.set_args(&spec.id, &spec.args)?;
                store.set_server(&spec.id, spec.server.as_ref().context("server")?)?;
            }
            if before != memory {
                self.audit(&spec.id, "memory", &before.to_string(), &memory.to_string())?;
            }
        }

        let home = self.home(&spec.id);
        if let Some(mut properties) = guard::read_for_edit(&home)? {
            let mut changed = false;
            for key in [tuner::VIEW, tuner::SIMULATION] {
                let current = guard::value(&properties, key).map(str::to_owned);
                let now = current.as_deref().and_then(|v| v.parse().ok());
                let target = self.target(&state, &plan, key, now).to_string();
                // Edited by hand since we wrote it: ask, never overwrite.
                let edited = state
                    .written
                    .get(key)
                    .is_some_and(|w| current.as_ref().is_some_and(|c| *c != w.to_string()));
                if edited || preserved(&state, key) {
                    continue;
                }
                if current.as_deref() != Some(target.as_str()) {
                    properties = guard::set_value(&properties, key, &target);
                    self.audit(&spec.id, key, current.as_deref().unwrap_or(""), &target)?;
                    changed = true;
                }
                state.written.insert(key.into(), target.parse()?);
            }
            if changed {
                let file = home.join("server.properties");
                std::fs::copy(&file, home.join("server.properties.before-tuning"))?;
                std::fs::write(file, properties)?;
            }
            self.save_tuning(&spec.id, &state)?;
        }
        Ok(spec)
    }

    pub fn tuner_view(&self, id: &str) -> Result<Value> {
        let server = self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let state = self.tuning(id);
        let hardware = self.hardware()?;
        let plan = self.plan_for(id, &state)?;
        let properties = guard::read(&self.home(id))?.unwrap_or_default();
        let values: Vec<Value> = tuner::KEYS
            .iter()
            .map(|key| {
                let current = if *key == tuner::MEMORY {
                    Some(server.memory_mb)
                } else {
                    guard::value(&properties, key).and_then(|v| v.parse().ok())
                };
                let setting = state.setting(key);
                json!({
                    "key": key,
                    "setting": setting,
                    "current": current,
                    "planned": self.target(&state, &plan, key, current),
                })
            })
            .collect();
        let mut view = json!({
            "mode": state.mode,
            "preset": state.preset,
            "governor": state.governor,
            "governorAvailable": can_govern(&server),
            "hardware": hardware,
            "reasons": plan.reasons,
            "values": values,
        });
        let extra = self.optimize_view(id, &state)?;
        if let (Some(view), Value::Object(extra)) = (view.as_object_mut(), extra) {
            view.extend(extra);
        }
        Ok(view)
    }

    /// Takes effect at the next start.
    pub async fn tuner_set(&self, params: TunerSetParams) -> Result<()> {
        let id = &params.instance_id;
        self.spec(id)?.server.context("this instance is not a Minecraft server")?;
        let _guard = self.transition.lock().await;
        self.ensure_not_restoring(id)?;
        let mut state = self.tuning(id);
        if let Some(mode) = params.mode {
            state.mode = serde_json::from_value(Value::String(mode)).context("unknown mode")?;
            // Turning it on is consent to replace what is there now.
            state.written.clear();
        }
        if let Some(preset) = params.preset {
            state.preset = serde_json::from_value(Value::String(preset)).context("unknown preset")?;
        }
        if let Some(governor) = params.governor {
            state.governor = governor;
        }
        if let Some(allow) = params.allow_gameplay {
            state.allow_gameplay = allow;
        }
        if let Some(slow) = params.slow_ms {
            ensure!((25..=60).contains(&slow), "choose between 25 and 60 ms");
            state.slow = slow;
        }
        if let Some(calm) = params.calm_ms {
            ensure!((10..=45).contains(&calm), "choose between 10 and 45 ms");
            state.calm = calm;
        }
        if let Some(key) = params.key {
            ensure!(tuner::KEYS.contains(&key.as_str()), "unknown setting '{key}'");
            let setting: tuner::Setting = serde_json::from_value(params.setting.context("missing setting")?)?;
            ensure!(setting.fits(&key, &self.hardware()?), "that value is out of range for {key}");
            self.audit(id, &format!("tuner {key}"), "", &serde_json::to_string(&setting)?)?;
            // A choice made here beats an earlier hand edit of the file.
            state.written.remove(&key);
            state.settings.insert(key, setting);
        }
        self.save_tuning(id, &state)
    }

    /// A value set by hand elsewhere must survive the next automatic start.
    pub(crate) fn pin(&self, id: &str, key: &str, value: u32) -> Result<()> {
        let mut state = self.tuning(id);
        if state.mode != tuner::Mode::Auto {
            return Ok(());
        }
        state.settings.insert(key.into(), tuner::Setting::Pinned { value });
        if key != tuner::MEMORY {
            state.written.insert(key.into(), value);
        }
        self.save_tuning(id, &state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_tuning_file_still_reads_and_preserves_vanilla() {
        let old =
            r#"{"mode":"auto","preset":"max","settings":{},"written":{"view-distance":8},"governor":true}"#;
        let state: State = serde_json::from_str(old).unwrap();
        assert!(!state.allow_gameplay && state.governor);
        assert_eq!((state.slow_ms(), state.calm_ms()), (45, 30));
        assert!(preserved(&state, tuner::SIMULATION) && !preserved(&state, tuner::VIEW));
        let mut pinned = state;
        pinned.settings.insert(tuner::SIMULATION.into(), tuner::Setting::Pinned { value: 6 });
        assert!(!preserved(&pinned, tuner::SIMULATION));
    }
}
