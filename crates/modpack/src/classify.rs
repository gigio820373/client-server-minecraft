//! Decides, with evidence, what stays on the server. Quarantine is automatic
//! only at high confidence; everything doubtful is asked.

use crate::metadata::{JarInfo, Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const BUILTIN_RULES: &str = include_str!("../../../rules/client-mods.toml");
/// Provided by the game or the loader, never a missing mod.
const PLATFORM_IDS: &[&str] =
    &["minecraft", "java", "fabricloader", "quilt_loader", "forge", "neoforge", "mixinextras"];

/// What the pack or the hosting platform says about server support.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Required,
    Optional,
    Unsupported,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Keep,
    Exclude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum Verdict {
    Keep,
    Quarantine { reason: String, confidence: Confidence },
    Ask { reason: String, suggested: Decision },
}

impl Verdict {
    /// What happens if the user says nothing.
    pub fn default_decision(&self) -> Decision {
        match self {
            Self::Keep => Decision::Keep,
            Self::Quarantine { .. } => Decision::Exclude,
            Self::Ask { suggested, .. } => *suggested,
        }
    }
}

#[derive(Deserialize)]
struct RuleFile {
    #[serde(default, rename = "mod")]
    entries: Vec<RuleEntry>,
}

#[derive(Deserialize)]
struct RuleEntry {
    ids: Vec<String>,
    side: String,
    reason: String,
}

#[derive(Default)]
pub struct Rules {
    known: HashMap<String, (bool, String)>,
    /// Choices the user made before; they win over everything.
    pub user: BTreeMap<String, Decision>,
}

impl Rules {
    pub fn builtin() -> Self {
        let file: RuleFile = toml::from_str(BUILTIN_RULES).expect("built-in rules are valid");
        let mut rules = Self::default();
        for entry in file.entries {
            for id in entry.ids {
                rules.known.insert(id, (entry.side == "client", entry.reason.clone()));
            }
        }
        rules
    }
}

/// One JAR with everything known about it.
#[derive(Debug, Clone)]
pub struct Mod {
    /// File name inside `mods/`.
    pub file: String,
    pub info: JarInfo,
    pub pack: Support,
    pub platform: Support,
    pub client_entrypoint: Option<String>,
}

fn verdict(m: &Mod, rules: &Rules) -> Verdict {
    let ids = || m.info.mods.iter().map(|d| d.id.to_ascii_lowercase());
    if let Some(choice) = ids().find_map(|id| rules.user.get(&id).copied()) {
        return match choice {
            Decision::Keep => Verdict::Keep,
            Decision::Exclude => {
                Verdict::Quarantine { reason: "scelta tua".into(), confidence: Confidence::High }
            }
        };
    }
    let high = |reason: String| Verdict::Quarantine { reason, confidence: Confidence::High };
    let ask = |reason: String, suggested| Verdict::Ask { reason, suggested };

    match ids().find_map(|id| rules.known.get(&id)) {
        Some((true, why)) => return high(format!("nota come solo client: {why}")),
        Some((false, why)) => return ask(format!("ibrida: {why}"), Decision::Keep),
        None => {}
    }
    if !m.info.mods.is_empty() && m.info.mods.iter().all(|d| d.side == Side::Client) {
        return high("la mod si dichiara solo client".into());
    }
    let unsupported = m.platform == Support::Unsupported || m.pack == Support::Unsupported;
    // "*" or "both" proves nothing: many client mods declare it anyway.
    if let Some(class) = &m.client_entrypoint {
        let reason = format!("la classe principale richiede codice client ({class})");
        return if unsupported { high(reason) } else { ask(reason, Decision::Exclude) };
    }
    if unsupported {
        let reason = "indicata come non supportata dai server".to_owned();
        return if m.info.client_structure { high(reason) } else { ask(reason, Decision::Exclude) };
    }
    if m.info.client_structure && m.platform != Support::Required {
        return ask("contiene solo codice di avvio per il client".into(), Decision::Exclude);
    }
    Verdict::Keep
}

#[derive(Debug, Default)]
pub struct Report {
    /// Same order as the input.
    pub verdicts: Vec<Verdict>,
    /// (missing id, mod that needs it)
    pub missing: Vec<(String, String)>,
}

pub fn classify_all(mods: &[Mod], rules: &Rules) -> Report {
    let mut verdicts: Vec<Verdict> = mods.iter().map(|m| verdict(m, rules)).collect();

    let provided = |m: &Mod| {
        m.info.mods.iter().map(|d| d.id.clone()).chain(m.info.provides.iter().cloned()).collect::<Vec<_>>()
    };
    // A library excluded but needed by a kept mod goes back to the user.
    // Repeat: keeping it may in turn require another one.
    loop {
        let kept: HashSet<String> = mods
            .iter()
            .zip(&verdicts)
            .filter(|(_, v)| v.default_decision() == Decision::Keep)
            .flat_map(|(m, _)| provided(m))
            .collect();
        let needed = mods.iter().zip(&verdicts).filter(|(_, v)| v.default_decision() == Decision::Keep);
        let escalation = needed
            .flat_map(|(m, _)| m.info.mods.iter())
            .flat_map(|d| d.requires.iter().map(move |r| (r, &d.id)))
            .filter(|(r, _)| !kept.contains(*r))
            .find_map(|(required, by)| {
                let index = mods.iter().position(|m| provided(m).contains(required))?;
                Some((index, by.clone()))
            });
        let Some((index, by)) = escalation else { break };
        verdicts[index] = Verdict::Ask {
            reason: format!("sembra solo client, ma la richiede '{by}'"),
            suggested: Decision::Keep,
        };
    }

    let present: HashSet<String> = mods.iter().flat_map(&provided).collect();
    let mut missing: Vec<(String, String)> = mods
        .iter()
        .zip(&verdicts)
        .filter(|(_, v)| v.default_decision() == Decision::Keep)
        .flat_map(|(m, _)| m.info.mods.iter())
        .flat_map(|d| d.requires.iter().map(move |r| (r.clone(), d.id.clone())))
        .filter(|(r, _)| !present.contains(r) && !PLATFORM_IDS.contains(&r.as_str()))
        .collect();
    missing.sort();
    missing.dedup();
    Report { verdicts, missing }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::ModDecl;

    fn m(id: &str, side: Side, requires: &[&str]) -> Mod {
        let decl = ModDecl {
            id: id.into(),
            side,
            requires: requires.iter().map(|s| (*s).to_owned()).collect(),
            ..ModDecl::default()
        };
        Mod {
            file: format!("{id}.jar"),
            info: JarInfo { mods: vec![decl], ..JarInfo::default() },
            pack: Support::Unknown,
            platform: Support::Unknown,
            client_entrypoint: None,
        }
    }

    fn kept(report: &Report) -> Vec<Decision> {
        report.verdicts.iter().map(Verdict::default_decision).collect()
    }

    #[test]
    fn rules_metadata_and_dependencies() {
        let mods = [
            m("sodium", Side::Both, &[]),
            m("lib", Side::Client, &[]),
            m("server_mod", Side::Both, &["lib", "absent", "minecraft"]),
            m("jei", Side::Unknown, &[]),
        ];
        let report = classify_all(&mods, &Rules::builtin());
        use Decision::{Exclude, Keep};
        assert_eq!(kept(&report), [Exclude, Keep, Keep, Keep]);
        assert!(matches!(report.verdicts[1], Verdict::Ask { .. }));
        assert!(matches!(report.verdicts[3], Verdict::Ask { .. }));
        assert_eq!(report.missing, [("absent".to_owned(), "server_mod".to_owned())]);
    }

    #[test]
    fn user_choice_wins_and_unknown_mods_are_never_excluded() {
        let mut rules = Rules::builtin();
        rules.user.insert("sodium".into(), Decision::Keep);
        let mut bare = m("x", Side::Unknown, &[]);
        bare.info.mods.clear();
        let report = classify_all(&[m("sodium", Side::Client, &[]), bare], &rules);
        assert_eq!(kept(&report), [Decision::Keep, Decision::Keep]);
    }

    #[test]
    fn platform_alone_asks_but_does_not_quarantine() {
        let mut mod_ = m("y", Side::Both, &[]);
        mod_.platform = Support::Unsupported;
        let report = classify_all(&[mod_], &Rules::builtin());
        assert!(matches!(report.verdicts[0], Verdict::Ask { suggested: Decision::Exclude, .. }));
    }
}
