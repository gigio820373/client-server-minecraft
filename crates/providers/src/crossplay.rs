//! The plugins that let Bedrock players join a Paper server. Each comes from
//! its publisher's download service, with the checksum that service gives.

use anyhow::{Context, Result};
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;
use std::collections::HashMap;

const GEYSER: &str = "https://download.geysermc.org/v2/projects";
// ViaVersion lets Geyser, which speaks the newest protocol, join older servers.
const VIAVERSION: &str =
    "https://api.modrinth.com/v2/project/viaversion/version?loaders=%5B%22paper%22%5D&include_changelog=false";

/// File names inside `plugins/`.
pub const FILES: [&str; 3] = ["Geyser-Spigot.jar", "floodgate-spigot.jar", "ViaVersion.jar"];

#[derive(Deserialize)]
struct GeyserBuild {
    version: String,
    build: u32,
    downloads: HashMap<String, GeyserFile>,
}

#[derive(Deserialize)]
struct GeyserFile {
    sha256: String,
}

fn geyser_remote(project: &str, latest: &GeyserBuild) -> Result<Remote> {
    let file = latest.downloads.get("spigot").context("no Spigot download")?;
    let GeyserBuild { version, build, .. } = latest;
    anyhow::ensure!(
        version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
        "invalid version '{version}'"
    );
    Ok(Remote {
        url: format!("{GEYSER}/{project}/versions/{version}/builds/{build}/downloads/spigot"),
        digest: Digest::Sha256(file.sha256.clone()),
        size: None,
    })
}

#[derive(Deserialize)]
struct ViaVersion {
    version_type: String,
    files: Vec<ViaFile>,
}

#[derive(Deserialize)]
struct ViaFile {
    url: String,
    primary: bool,
    size: u64,
    hashes: ViaHashes,
}

#[derive(Deserialize)]
struct ViaHashes {
    sha512: String,
}

/// The list is newest first.
fn via_remote(versions: Vec<ViaVersion>) -> Result<Remote> {
    let release = versions.into_iter().find(|v| v.version_type == "release").context("no release")?;
    let file = release.files.into_iter().find(|f| f.primary).context("release without a file")?;
    anyhow::ensure!(file.url.starts_with("https://cdn.modrinth.com/"), "unexpected address {}", file.url);
    Ok(Remote { url: file.url, digest: Digest::Sha512(file.hashes.sha512), size: Some(file.size) })
}

/// Latest releases, in the order of `FILES`.
pub async fn crossplay_plugins(http: &Http) -> Result<Vec<Remote>> {
    let mut found = Vec::new();
    for project in ["geyser", "floodgate"] {
        let latest: GeyserBuild = http
            .json(&format!("{GEYSER}/{project}/versions/latest/builds/latest"))
            .await
            .with_context(|| format!("looking up {project}"))?;
        found.push(geyser_remote(project, &latest)?);
    }
    found.push(via_remote(http.json(VIAVERSION).await.context("looking up ViaVersion")?)?);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_download_services() {
        let build: GeyserBuild = serde_json::from_str(
            r#"{"version":"2.13.0","build":7,"downloads":{"spigot":{"name":"x","sha256":"ab"}}}"#,
        )
        .unwrap();
        let remote = geyser_remote("geyser", &build).unwrap();
        assert!(remote.url.ends_with("/geyser/versions/2.13.0/builds/7/downloads/spigot"));
        let via = serde_json::from_str(
            r#"[{"version_type":"beta","files":[]},{"version_type":"release","files":
                [{"url":"https://cdn.modrinth.com/a.jar","primary":true,"size":3,"hashes":{"sha512":"cd"}}]}]"#,
        )
        .unwrap();
        assert_eq!(via_remote(via).unwrap().url, "https://cdn.modrinth.com/a.jar");
    }
}
