//! From "this computer, this server" to the values a server should start with.
//! Pure and deterministic: it reads nothing and writes nothing.

use serde::{Deserialize, Serialize};

pub const MEMORY: &str = "memory";
pub const VIEW: &str = "view-distance";
pub const SIMULATION: &str = "simulation-distance";
pub const KEYS: [&str; 3] = [MEMORY, VIEW, SIMULATION];

/// G1 settings that are safe from Java 8 to 25. Anything listed here is owned
/// by the tuner and replaced on every start in automatic mode.
pub const GC_FLAGS: [&str; 4] =
    ["-XX:+UseG1GC", "-XX:+ParallelRefProcEnabled", "-XX:MaxGCPauseMillis=200", "-XX:+DisableExplicitGC"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub performance_cores: u32,
    pub efficiency_cores: u32,
    /// False when the operating system did not say which cores are which.
    pub cores_known: bool,
    pub total_memory_mb: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Eco,
    #[default]
    Balanced,
    Max,
    /// Balanced, turning to eco on battery or in a crowded computer.
    Smart,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Auto,
    /// The tuner only advises.
    #[default]
    Manual,
}

/// What the user decided about one value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Setting {
    #[default]
    Auto,
    Pinned {
        value: u32,
    },
    Range {
        min: u32,
        max: u32,
    },
}

impl Setting {
    pub fn resolve(self, tuned: u32) -> u32 {
        match self {
            Self::Auto => tuned,
            Self::Pinned { value } => value,
            Self::Range { min, max } => tuned.clamp(min, max.max(min)),
        }
    }

    /// Whether every value it names is acceptable for `key`.
    pub fn fits(self, key: &str, hardware: &Hardware) -> bool {
        let limits =
            if key == MEMORY { 1024..=hardware.total_memory_mb.saturating_sub(1024) } else { 3..=32 };
        match self {
            Self::Auto => true,
            Self::Pinned { value } => limits.contains(&value),
            Self::Range { min, max } => min <= max && limits.contains(&min) && limits.contains(&max),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub memory_mb: u32,
    pub view_distance: u32,
    pub simulation_distance: u32,
    pub reasons: Vec<String>,
}

impl Plan {
    pub fn value(&self, key: &str) -> u32 {
        match key {
            MEMORY => self.memory_mb,
            VIEW => self.view_distance,
            _ => self.simulation_distance,
        }
    }
}

pub fn plan(hardware: &Hardware, mods: usize, preset: Preset) -> Plan {
    let wanted: u32 = match mods {
        0..=50 => 4096,
        51..=150 => 6144,
        _ => 8192,
    };
    let wanted = match preset {
        Preset::Eco => wanted - 1024,
        Preset::Balanced | Preset::Smart => wanted,
        Preset::Max => wanted + 2048,
    };
    let total = hardware.total_memory_mb;
    // The larger of 4 GB and a quarter stays with the system and the game.
    let free = total.saturating_sub(4096.max(total / 4));
    let memory_mb = (wanted.min(free) / 512 * 512).max(1024);

    let (view, simulation) = match hardware.performance_cores {
        0..=4 => (8, 5),
        5..=6 => (10, 6),
        _ => (12, 8),
    };
    let (view, simulation) = match preset {
        Preset::Eco => (view - 2, simulation - 1),
        Preset::Balanced | Preset::Smart => (view, simulation),
        Preset::Max => (view + 2, simulation + 2),
    };
    let view_distance = if mods > 150 { view - 2 } else { view };

    let mut reasons = vec![
        format!("{memory_mb} MB di heap: {mods} mod, {total} MB di RAM nel computer"),
        format!("distanze in base a {} core veloci", hardware.performance_cores),
    ];
    if wanted > free {
        reasons.push("heap ridotto per lasciare memoria al sistema".into());
    }
    if !hardware.cores_known {
        reasons.push("il sistema non distingue i core: numero stimato".into());
    }
    Plan { memory_mb, view_distance, simulation_distance: simulation, reasons }
}

/// Never asks for more than what is free now can hold: Java also needs memory
/// beyond its heap, and the system must not start swapping.
pub fn fit_memory(plan: &mut Plan, available_mb: u32) {
    let fits = (available_mb.saturating_sub(768) * 4 / 5 / 512 * 512).max(1024);
    if fits < plan.memory_mb {
        plan.memory_mb = fits;
        plan.reasons.push(format!("heap ridotto: ora sono liberi solo {available_mb} MB"));
    }
}

/// Lowest and highest value the governor may use for one distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min: u32,
    pub max: u32,
}

impl Setting {
    /// The server never goes above what it started with; a pin never moves.
    pub fn bounds(self, launched: u32, floor: u32) -> Bounds {
        let min = match self {
            Self::Auto => floor,
            Self::Pinned { value } => value.max(launched),
            Self::Range { min, .. } => min,
        };
        Bounds { min: min.min(launched), max: launched }
    }
}

const SLOW_MS: f32 = 45.0;
const CALM_MS: f32 = 30.0;
const SLOW_SAMPLES: u8 = 2;
const CALM_SAMPLES: u8 = 6;
const COOLDOWN_S: u64 = 90;

/// Lowers distances while a running server cannot keep up, and gives them
/// back once it has been calm for a while.
#[derive(Debug, Clone)]
pub struct Governor {
    pub view: u32,
    pub simulation: u32,
    view_bounds: Bounds,
    simulation_bounds: Bounds,
    slow: u8,
    calm: u8,
    slow_ms: f32,
    calm_ms: f32,
    changed_at: u64,
}

impl Governor {
    pub fn new(view: Bounds, simulation: Bounds) -> Self {
        let (v, s) = (view.max, simulation.max);
        Self {
            view: v,
            simulation: s,
            view_bounds: view,
            simulation_bounds: simulation,
            slow: 0,
            calm: 0,
            slow_ms: SLOW_MS,
            calm_ms: CALM_MS,
            changed_at: 0,
        }
    }

