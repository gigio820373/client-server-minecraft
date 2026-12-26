//! Every path that comes from a pack goes through here.

use anyhow::{bail, ensure, Result};
use std::path::PathBuf;

const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9",
    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Turns an archive or manifest path into a relative one that stays inside the
/// instance, on Windows as well as macOS.
pub fn safe_relative(path: &str) -> Result<PathBuf> {
    let mut out = PathBuf::new();
    ensure!(!path.starts_with(['/', '\\']), "absolute path in the pack: {path}");
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => bail!("path leaves the instance: {path}"),
            _ => {}
        }
        ensure!(
            !part.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)),
            "forbidden character in path: {path}"
        );
        ensure!(!part.ends_with(['.', ' ']), "path ending in dot or space: {path}");
        let stem = part.split('.').next().unwrap_or_default().to_ascii_lowercase();
        ensure!(!RESERVED.contains(&stem.as_str()), "reserved Windows name: {path}");
        out.push(part);
    }
    ensure!(!out.as_os_str().is_empty(), "empty path in the pack");
    Ok(out)
}

/// Whether a pack may place this file. Launchers, libraries, scripts and the
/// EULA are Cairn's business: a pack must never replace what gets executed.
pub fn allowed_override(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    let script = [".sh", ".bat", ".cmd", ".ps1", ".exe", ".command"].iter().any(|e| lower.ends_with(e));
    let stray_jar = lower.ends_with(".jar") && !lower.starts_with("mods/");
    let owned = lower.starts_with("libraries/")
        || lower.starts_with("versions/")
        || lower.starts_with(".cairn/")
        || matches!(lower.as_str(), "eula.txt" | "user_jvm_args.txt" | "share.json");
    !(script || stray_jar || owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_paths_are_rejected() {
        for bad in
            ["../x", "a/../../x", "/etc/passwd", "\\\\host\\share", "C:\\x", "a/CON.txt", "a/b.", "a|b"]
        {
            assert!(safe_relative(bad).is_err(), "{bad}");
        }
        assert_eq!(safe_relative("config/./mod è.toml").unwrap(), PathBuf::from("config").join("mod è.toml"));
    }

    #[test]
    fn packs_cannot_replace_executables() {
        assert!(allowed_override("config/a.toml") && allowed_override("mods/extra.jar"));
        for bad in ["server.jar", "libraries/a/b.txt", "start.sh", "eula.txt", "fabric-server-launch.jar"] {
            assert!(!allowed_override(bad), "{bad}");
        }
    }
}
