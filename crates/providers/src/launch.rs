//! How to start what an installer left behind.

use anyhow::{Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn find(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?.filter_map(Result::ok);
    for entry in entries {
        let path = entry.path();
        if entry.file_name() == name {
            return Some(path);
        }
        if depth > 0 && path.is_dir() {
            if let Some(found) = find(&path, name, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Arguments after the JVM options.
pub fn server_args(provider: &str, home: &Path) -> Result<Vec<String>> {
    let jar = |name: &str| vec!["-jar".to_owned(), name.to_owned()];
    let exists = |name: &str| home.join(name).is_file();
    let mut args = match provider {
        "fabric" if exists("fabric-server-launch.jar") => jar("fabric-server-launch.jar"),
        "quilt" if exists("quilt-server-launch.jar") => jar("quilt-server-launch.jar"),
        "forge" | "neoforge" => {
            // Argument files differ per OS and live deep under `libraries`.
            let name = if cfg!(windows) { "win_args.txt" } else { "unix_args.txt" };
            match find(&home.join("libraries"), name, 6) {
                Some(path) => {
                    let relative = path.strip_prefix(home)?.to_string_lossy().replace('\\', "/");
                    vec![format!("@{relative}")]
                }
                None => {
                    let shim = fs::read_dir(home)?
                        .filter_map(Result::ok)
                        .filter_map(|e| e.file_name().into_string().ok())
                        .find(|n| n.starts_with("forge-") && n.ends_with(".jar") && !n.contains("installer"))
                        .context("the installer left no way to start the server")?;
                    jar(&shim)
                }
            }
        }
        "vanilla" | "paper" | "purpur" | "folia" => jar("server.jar"),
        other => anyhow::bail!("the {other} installer did not produce a launcher"),
    };
    args.push("nogui".into());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_jar_servers_start_from_server_jar() {
        for id in ["vanilla", "paper", "purpur", "folia"] {
            assert_eq!(
                server_args(id, Path::new("missing")).unwrap(),
                ["-jar", "server.jar", "nogui"],
                "{id}"
            );
        }
    }
}
