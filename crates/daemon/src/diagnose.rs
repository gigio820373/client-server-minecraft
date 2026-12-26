//! Explains a failed run from the console, using TOML rules.

use serde::{Deserialize, Serialize};
use std::path::Path;

const BUILTIN_RULES: &str = include_str!("../../../rules/diagnostics.toml");
const RULES_FILE: &str = "diagnostics.toml";
/// The end of a long log is where the reason is.
const TAIL: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    id: String,
    title: String,
    advice: String,
    any: Vec<String>,
    #[serde(default)]
    fix: Option<String>,
}

#[derive(Deserialize)]
struct RuleFile {
    #[serde(default)]
    rule: Vec<Rule>,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    id: String,
    title: String,
    advice: String,
    fix: Option<String>,
    /// The first console line that matched.
    line: String,
}

/// Built-in rules plus the user's own; a damaged user file is reported and skipped.
pub fn rules(data: &Path) -> Vec<Rule> {
    let mut rules = toml::from_str::<RuleFile>(BUILTIN_RULES).expect("built-in rules are valid").rule;
    if let Ok(text) = std::fs::read_to_string(data.join(RULES_FILE)) {
        match toml::from_str::<RuleFile>(&text) {
            Ok(file) => rules.extend(file.rule),
            Err(e) => eprintln!("{RULES_FILE} ignored: {e}"),
        }
    }
    rules
}

/// Players can type anything: chat lines never count.
fn is_chat(line: &str) -> bool {
    crate::metrics::split_line(line).is_some_and(|(_, text)| {
        let text = text.strip_prefix("[Not Secure] ").unwrap_or(text);
        text.starts_with('<') || text.starts_with("[Server]") || text.starts_with("* ")
    })
}

pub fn analyse(rules: &[Rule], log: &str) -> Vec<Finding> {
    rules
        .iter()
        .filter_map(|rule| {
            let line = log
                .lines()
                .find(|l| !is_chat(l) && rule.any.iter().any(|n| !n.is_empty() && l.contains(n.as_str())))?;
            Some(Finding {
                id: rule.id.clone(),
                title: rule.title.clone(),
                advice: rule.advice.clone(),
                fix: rule.fix.clone(),
                line: line.chars().take(400).collect(),
            })
        })
        .collect()
}

/// The end of the console, reaching into the part before a split if it is short.
pub fn read_tail(path: &Path) -> std::io::Result<String> {
    let tail = tail_of(path)?;
    if tail.len() as u64 >= TAIL {
        return Ok(tail);
    }
    Ok(tail_of(&cairn_platform::previous_log(path))? + &tail)
}

fn tail_of(path: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(log: &str) -> Vec<String> {
        analyse(&rules(Path::new("/nonexistent")), log).into_iter().map(|f| f.id).collect()
    }

    #[test]
    fn finds_known_failures() {
        assert_eq!(ids("[12:00:00] [Server thread/WARN]: **** FAILED TO BIND TO PORT!"), ["port"]);
        assert_eq!(ids("java.lang.OutOfMemoryError: Java heap space"), ["memory"]);
        assert!(ids("[12:00:00] [Server thread/INFO]: Done (3.2s)!").is_empty());
    }

    #[test]
    fn chat_cannot_fake_a_problem() {
        assert!(ids("[12:00:00] [Server thread/INFO]: <a> java.lang.OutOfMemoryError").is_empty());
        assert!(ids("[12:00:00 INFO]: [Not Secure] <a> FAILED TO BIND TO PORT").is_empty());
    }
}
