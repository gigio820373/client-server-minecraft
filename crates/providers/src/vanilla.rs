//! Mojang's version manifest: the authority for versions and Java majors.

use crate::{Install, Resolved, ServerProvider};
use anyhow::{ensure, Context, Result};
use async_trait::async_trait;
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;

const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
/// Release date of 1.18.1, the first version with a fixed Log4j (Log4Shell).
const LOG4J_FIXED: &str = "2021-12-10";

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    url: String,
    sha1: String,
    release_time: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Version {
    java_version: Option<Java>,
    downloads: Downloads,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Java {
    major_version: u16,
}

#[derive(Deserialize)]
struct Downloads {
    server: Option<Download>,
}

#[derive(Deserialize)]
struct Download {
    url: String,
    sha1: String,
    size: u64,
}

/// What Mojang asks server owners to add against Log4Shell (CVE-2021-44228).
/// https://www.minecraft.net/en-us/article/important-message--security-vulnerability-java-edition
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Log4j {
    Fixed,
    /// 1.17 up to 1.18.
    NoLookups,
    /// 1.8 up to 1.16.5: a replacement configuration, addressed by its SHA-1.
    Config(&'static str, &'static str),
}

const CONFIG_112: &str = "02937d122c86ce73319ef9975b58896fc1b491d1";
const CONFIG_17: &str = "4bb89a97a66f350bc9f73b3ca8509632682aea2e";

/// Refuses versions that cannot be run safely.
pub(crate) fn log4j(id: &str, kind: &str, release_time: &str) -> Result<Log4j> {
    if release_time >= LOG4J_FIXED {
        return Ok(Log4j::Fixed);
    }
    let mut parts = id.split('.').map(|p| p.parse::<u32>().ok());
    let minor = match (parts.next(), parts.next()) {
        (Some(Some(1)), Some(Some(minor))) if kind == "release" => minor,
        _ => anyhow::bail!("Minecraft {id} is open to Log4Shell and has no known fix"),
    };
    Ok(match minor {
        17.. => Log4j::NoLookups,
        12..=16 => Log4j::Config("log4j2_112-116.xml", CONFIG_112),
        8..=11 => Log4j::Config("log4j2_17-111.xml", CONFIG_17),
        _ => anyhow::bail!("Minecraft {id} is older than 1.8, which Cairn does not run"),
    })
}

impl Log4j {
    pub(crate) fn jvm_args(self) -> Vec<String> {
        match self {
            Self::Fixed => Vec::new(),
            Self::NoLookups => vec!["-Dlog4j2.formatMsgNoLookups=true".into()],
            Self::Config(name, _) => vec![format!("-Dlog4j.configurationFile={name}")],
        }
    }

    pub(crate) fn file(self) -> Option<(String, Remote)> {
        let Self::Config(name, sha1) = self else { return None };
        let url = format!("https://launcher.mojang.com/v1/objects/{sha1}/{name}");
        Some((name.into(), Remote { url, digest: Digest::Sha1(sha1.into()), size: None }))
    }
}

async fn manifest(http: &Http) -> Result<Vec<Entry>> {
    Ok(http.json::<Manifest>(MANIFEST).await?.versions)
}

/// The per-version document, checked against the digest in the manifest.
pub(crate) async fn version(http: &Http, id: &str) -> Result<(Entry, Version, Log4j)> {
    let entry = manifest(http)
        .await?
        .into_iter()
        .find(|v| v.id == id)
        .with_context(|| format!("Minecraft {id} does not exist"))?;
    let fix = log4j(&entry.id, &entry.kind, &entry.release_time)?;
    let body = http.bytes(&entry.url).await?;
    let digest = Digest::Sha1(entry.sha1.clone());
    ensure!(sha1_of(&body) == entry.sha1, "metadata of Minecraft {id} failed verification ({digest:?})");
    let version = serde_json::from_slice(&body)?;
    Ok((entry, version, fix))
}

fn sha1_of(bytes: &[u8]) -> String {
    use sha1::{Digest as _, Sha1};
    Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Version {
    /// Very old documents omit `javaVersion`: they target Java 8.
    pub(crate) fn java_major(&self) -> u16 {
        self.java_version.as_ref().map_or(8, |j| j.major_version)
    }
}

pub struct Vanilla;

#[async_trait]
impl ServerProvider for Vanilla {
    fn id(&self) -> &'static str {
        "vanilla"
    }

    async fn versions(&self, http: &Http) -> Result<Vec<String>> {
        Ok(manifest(http)
            .await?
            .into_iter()
            .filter(|v| v.kind == "release" && log4j(&v.id, &v.kind, &v.release_time).is_ok())
            .map(|v| v.id)
            .collect())
    }

    async fn resolve(
        &self,
        http: &Http,
        id: &str,
        _loader: Option<&str>,
        _experimental: bool,
    ) -> Result<Resolved> {
        let (entry, version, fix) = version(http, id).await?;
        let java_major = version.java_major();
        let server = version.downloads.server.with_context(|| format!("Minecraft {id} has no server"))?;
        Ok(Resolved {
            version: entry.id,
            build: None,
            java_major,
            server: Remote { url: server.url, digest: Digest::Sha1(server.sha1), size: Some(server.size) },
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
    fn reads_java_major_with_a_default() {
        let new: Version =
            serde_json::from_str(r#"{"javaVersion":{"majorVersion":25},"downloads":{}}"#).unwrap();
        let old: Version = serde_json::from_str(r#"{"downloads":{}}"#).unwrap();
        assert_eq!((new.java_major(), old.java_major()), (25, 8));
    }

    #[test]
    fn every_old_release_gets_its_log4shell_fix() {
        let fix = |id: &str| log4j(id, "release", "2020-01-01T00:00:00+00:00");
        assert_eq!(fix("1.18").unwrap(), Log4j::NoLookups);
        assert_eq!(fix("1.17.1").unwrap(), Log4j::NoLookups);
        for id in ["1.12", "1.16.5"] {
            assert!(matches!(fix(id).unwrap(), Log4j::Config("log4j2_112-116.xml", _)));
        }
        for id in ["1.8", "1.11.2"] {
            assert!(matches!(fix(id).unwrap(), Log4j::Config("log4j2_17-111.xml", _)));
        }
        assert!(fix("1.7.10").is_err() && fix("20w14a").is_err());
        assert_eq!(log4j("1.18.1", "release", "2021-12-10T08:23:00+00:00").unwrap(), Log4j::Fixed);
    }
}