    /// The user's own thresholds, in milliseconds per tick.
    pub fn with_thresholds(mut self, slow_ms: u32, calm_ms: u32) -> Self {
        self.slow_ms = slow_ms as f32;
        self.calm_ms = calm_ms.min(slow_ms.saturating_sub(5)) as f32;
        self
    }

    /// `p95` is in milliseconds per tick. Returns the new distances, if any.
    pub fn observe(&mut self, p95: f32, now: u64) -> Option<(u32, u32)> {
        self.slow = if p95 > self.slow_ms { self.slow.saturating_add(1) } else { 0 };
        self.calm = if p95 < self.calm_ms { self.calm.saturating_add(1) } else { 0 };
        if now < self.changed_at + COOLDOWN_S {
            return None;
        }
        let before = (self.view, self.simulation);
        if self.slow >= SLOW_SAMPLES {
            // Simulation is what costs the server the most: it goes first.
            if self.simulation > self.simulation_bounds.min {
                self.simulation -= 1;
            } else {
                self.view = self.view.saturating_sub(2).max(self.view_bounds.min);
            }
        } else if self.calm >= CALM_SAMPLES {
            if self.view < self.view_bounds.max {
                self.view = (self.view + 2).min(self.view_bounds.max);
            } else {
                self.simulation = (self.simulation + 1).min(self.simulation_bounds.max);
            }
        }
        if before == (self.view, self.simulation) {
            return None;
        }
        (self.slow, self.calm, self.changed_at) = (0, 0, now);
        Some((self.view, self.simulation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn computer(cores: u32, gb: u32) -> Hardware {
        Hardware {
            performance_cores: cores,
            efficiency_cores: 0,
            cores_known: true,
            total_memory_mb: gb * 1024,
        }
    }

    #[test]
    fn the_same_inputs_give_the_same_plan() {
        let big = plan(&computer(8, 32), 200, Preset::Balanced);
        assert_eq!(big, plan(&computer(8, 32), 200, Preset::Balanced));
        assert_eq!((big.memory_mb, big.view_distance, big.simulation_distance), (8192, 10, 8));
        let small = plan(&computer(4, 8), 0, Preset::Balanced);
        assert_eq!((small.memory_mb, small.view_distance, small.simulation_distance), (4096, 8, 5));
        assert!(plan(&computer(4, 8), 0, Preset::Eco).memory_mb < small.memory_mb);
        assert_eq!(plan(&computer(2, 4), 300, Preset::Max).memory_mb, 1024);
    }

    #[test]
    fn the_governor_degrades_slowly_and_recovers() {
        let mut g = Governor::new(Setting::Auto.bounds(10, 6), Setting::Auto.bounds(6, 4));
        assert_eq!(g.observe(60.0, 1000), None);
        assert_eq!(g.observe(60.0, 1030), Some((10, 5)));
        assert_eq!(g.observe(60.0, 1060), None, "cooling down");
        assert_eq!(g.observe(60.0, 1150), Some((10, 4)));
        g.observe(60.0, 1180);
        assert_eq!(g.observe(60.0, 1250), Some((8, 4)));
        for i in 0..5 {
            assert_eq!(g.observe(10.0, 1400 + i * 30), None);
        }
        assert_eq!(g.observe(10.0, 1600), Some((10, 4)));
    }

    #[test]
    fn a_pinned_distance_never_moves() {
        let pinned = Setting::Pinned { value: 10 }.bounds(10, 6);
        let mut g = Governor::new(pinned, Setting::Range { min: 5, max: 8 }.bounds(6, 4));
        g.observe(60.0, 1000);
        assert_eq!(g.observe(60.0, 1030), Some((10, 5)));
        g.observe(60.0, 1200);
        assert_eq!(g.observe(60.0, 1230), None);
    }

    #[test]
    fn memory_fits_what_is_free_and_thresholds_are_the_users() {
        let mut p = plan(&computer(8, 32), 0, Preset::Smart);
        fit_memory(&mut p, 3000);
        assert_eq!(p.memory_mb, 1536);
        fit_memory(&mut p, 64_000);
        assert_eq!(p.memory_mb, 1536);
        let mut g =
            Governor::new(Setting::Auto.bounds(10, 6), Setting::Auto.bounds(6, 4)).with_thresholds(35, 20);
        g.observe(40.0, 1000);
        assert_eq!(g.observe(40.0, 1030), Some((10, 5)));
    }

    #[test]
    fn what_the_user_decides_wins() {
        assert_eq!(Setting::Auto.resolve(8), 8);
        assert_eq!(Setting::Pinned { value: 20 }.resolve(8), 20);
        assert_eq!(Setting::Range { min: 10, max: 12 }.resolve(8), 10);
        let pc = computer(4, 8);
        assert!(!Setting::Pinned { value: 8192 }.fits(MEMORY, &pc));
        assert!(!Setting::Range { min: 12, max: 6 }.fits(VIEW, &pc));
    }
}
