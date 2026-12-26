//! Fabric, Quilt, Forge and NeoForge: all ship an official installer with a
//! published SHA-1, which we verify and then run with our own Java.

use crate::{vanilla, Install, Resolved, ServerProvider};
use anyhow::{bail, ensure, Context, Result};
use async_trait::async_trait;
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;

const FABRIC_META: &str = "https://meta.fabricmc.net/v2/versions";
const FABRIC_MAVEN: &str = "https://maven.fabricmc.net/net/fabricmc/fabric-installer";
const QUILT_META: &str = "https://meta.quiltmc.org/v3/versions";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const FORGE_PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEO_VERSIONS: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const NEO_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";

/// Versions end up in URLs and command lines.
fn safe(version: &str) -> Result<&str> {
    let ok = !version.is_empty()
        && !version.starts_with('-')
        && version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+_".contains(c));
    ensure!(ok, "invalid version '{version}'");
    Ok(version)
}

fn is_prerelease(version: &str) -> bool {
    ["beta", "alpha", "rc", "pre"].iter().any(|tag| version.contains(tag))
}

/// Numeric comparison of dotted versions; other parts are ignored.
fn key(version: &str) -> Vec<u64> {
    version.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect()
}

/// Newest stable version, falling back to pre-releases when there is none.
fn newest(versions: &[String]) -> Option<&String> {
    versions
        .iter()
        .filter(|v| !is_prerelease(v))
        .max_by_key(|v| key(v))
        .or_else(|| versions.iter().max_by_key(|v| key(v)))
}

/// Maven publishes `<file>.sha1` next to every artifact.
async fn maven_artifact(http: &Http, url: String) -> Result<Remote> {
    let body = http.bytes(&format!("{url}.sha1")).await?;
    let digest = String::from_utf8_lossy(&body).split_whitespace().next().unwrap_or_default().to_owned();
    Ok(Remote { url, digest: Digest::Sha1(digest), size: None })
}

