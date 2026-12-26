//! The official playit.gg plugin, from its GitHub releases.

use anyhow::{Context, Result};
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;

const LATEST: &str = "https://api.github.com/repos/playit-cloud/playit-minecraft-plugin/releases/latest";
pub const PLAYIT_FILE: &str = "playit-minecraft-plugin.jar";

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn pick(release: Release) -> Result<Remote> {
    let asset =
        release.assets.into_iter().find(|a| a.name == PLAYIT_FILE).context("playit plugin not found")?;
    let sha256 = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    Ok(Remote {
        url: asset.browser_download_url,
        digest: Digest::Sha256(sha256.context("the playit plugin has no checksum")?.to_owned()),
        size: None,
    })
}

pub async fn playit_plugin(http: &Http) -> Result<Remote> {
    pick(http.json(LATEST).await.context("looking up the playit plugin")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_a_checksummed_jar() {
        let release = |digest: &str| {
            serde_json::from_str::<Release>(&format!(
                r#"{{"assets":[{{"name":"{PLAYIT_FILE}","browser_download_url":"https://x/p.jar","digest":{digest}}}]}}"#
            ))
            .unwrap()
        };
        assert_eq!(pick(release("\"sha256:ab\"")).unwrap().url, "https://x/p.jar");
        assert!(pick(release("null")).is_err());
    }
}
