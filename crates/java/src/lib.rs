//! Private Java runtimes, side by side. Nothing here reads or writes
//! `JAVA_HOME` or `PATH`.

mod catalog;
mod extract;

use anyhow::{bail, ensure, Context, Result};
use cairn_core::JavaRuntime;
use cairn_platform::{binary_arch, Arch, HostInfo};
use cairn_vault::{Progress, Vault};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// Java 16 is end-of-life and unpublished; 17 runs everything built for it.
pub fn effective_major(required: u16) -> u16 {
    if required == 16 {
        17
    } else {
        required
    }
}

pub fn arch_name(arch: Arch) -> &'static str {
    match arch {
        Arch::X86_64 => "x86_64",
        Arch::Aarch64 => "aarch64",
        Arch::Other => "other",
    }
}

#[derive(Debug, PartialEq)]
pub struct Probe {
    pub version: String,
    pub major: u16,
    pub arch: Arch,
    pub vendor: String,
}

fn parse_probe(output: &str) -> Result<Probe> {
    let property = |name: &str| {
        output.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == name).then(|| value.trim().to_owned())
        })
    };
    let version = property("java.version").context("java did not report its version")?;
    // "1.8.0_412" before Java 9, "21.0.3" after.
    let number = version.strip_prefix("1.").unwrap_or(&version);
    let major = number.split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default().parse()?;
    let arch = match property("os.arch").as_deref() {
        Some("amd64" | "x86_64") => Arch::X86_64,
        Some("aarch64" | "arm64") => Arch::Aarch64,
        _ => Arch::Other,
    };
    Ok(Probe { version, major, arch, vendor: property("java.vendor").unwrap_or_default() })
}

/// Runs the JVM to learn what it really is.
pub async fn probe(executable: &Path) -> Result<Probe> {
    let mut command = tokio::process::Command::new(executable);
    command.args(["-XshowSettings:properties", "-version"]).kill_on_drop(true);
    for key in ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS", "CLASSPATH"] {
        command.env_remove(key);
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .context("java did not answer")?
        .with_context(|| format!("running {}", executable.display()))?;
    ensure!(output.status.success(), "{} exited with {}", executable.display(), output.status);
    parse_probe(&String::from_utf8_lossy(&output.stderr))
}

/// Finds `bin/java` below `root` (macOS archives nest it under `Contents/Home`).
fn find_java(root: &Path, depth: u8) -> Option<PathBuf> {
    let name = if cfg!(windows) { "java.exe" } else { "java" };
    let candidate = root.join("bin").join(name);
    if candidate.is_file() {
        return Some(candidate);
    }
    if depth == 0 {
        return None;
    }
    fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .find_map(|e| find_java(&e.path(), depth - 1))
}

const STAGING: &str = ".staging-";

/// Removes what an interrupted installation left; only our own folders.
pub fn discard_leftovers(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_str().is_some_and(|name| name.starts_with(STAGING));
        if ours && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub struct Request<'a> {
    pub major: u16,
    pub host: &'a HostInfo,
    /// Windows on ARM only: consent to run an x64 JVM under emulation.
    pub allow_emulation: bool,
}