/// NeoForge numbers follow the game: 21.1.x is for 1.21.1, 26.3.0.x for 26.3.
fn neoforge_prefix(minecraft: &str) -> String {
    let parts: Vec<&str> = minecraft.split('.').collect();
    match parts[..] {
        ["1", minor] => format!("{minor}.0."),
        ["1", minor, patch] => format!("{minor}.{patch}."),
        [year, drop] => format!("{year}.{drop}.0."),
        _ => format!("{minecraft}."),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl Loader {
    /// Versions of this loader for a game version, unordered.
    async fn loader_versions(self, http: &Http, minecraft: &str) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Entry {
            loader: Version,
        }
        #[derive(Deserialize)]
        struct Version {
            version: String,
        }
        #[derive(Deserialize)]
        struct Maven {
            versions: Vec<String>,
        }
        safe(minecraft)?;
        Ok(match self {
            Self::Fabric | Self::Quilt => {
                let base = if self == Self::Fabric { FABRIC_META } else { QUILT_META };
                let list: Vec<Entry> = http.json(&format!("{base}/loader/{minecraft}")).await?;
                list.into_iter().map(|e| e.loader.version).collect()
            }
            Self::Forge => {
                let body = http.bytes(&format!("{FORGE_MAVEN}/maven-metadata.xml")).await?;
                let prefix = format!("<version>{minecraft}-");
                String::from_utf8_lossy(&body)
                    .split(&prefix)
                    .skip(1)
                    .filter_map(|rest| rest.split_once("</version>").map(|(v, _)| v.to_owned()))
                    .collect()
            }
            Self::NeoForge => {
                let prefix = neoforge_prefix(minecraft);
                let all: Maven = http.json(NEO_VERSIONS).await?;
                all.versions.into_iter().filter(|v| v.starts_with(&prefix)).collect()
            }
        })
    }

    /// The loader's own recommendation when it has one.
    async fn default_version(self, http: &Http, minecraft: &str) -> Result<String> {
        if self == Self::Forge {
            #[derive(Deserialize)]
            struct Promos {
                promos: std::collections::HashMap<String, String>,
            }
            let mut promos: Promos = http.json(FORGE_PROMOS).await?;
            let found = promos
                .promos
                .remove(&format!("{minecraft}-recommended"))
                .or_else(|| promos.promos.remove(&format!("{minecraft}-latest")));
            if let Some(version) = found {
                return Ok(version);
            }
        }
        let versions = self.loader_versions(http, minecraft).await?;
        // Fabric lists newest first and marks no version as pre-release by name.
        let chosen = if self == Self::Fabric { versions.first() } else { newest(&versions) };
        chosen.cloned().with_context(|| format!("{} does not support Minecraft {minecraft}", self.id()))
    }

    async fn installer(self, http: &Http, minecraft: &str, loader: &str) -> Result<(Remote, Vec<String>)> {
        #[derive(Deserialize)]
        struct Installer {
            url: String,
            version: String,
            #[serde(default)]
            stable: bool,
        }
        let strings = |args: &[&str]| args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        Ok(match self {
            Self::Fabric => {
                let list: Vec<Installer> = http.json(&format!("{FABRIC_META}/installer")).await?;
                let installer = list.iter().find(|i| i.stable).context("no stable Fabric installer")?;
                let version = safe(&installer.version)?;
                let url = format!("{FABRIC_MAVEN}/{version}/fabric-installer-{version}.jar");
                let args =
                    ["server", "-mcversion", minecraft, "-loader", loader, "-downloadMinecraft", "-dir", "."];
                (maven_artifact(http, url).await?, strings(&args))
            }
            Self::Quilt => {
                let list: Vec<Installer> = http.json(&format!("{QUILT_META}/installer")).await?;
                let installer = list.into_iter().next().context("no Quilt installer")?;
                let args = ["install", "server", minecraft, loader, "--download-server", "--install-dir=."];
                (maven_artifact(http, installer.url).await?, strings(&args))
            }
            Self::Forge => {
                let full = format!("{minecraft}-{loader}");
                let url = |v: &str| format!("{FORGE_MAVEN}/{v}/forge-{v}-installer.jar");
                // Some old builds repeat the game version at the end.
                let installer = match maven_artifact(http, url(&full)).await {
                    Ok(found) => found,
                    Err(_) => maven_artifact(http, url(&format!("{full}-{minecraft}"))).await?,
                };
                (installer, strings(&["--installServer", "."]))
            }
            Self::NeoForge => {
                let url = format!("{NEO_MAVEN}/{loader}/neoforge-{loader}-installer.jar");
                (maven_artifact(http, url).await?, strings(&["--installServer", "."]))
            }
        })
    }
}

#[async_trait]
impl ServerProvider for Loader {
    fn id(&self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
        }
    }

    /// Mojang releases; whether the loader supports one is checked on resolve.
    async fn versions(&self, http: &Http) -> Result<Vec<String>> {
        vanilla::Vanilla.versions(http).await
    }

    async fn resolve(
        &self,
        http: &Http,
        version: &str,
        loader: Option<&str>,
        _experimental: bool,
    ) -> Result<Resolved> {
        safe(version)?;
        let (_, mojang, fix) = vanilla::version(http, version).await?;
        let loader = match loader {
            Some(v) => safe(v)?.to_owned(),
            None => self.default_version(http, version).await?,
        };
        if *self == Self::NeoForge && !loader.starts_with(&neoforge_prefix(version)) {
            bail!("NeoForge {loader} is not for Minecraft {version}");
        }
        let (server, args) = self
            .installer(http, version, safe(&loader)?)
            .await
            .with_context(|| format!("{} {loader} for Minecraft {version} was not found", self.id()))?;
        Ok(Resolved {
            version: version.to_owned(),
            build: Some(loader),
            java_major: mojang.java_major(),
            server,
            jvm_args: fix.jvm_args(),
            support_file: fix.file(),
            install: Install::Installer(args),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_rules() {
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.3"), "26.3.0.");
        assert_eq!(neoforge_prefix("26.4.1"), "26.4.1.");
        let list = ["0.9.0", "0.24.0", "0.30.0-beta.1"].map(str::to_owned);
        assert_eq!(newest(&list).unwrap(), "0.24.0");
        assert!(safe("1.0; rm").is_err() && safe("-x").is_err());
    }
}
