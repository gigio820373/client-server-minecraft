#![cfg(windows)]

mod ipc;
mod process;
mod security;

use async_trait::async_trait;
use cairn_platform::*;
use std::{fs, io, os::windows::ffi::OsStrExt, path::Path, path::PathBuf};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
};
use windows_sys::Win32::System::{
    SystemInformation::{
        GlobalMemoryStatusEx, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64, MEMORYSTATUSEX,
    },
    Threading::{GetCurrentProcess, IsWow64Process2},
};

pub struct WindowsAdapter;

/// Cores of the highest efficiency class are the fast ones; a processor with
/// a single class has only fast cores.
fn core_classes() -> Option<(u32, u32)> {
    let mut length = 0;
    // SAFETY: a null buffer asks only for the length needed.
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut length) };
    // u64 keeps the records aligned.
    let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
    // SAFETY: the buffer holds at least `length` bytes.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, buffer.as_mut_ptr().cast(), &mut length)
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: reading the same allocation as bytes.
    let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length as usize) };
    let mut classes = Vec::new();
    let mut offset = 0;
    // Each record: u32 relationship, u32 size, then for a core: flags, class.
    while offset + 10 <= bytes.len() {
        let size = u32::from_ne_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        if size == 0 {
            break;
        }
        classes.push(bytes[offset + 9]);
        offset += size;
    }
    let fastest = *classes.iter().max()?;
    let fast = classes.iter().filter(|c| **c == fastest).count();
    Some((fast as u32, (classes.len() - fast) as u32))
}

#[async_trait]
impl PlatformAdapter for WindowsAdapter {
    fn dirs(&self) -> io::Result<AppDirs> {
        AppDirs::resolve(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("Cairn"))
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))
        })
    }

    fn host_info(&self) -> io::Result<HostInfo> {
        let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        memory.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        check(unsafe { GlobalMemoryStatusEx(&mut memory) })?;

        let (mut process, mut native) = (0, 0);
        check(unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) })?;
        let arch = match native {
            IMAGE_FILE_MACHINE_AMD64 => Arch::X86_64,
            IMAGE_FILE_MACHINE_ARM64 => Arch::Aarch64,
            _ => Arch::Other,
        };
        Ok(HostInfo { os: "windows", arch, total_ram_bytes: memory.ullTotalPhys })
    }

    fn create_private_dir(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        security::restrict_to_current_user(dir)
    }

    fn write_private(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, contents)?;
        security::restrict_to_current_user(&tmp)?;
        fs::rename(&tmp, path)
    }

    fn link_immutable(&self, src: &Path, dst: &Path) -> io::Result<LinkKind> {
        if dst.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        // Fails across volumes, on FAT/exFAT and past 1023 links per file.
        match fs::hard_link(src, dst) {
            Ok(()) => Ok(LinkKind::Hardlink),
            Err(_) => fs::copy(src, dst).map(|_| LinkKind::Copy),
        }
    }

    fn endpoint(&self, dirs: &AppDirs, name: &str) -> io::Result<String> {
        Ok(format!(r"\\.\pipe\cairn-{}-{name}", dirs.fingerprint()))
    }

    fn listen(&self, endpoint: &str) -> io::Result<Box<dyn IpcListener>> {
        Ok(Box::new(ipc::PipeListener::bind(endpoint)?))
    }

    async fn connect(&self, endpoint: &str) -> io::Result<Box<dyn IpcStream>> {
        ipc::connect(endpoint).await
    }

    fn free_space(&self, dir: &Path) -> io::Result<u64> {
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut available = 0;
        // SAFETY: the path ends with NUL and `available` outlives the call.
        check(unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut())
        })?;
        Ok(available)
    }

    fn cpu_cores(&self) -> Option<(u32, u32)> {
        core_classes()
    }

    fn jvm_args(&self) -> Vec<String> {
        // Since JDK 16 NIO selectors wake up through an AF_UNIX socket in the
        // temp directory. Under some AppData setups `connect` fails and the
        // server dies at startup. Pointing it at a missing directory makes the
        // *bind* fail instead, on which the JDK falls back to loopback TCP.
        vec!["-Djdk.net.unixdomain.tmpdir=cairn-no-unix-sockets".into()]
    }

    fn guard_self(&self) -> io::Result<()> {
        process::guard_self()
    }

    fn spawn_supervised(&self, spec: &ProcessSpec) -> io::Result<Box<dyn ProcessHandle>> {
        process::spawn_supervised(spec)
    }

    fn spawn_detached(&self, program: &Path, args: &[&str], log: &Path) -> io::Result<()> {
        process::spawn_detached(program, args, log)
    }

    fn is_running(&self, pid: u32) -> bool {
        process::is_running(pid)
    }

    fn kill_orphan(&self, identity: ProcessIdentity) -> io::Result<bool> {
        process::kill_orphan(identity)
    }
}

/// Converts a Win32 BOOL into a `Result`.
fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
