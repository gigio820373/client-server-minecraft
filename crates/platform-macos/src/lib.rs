#![cfg(target_os = "macos")]

mod ipc;
mod process;

use async_trait::async_trait;
use cairn_platform::*;
use std::{
    ffi::CString,
    fs, io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

pub struct MacosAdapter;

#[async_trait]
impl PlatformAdapter for MacosAdapter {
    fn cpu_cores(&self) -> Option<(u32, u32)> {
        // Apple Silicon has up to three performance levels, fastest first.
        let levels: Vec<_> =
            (0..3).map_while(|level| Some((level_name(level), level_cores(level)?))).collect();
        split_cores(&levels)
    }

    fn on_battery(&self) -> Option<bool> {
        let output = std::process::Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().ok()?;
        power_source(&String::from_utf8_lossy(&output.stdout))
    }

    fn memory_pressure(&self) -> Option<&'static str> {
        // The levels the system itself uses: 1 normal, 2 warning, 4 critical.
        match sysctl_u64(c"kern.memorystatus_vm_pressure_level").ok()? {
            1 => Some("normal"),
            2 => Some("warning"),
            4 => Some("critical"),
            _ => None,
        }
    }

    fn dirs(&self) -> io::Result<AppDirs> {
        AppDirs::resolve(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Library/Application Support/Cairn"))
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
        })
    }

    fn host_info(&self) -> io::Result<HostInfo> {
        let total_ram_bytes = sysctl_u64(c"hw.memsize")?;
        // 1 on Apple Silicon even for a process translated by Rosetta.
        let arch = match sysctl_u64(c"hw.optional.arm64") {
            Ok(1) => Arch::Aarch64,
            _ => Arch::X86_64,
        };
        Ok(HostInfo { os: "macos", arch, total_ram_bytes })
    }

    fn create_private_dir(&self, dir: &Path) -> io::Result<()> {
        private_dir(dir)
    }

    fn write_private(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let tmp = path.with_extension("tmp");
        let _ = fs::remove_file(&tmp);
        fs::File::options().write(true).create_new(true).mode(0o600).open(&tmp)?.write_all(contents)?;
        fs::rename(&tmp, path)
    }

    fn link_immutable(&self, src: &Path, dst: &Path) -> io::Result<LinkKind> {
        let from = CString::new(src.as_os_str().as_bytes())?;
        let to = CString::new(dst.as_os_str().as_bytes())?;
        // SAFETY: both strings are NUL-terminated and outlive the call.
        if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } == 0 {
            return Ok(LinkKind::Clone);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOTSUP | libc::EXDEV) => fs::copy(src, dst).map(|_| LinkKind::Copy),
            _ => Err(error),
        }
    }

    fn endpoint(&self, dirs: &AppDirs, name: &str) -> io::Result<String> {
        // Socket paths are limited to 104 bytes: "Application Support" is too long.
        let uid = unsafe { libc::getuid() };
        let dir = PathBuf::from(format!("/tmp/cairn-{uid}"));
        private_dir(&dir)?;
        Ok(format!("{}/{}-{name}.sock", dir.display(), dirs.fingerprint()))
    }

    fn listen(&self, endpoint: &str) -> io::Result<Box<dyn IpcListener>> {
        Ok(Box::new(ipc::SocketListener::bind(endpoint)?))
    }

    async fn connect(&self, endpoint: &str) -> io::Result<Box<dyn IpcStream>> {
        ipc::connect(endpoint).await
    }

    fn guard_self(&self) -> io::Result<()> {
        // macOS has no kill-on-close jobs; the daemon uses `kill_orphan`.
        Ok(())
    }

    fn spawn_supervised(&self, spec: &ProcessSpec) -> io::Result<Box<dyn ProcessHandle>> {
        process::spawn_supervised(spec)
    }

    fn spawn_detached(&self, program: &Path, args: &[&str], log: &Path) -> io::Result<()> {
        process::spawn_detached(program, args, log)
    }

    fn kill_orphan(&self, identity: ProcessIdentity) -> io::Result<bool> {
        process::kill_orphan(identity)
    }
}

/// Reads the first line of `pmset -g batt`.
fn power_source(text: &str) -> Option<bool> {
    let first = text.lines().next()?;
    if first.contains("'Battery Power'") {
        Some(true)
    } else if first.contains("'AC Power'") {
        Some(false)
    } else {
        None
    }
}

/// Creates `dir` with mode 0700 and refuses one owned by another user.
fn private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != unsafe { libc::getuid() } {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not a directory owned by this user", dir.display()),
        ));
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

fn sysctl_u64(name: &std::ffi::CStr) -> io::Result<u64> {
    let mut value = 0u64;
    let mut size = std::mem::size_of::<u64>();
    // SAFETY: 32-bit values only fill the low half of the little-endian u64.
    let status = unsafe {
        libc::sysctlbyname(name.as_ptr(), (&mut value as *mut u64).cast(), &mut size, std::ptr::null_mut(), 0)
    };
    if status == 0 {
        Ok(value)
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Physical cores of one performance level; level 0 is the fastest.
fn level_cores(level: u32) -> Option<u32> {
    let name = CString::new(format!("hw.perflevel{level}.physicalcpu")).ok()?;
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>();
    // SAFETY: `value` is `size` bytes long and nothing is written to sysctl.
    let result = unsafe {
        libc::sysctlbyname(name.as_ptr(), (&raw mut value).cast(), &mut size, std::ptr::null_mut(), 0)
    };
    (result == 0).then_some(value)
}

fn level_name(level: u32) -> Option<String> {
    let name = CString::new(format!("hw.perflevel{level}.name")).ok()?;
    let mut buffer = [0u8; 32];
    let mut size = buffer.len();
    // SAFETY: at most `size` bytes are written into `buffer`.
    let result = unsafe {
        libc::sysctlbyname(name.as_ptr(), buffer.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0)
    };
    if result != 0 {
        return None;
    }
    let text = buffer.get(..size)?.split(|b| *b == 0).next()?;
    String::from_utf8(text.to_vec()).ok()
}

#[cfg(test)]
mod power_tests {
    #[test]
    fn reads_where_the_power_comes_from() {
        use super::power_source;
        assert_eq!(power_source("Now drawing from 'Battery Power'\n -InternalBattery-0 80%"), Some(true));
        assert_eq!(power_source("Now drawing from 'AC Power'\n"), Some(false));
        assert_eq!(power_source(""), None);
    }

    #[test]
    fn this_mac_says_its_memory_pressure() {
        use cairn_platform::PlatformAdapter;
        assert!(super::MacosAdapter.memory_pressure().is_some());
    }
}
