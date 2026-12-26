//! What a running server is using, sampled by the daemon and kept in memory.

use cairn_adaptive_tuner::Governor;
use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// Five minutes at one sample every two seconds.
const KEPT: usize = 150;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub at: u64,
    /// Share of the whole computer, 0 to 100.
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

/// Milliseconds per tick; 50 is the most a server can spend and keep up.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tick {
    pub p50: f32,
    pub p95: f32,
    pub p99: f32,
}

/// How often a measured server is asked; each answer shows in its console.
const TICK_EVERY: u64 = 60;

/// `/tick query` arrived in 1.20.3.
pub fn has_tick_query(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    match (parts.next(), parts.next(), parts.next()) {
        (Some(1), Some(minor), patch) => minor > 20 || (minor == 20 && patch.unwrap_or(0) >= 3),
        (Some(major), _, _) => major >= 26,
        _ => false,
    }
}

/// Splits a console line into its prefix and what was said. Paper 26 puts
/// "System chat: " before the game's own messages; player chat starts with a
/// name in angle brackets either way.
pub(crate) fn split_line(line: &str) -> Option<(&str, &str)> {
    let (prefix, text) = line.split_once("]: ")?;
    Some((prefix, text.strip_prefix("System chat: ").unwrap_or(text)))
}

/// "Average time per tick: 3.2ms", with or without a log prefix.
fn parse_average(line: &str) -> Option<f32> {
    let text = match split_line(line) {
        Some((prefix, text)) if prefix.ends_with("INFO") => text,
        Some(_) => return None,
        None => line,
    };
    let rest = text.strip_prefix("Average time per tick:")?.trim_start();
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || ".,".contains(*c)).collect();
    number.trim_end_matches([',', '.']).replace(',', ".").parse().ok()
}

/// The percentiles line, which may be a continuation without a log prefix.
/// Chat cannot produce it: its text always starts with the player's name.
fn parse_tick(line: &str) -> Option<Tick> {
    let text = match split_line(line) {
        Some((prefix, text)) if prefix.ends_with("INFO") => text,
        Some(_) => return None,
        None => line,
    };
    if !text.starts_with("Percentiles") {
        return None;
    }
    let read = |name: &str| {
        let rest = text.split_once(name)?.1.trim_start_matches([':', ' ']);
        let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || ".,".contains(*c)).collect();
        number.trim_end_matches([',', '.']).replace(',', ".").parse().ok()
    };
    Some(Tick { p50: read("P50")?, p95: read("P95")?, p99: read("P99")? })
}

#[derive(Default)]
pub struct Series {
    /// True once the server said it finished starting.
    ready: bool,
    asked_at: u64,
    pub tick: Option<Tick>,
    /// Counts answers, so that each one is judged once.
    pub ticks_read: u64,
    /// True once the bridge plugin said it is loaded.
    pub bridge: bool,
    pub governor: Option<Governor>,
    /// Chunky is making the world ahead; `chunky_held` when we paused it.
    pub chunky: bool,
    pub chunky_held: bool,
    /// Average time of a tick from the latest answer.
    pub average: Option<f32>,
    pub(crate) run: Option<crate::optimize::Run>,
    pid: u32,
    pub samples: VecDeque<Sample>,
    pub players: BTreeSet<String>,
    pub log_offset: u64,
}

impl Series {
    /// A new process means a new run: history and players start again.
    pub fn follow(&mut self, pid: u32) {
        if self.pid != pid {
            *self = Self { pid, ..Self::default() };
        }
    }

