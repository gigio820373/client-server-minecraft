//! PaperMC "Fill" downloads service.

use crate::{vanilla, Install, Resolved, ServerProvider};
use anyhow::{Context, Result};
use async_trait::async_trait;
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;
use std::collections::HashMap;

const API: &str = "https://fill.papermc.io/v3/projects";

#[derive(Deserialize)]
struct Build {
    id: u32,
    channel: String,
    downloads: HashMap<String, Download>,
}

#[derive(Deserialize)]
struct Download {
    checksums: Checksums,
    size: u64,
    url: String,
}

#[derive(Deserialize)]
struct Checksums {
    sha256: String,
}

fn newest(builds: Vec<Build>, experimental: bool) -> Option<Build> {
    builds.into_iter().filter(|b| experimental || b.channel == "STABLE").max_by_key(|b| b.id)
}

/// Ids go into URLs.
fn safe(version: &str) -> bool {
    !version.is_empty() && version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Paper, or Folia: the same service, two projects.
pub struct Paper(pub &'static str);

#[async_trait]
impl ServerProvider for Paper {
    fn id(&self) -> &'static str {
        self.0
    }

    async fn versions(&self, http: &Http) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Project {
            versions: HashMap<String, Vec<String>>,
        }
        let project: Project = http.json(&format!("{API}/{}", self.0)).await?;
        // The map is unordered: take Mojang's order, which is chronological.
        let paper: Vec<String> = project.versions.into_values().flatten().collect();
        let releases = vanilla::Vanilla.versions(http).await?;
        Ok(releases.into_iter().filter(|v| paper.contains(v)).collect())
    }

    async fn resolve(
        &self,
        http: &Http,
        version: &str,
        _loader: Option<&str>,
        experimental: bool,
    ) -> Result<Resolved> {
        anyhow::ensure!(safe(version), "invalid version '{version}'");
        let (_, mojang, fix) = vanilla::version(http, version).await?;
        let builds: Vec<Build> = http
            .json(&format!("{API}/{}/versions/{version}/builds", self.0))
            .await
            .with_context(|| format!("{} has no builds for {version}", self.0))?;
        let mut build = newest(builds, experimental).with_context(|| {
            format!("{} has no stable build for {version} yet; retry accepting experimental builds", self.0)
        })?;
        let jar = build.downloads.remove("server:default").context("build without a server jar")?;
        Ok(Resolved {
            version: version.to_owned(),
            build: Some(build.id.to_string()),
            java_major: mojang.java_major(),
            server: Remote {
                url: jar.url,
                digest: Digest::Sha256(jar.checksums.sha256),
                size: Some(jar.size),
            },
            jvm_args: fix.jvm_args(),
            support_file: fix.file(),
            install: Install::Jar,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_newest_stable_build() {
        let builds = || {
            serde_json::from_str::<Vec<Build>>(
                r#"[{"id":3,"channel":"BETA","downloads":{}},
                    {"id":2,"channel":"STABLE","downloads":{}},
                    {"id":1,"channel":"STABLE","downloads":{}}]"#,
            )
            .unwrap()
        };
        assert_eq!(newest(builds(), false).unwrap().id, 2);
        assert_eq!(newest(builds(), true).unwrap().id, 3);
        assert!(!safe("../x"));
    }
}
