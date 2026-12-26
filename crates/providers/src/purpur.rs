//! Purpur downloads service. It publishes MD5 digests only: weak on their own,
//! but they come over TLS from the same service and catch damaged downloads.

use crate::{vanilla, Install, Resolved, ServerProvider};
use anyhow::{ensure, Context, Result};
use async_trait::async_trait;
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;

const API: &str = "https://api.purpurmc.org/v2/purpur";

#[derive(Deserialize)]
struct Build {
    build: String,
    result: String,
    md5: String,
}

pub struct Purpur;

#[async_trait]
impl ServerProvider for Purpur {
    fn id(&self) -> &'static str {
        "purpur"
    }

    async fn versions(&self, http: &Http) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Project {
            versions: Vec<String>,
        }
        let project: Project = http.json(API).await?;
        let releases = vanilla::Vanilla.versions(http).await?;
        Ok(releases.into_iter().filter(|v| project.versions.contains(v)).collect())
    }

    async fn resolve(
        &self,
        http: &Http,
        version: &str,
        _loader: Option<&str>,
        _experimental: bool,
    ) -> Result<Resolved> {
        // Both end up in URLs.
        let plain =
            |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
        ensure!(plain(version), "invalid version '{version}'");
        let (_, mojang, fix) = vanilla::version(http, version).await?;
        let build: Build = http
            .json(&format!("{API}/{version}/latest"))
            .await
            .with_context(|| format!("Purpur has no builds for {version}"))?;
        ensure!(build.result == "SUCCESS" && plain(&build.build), "the latest Purpur build is broken");
        Ok(Resolved {
            version: version.to_owned(),
            java_major: mojang.java_major(),
            server: Remote {
                url: format!("{API}/{version}/{}/download", build.build),
                digest: Digest::Md5(build.md5),
                size: None,
            },
            build: Some(build.build),
            jvm_args: fix.jvm_args(),
            support_file: fix.file(),
            install: Install::Jar,
        })
    }
}