    /// Also remembers that it said yes, so the next answer waits its turn.
    pub fn due_for_tick_query(&mut self, now: u64) -> bool {
        // The governor needs to notice trouble sooner.
        let every = if self.run.is_some() {
            5
        } else if self.bridge {
            TICK_EVERY / 2
        } else {
            TICK_EVERY
        };
        let due = self.ready && now >= self.asked_at + every;
        if due {
            self.asked_at = now;
        }
        due
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn push(&mut self, sample: Sample) {
        let players = self.players.len();
        if let Some(run) = &mut self.run {
            run.cpu.push(sample.cpu_percent);
            run.memory = run.memory.max(sample.memory_bytes);
            run.players = run.players.max(players);
        }
        if self.samples.len() == KEPT {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Reads join and leave messages; chat lines cannot imitate them.
    pub fn read_console(&mut self, lines: &[String]) {
        for line in lines {
            if let Some(average) = parse_average(line) {
                self.average = Some(average);
            }
            if let Some(tick) = parse_tick(line) {
                self.tick = Some(tick);
                self.ticks_read += 1;
                if let Some(run) = &mut self.run {
                    run.ticks.push((self.average, tick.p95));
                }
            }
            let Some((prefix, text)) = split_line(line) else { continue };
            if !prefix.ends_with("INFO") {
                continue;
            }
            if text == "[CairnBridge] ready" {
                self.bridge = true;
            }
            if let Some(said) = text.strip_prefix("[Chunky] ") {
                if said.starts_with("Task running")
                    || said.starts_with("Task started")
                    || said.starts_with("Task continuing")
                {
                    self.chunky = true;
                } else if said.starts_with("Task finished") || said.starts_with("Task cancelled") {
                    (self.chunky, self.chunky_held) = (false, false);
                } else if said.starts_with("Task stopped") || said.starts_with("Task paused") {
                    self.chunky = false;
                }
            }
            if text.starts_with("Done (") {
                self.ready = true;
            }
            if let Some(name) = text.strip_suffix(" joined the game").filter(|n| is_name(n)) {
                self.players.insert(name.to_owned());
            } else if let Some(name) = text.strip_suffix(" left the game") {
                self.players.remove(name);
            }
        }
    }
}

/// One word, which also covers Bedrock names with a leading dot.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 17
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b))
}

pub struct Probe {
    system: System,
    cores: f32,
}

impl Default for Probe {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self { system: System::new(), cores: cores as f32 }
    }
}

impl Probe {
    /// CPU is the average since the previous call for the same process.
    pub fn sample(&mut self, pids: &[u32], at: u64) -> Vec<(u32, Sample)> {
        let wanted: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&wanted),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        wanted
            .iter()
            .filter_map(|pid| {
                let process = self.system.process(*pid)?;
                let sample = Sample {
                    at,
                    cpu_percent: (process.cpu_usage() / self.cores).clamp(0.0, 100.0),
                    memory_bytes: process.memory(),
                };
                Some((pid.as_u32(), sample))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_who_is_online() {
        let mut series = Series::default();
        let line = |t: &str| format!("[10:00:00] [Server thread/INFO]: {t}");
        series.read_console(&[
            line("Anna joined the game"),
            line("Bob joined the game"),
            line("<Anna> Carl joined the game"),
            line("Bob left the game"),
        ]);
        assert_eq!(series.players.iter().collect::<Vec<_>>(), ["Anna"]);
        series.follow(7);
        assert!(series.players.is_empty());
    }

    #[test]
    fn reads_tick_times_but_not_from_chat() {
        let answer = "Percentiles: P50: 3.1ms P95: 7.4ms P99: 12.0ms, sample: 100";
        let expected = Some(Tick { p50: 3.1, p95: 7.4, p99: 12.0 });
        assert_eq!(parse_tick(answer), expected);
        assert_eq!(parse_tick(&format!("[10:00:00] [Server thread/INFO]: {answer}")), expected);
        assert_eq!(parse_tick(&format!("[10:00:00] [Server thread/INFO]: <Anna> {answer}")), None);
        assert_eq!(parse_average("[10:00:00] [Server thread/INFO]: Average time per tick: 3.2ms"), Some(3.2));
        assert_eq!(parse_average("[10:00:00] [Server thread/INFO]: <Anna> Average time per tick: 3ms"), None);
        assert!(has_tick_query("1.20.3") && has_tick_query("1.21") && has_tick_query("26.3"));
        assert!(!has_tick_query("1.20.2") && !has_tick_query("1.8.9"));
    }

    #[test]
    fn samples_a_real_process() {
        let samples = Probe::default().sample(&[std::process::id()], 1);
        assert!(samples.len() == 1 && samples[0].1.memory_bytes > 0);
    }
}

#[cfg(test)]
mod paper_26 {
    use super::*;

    #[test]
    fn system_chat_prefix_is_ignored() {
        let (_, text) = split_line("[01:42:57 INFO]: System chat: Saved the game").unwrap();
        assert_eq!(text, "Saved the game");
        assert!(parse_tick("[01:42:18 INFO]: System chat: Percentiles: P50: 0.4ms P95: 0.5ms P99: 1.1ms.")
            .is_some());
        let (_, chat) = split_line("[01:00:00 INFO]: <a> System chat: Saved the game").unwrap();
        assert_ne!(chat, "Saved the game");
    }
}