/// Downloads, verifies, probes and atomically installs a runtime below `root`.
pub async fn install(
    vault: &Vault,
    root: &Path,
    request: Request<'_>,
    progress: Progress<'_>,
) -> Result<JavaRuntime> {
    let os = request.host.os;
    let mut arch = request.host.arch;
    let mut package = catalog::find(vault.http(), request.major, os, arch).await?;
    if package.is_none() && os == "windows" && arch == Arch::Aarch64 {
        ensure!(
            request.allow_emulation,
            "no ARM64 build of Java {} exists; retry allowing x64 emulation (slower)",
            request.major
        );
        arch = Arch::X86_64;
        package = catalog::find(vault.http(), request.major, os, arch).await?;
    }
    let Some(package) = package else {
        bail!("no Java {} runtime is published for {os} {}", request.major, arch_name(arch));
    };
    let archive = vault.fetch(&package.remote, progress).await?;

    fs::create_dir_all(root)?;
    let staging = root.join(format!("{STAGING}{}-{}", std::process::id(), request.major));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    let result = unpack_and_register(archive, &staging, root, &package, request.major, arch).await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

async fn unpack_and_register(
    archive: PathBuf,
    staging: &Path,
    root: &Path,
    package: &catalog::Package,
    major: u16,
    arch: Arch,
) -> Result<JavaRuntime> {
    let (name, target) = (package.file_name.clone(), staging.to_owned());
    tokio::task::spawn_blocking(move || extract::extract(&archive, &name, &target)).await??;

    let executable = find_java(staging, 4).context("the archive contains no java executable")?;
    let found = probe(&executable).await?;
    ensure!(
        found.major == major && found.arch == arch,
        "expected Java {major} {}, got Java {} {}",
        arch_name(arch),
        found.major,
        arch_name(found.arch)
    );

    let id = format!("{}-{}-{}", package.vendor, found.version.replace(['+', ' '], "_"), arch_name(arch));
    let home = root.join(&id);
    let relative = executable.strip_prefix(staging)?.to_owned();
    if home.exists() {
        fs::remove_dir_all(&home)?;
    }
    // Antivirus scanners may briefly hold freshly written files.
    for attempt in 1.. {
        match fs::rename(staging, &home) {
            Ok(()) => break,
            Err(e) if attempt >= 20 => return Err(e).context("installing the runtime"),
            Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    }
    Ok(JavaRuntime {
        id,
        vendor: package.vendor.into(),
        major,
        version: found.version,
        arch: arch_name(arch).into(),
        executable: home.join(relative),
        managed: true,
    })
}

/// Registers a runtime the user already has. Returns a warning when it would
/// run under emulation.
pub async fn import(executable: &Path, host: &HostInfo) -> Result<(JavaRuntime, Option<String>)> {
    let executable = std::path::absolute(executable)?;
    let found = probe(&executable).await?;
    let slices = binary_arch(&executable)?;
    let native = slices.contains(&host.arch);
    let arch = if native { host.arch } else { found.arch };
    let warning = (!native).then(|| {
        let emulator = if host.os == "macos" { "Rosetta 2" } else { "x64 emulation" };
        format!("this Java is not native and would run under {emulator}: expect lower TPS")
    });
    let id = format!(
        "imported-{}-{}",
        found.version.replace(['+', ' '], "_"),
        executable.as_os_str().as_encoded_bytes().iter().fold(0u32, |h, b| h.rotate_left(5) ^ u32::from(*b))
    );
    let runtime = JavaRuntime {
        id,
        vendor: found.vendor,
        major: found.major,
        version: found.version,
        arch: arch_name(arch).into(),
        executable,
        managed: false,
    };
    Ok((runtime, warning))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_old_and_new_version_schemes() {
        let old = "    java.vendor = Azul\n    java.version = 1.8.0_412\n    os.arch = aarch64\n";
        let probe = parse_probe(old).unwrap();
        assert_eq!((probe.major, probe.arch), (8, Arch::Aarch64));
        let new = "java.version = 25.0.5\nos.arch = amd64";
        assert_eq!(parse_probe(new).unwrap().major, 25);
        assert!(parse_probe("garbage").is_err());
    }

    #[test]
    fn only_interrupted_installations_are_removed() {
        let root = std::env::temp_dir().join(format!("cairn-java-{}", std::process::id()));
        for folder in [".staging-1-21/bin", "temurin-21/bin"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        discard_leftovers(&root);
        assert!(!root.join(".staging-1-21").exists() && root.join("temurin-21/bin").exists());
        fs::remove_dir_all(&root).unwrap();
        discard_leftovers(&root);
    }

    #[test]
    fn java_16_maps_to_17() {
        assert_eq!(effective_major(16), 17);
        assert_eq!(effective_major(21), 21);
    }
}
