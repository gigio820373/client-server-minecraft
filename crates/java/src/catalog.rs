//! Eclipse Temurin first; Azul Zulu fills the gaps (e.g. Java 8 on Apple
//! Silicon). Both publish a SHA-256 for every package.

use anyhow::Result;
use cairn_platform::Arch;
use cairn_vault::{Digest, Http, Remote};
use serde::Deserialize;

pub(crate) struct Package {
    pub vendor: &'static str,
    pub file_name: String,
    pub remote: Remote,
}

pub(crate) async fn find(http: &Http, major: u16, os: &str, arch: Arch) -> Result<Option<Package>> {
    let arch = match arch {
        Arch::X86_64 => "x64",
        Arch::Aarch64 => "aarch64",
        Arch::Other => return Ok(None),
    };
    match temurin(http, major, os, arch).await {
        Ok(Some(package)) => Ok(Some(package)),
        // Temurin answering "nothing" or failing are both reasons to try Zulu.
        first => match zulu(http, major, os, arch).await {
            Ok(None) => first,
            other => other,
        },
    }
}

async fn temurin(http: &Http, major: u16, os: &str, arch: &str) -> Result<Option<Package>> {
    #[derive(Deserialize)]
    struct Asset {
        binary: Binary,
    }
    #[derive(Deserialize)]
    struct Binary {
        package: File,
    }
    #[derive(Deserialize)]
    struct File {
        name: String,
        link: String,
        checksum: String,
        size: u64,
    }
    let os = if os == "macos" { "mac" } else { os };
    let url = format!(
        "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?os={os}&architecture={arch}&image_type=jre&vendor=eclipse"
    );
    let assets: Vec<Asset> = http.json(&url).await?;
    Ok(assets.into_iter().next().map(|a| {
        let file = a.binary.package;
        Package {
            vendor: "temurin",
            file_name: file.name,
            remote: Remote { url: file.link, digest: Digest::Sha256(file.checksum), size: Some(file.size) },
        }
    }))
}

async fn zulu(http: &Http, major: u16, os: &str, arch: &str) -> Result<Option<Package>> {
    #[derive(Deserialize)]
    struct Entry {
        package_uuid: String,
    }
    #[derive(Deserialize)]
    struct Detail {
        name: String,
        download_url: String,
        sha256_hash: String,
    }
    let archive = if os == "windows" { "zip" } else { "tar.gz" };
    let base = "https://api.azul.com/metadata/v1/zulu/packages";
    let url = format!(
        "{base}/?java_version={major}&os={os}&arch={arch}&archive_type={archive}&java_package_type=jre\
         &javafx_bundled=false&crac_supported=false&latest=true&release_status=ga&availability_types=CA&page_size=1"
    );
    let entries: Vec<Entry> = http.json(&url).await?;
    let Some(entry) = entries.first() else { return Ok(None) };
    let detail: Detail = http.json(&format!("{base}/{}", entry.package_uuid)).await?;
    Ok(Some(Package {
        vendor: "zulu",
        file_name: detail.name,
        remote: Remote { url: detail.download_url, digest: Digest::Sha256(detail.sha256_hash), size: None },
    }))
}
