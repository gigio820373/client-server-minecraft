//! Job Objects. Two levels:
//! - the shim puts *itself* in a kill-on-close job, so descendants cannot
//!   escape it (no spawn/assign race) and die with it;
//! - each child also gets its own job, so it can be killed without the shim.

use crate::check;
use async_trait::async_trait;
use cairn_platform::*;
use std::{
    fs::File,
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::Stdio,
};
use windows_sys::Win32::{
    Foundation::{SetHandleInformation, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, WAIT_TIMEOUT},
    System::{
        Console::{
            GenerateConsoleCtrlEvent, GetStdHandle, CTRL_BREAK_EVENT, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
            STD_OUTPUT_HANDLE,
        },
        JobObjects::*,
        Threading::{
            GetCurrentProcess, GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject,
            CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        },
    },
};

struct Job(OwnedHandle);

impl Job {
    fn kill_on_close() -> io::Result<Self> {
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        check(unsafe {
            SetInformationJobObject(
                job.raw(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        })?;
        Ok(job)
    }

    fn raw(&self) -> HANDLE {
        self.0.as_raw_handle()
    }

    fn assign(&self, process: HANDLE) -> io::Result<()> {
        check(unsafe { AssignProcessToJobObject(self.raw(), process) })
    }
}

pub(crate) fn guard_self() -> io::Result<()> {
    let job = Job::kill_on_close()?;
    job.assign(unsafe { GetCurrentProcess() })?;
    // Closed by the OS when this process ends, however it ends.
    std::mem::forget(job);
    Ok(())
}

struct WindowsProcess {
    child: tokio::process::Child,
    job: Job,
    identity: ProcessIdentity,
}

pub(crate) fn spawn_supervised(spec: &ProcessSpec) -> io::Result<Box<dyn ProcessHandle>> {
    let job = Job::kill_on_close()?;
    let mut command = tokio::process::Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // A group of its own can be interrupted without interrupting us.
        .creation_flags(CREATE_NO_WINDOW | if spec.interruptible { CREATE_NEW_PROCESS_GROUP } else { 0 });
    for key in &spec.env_remove {
        command.env_remove(key);
    }
    command.envs(spec.env.iter().map(|(key, value)| (key, value)));
    let child = command.spawn()?;
    let (Some(handle), Some(pid)) = (child.raw_handle(), child.id()) else {
        return Err(io::Error::other("process exited during startup"));
    };
    job.assign(handle)?;
    let identity = ProcessIdentity { pid, started_at: creation_time(handle)? };
    Ok(Box::new(WindowsProcess { child, job, identity }))
}

#[async_trait]
impl ProcessHandle for WindowsProcess {
    fn identity(&self) -> ProcessIdentity {
        self.identity
    }

    fn take_io(&mut self) -> Option<ProcessIo> {
        Some(ProcessIo {
            stdin: self.child.stdin.take()?,
            stdout: self.child.stdout.take()?,
            stderr: self.child.stderr.take()?,
        })
    }

    async fn wait(&mut self) -> io::Result<Option<i32>> {
        Ok(self.child.wait().await?.code())
    }

    /// Ctrl+C is off for every process below a new group, Ctrl+Break never is.
    /// It reaches programs on our own console: a windowed one is there only if
    /// it attached itself to its parent's, as Arnis does.
    fn request_interrupt(&self) -> io::Result<()> {
        check(unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, self.identity.pid) })
    }

    fn request_terminate(&self) -> io::Result<()> {
        Ok(())
    }

    fn kill_tree(&self) -> io::Result<()> {
        check(unsafe { TerminateJobObject(self.job.raw(), 1) })
    }
}

fn creation_time(process: HANDLE) -> io::Result<u64> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    check(unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) })?;
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

pub(crate) fn spawn_detached(program: &Path, args: &[&str], log: &Path) -> io::Result<()> {
    // Otherwise the child keeps our caller's pipes open for as long as it lives.
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // Best effort: fails harmlessly when there is no such handle.
        unsafe { SetHandleInformation(GetStdHandle(id), HANDLE_FLAG_INHERIT, 0) };
    }
    let log = File::options().create(true).append(true).open(log)?;
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    let spawn = |flags: u32| {
        std::process::Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log.try_clone()?)
            .creation_flags(flags)
            .spawn()
    };
    // Leave the caller's job (IDE, terminal) when it permits that.
    spawn(flags | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| spawn(flags))?;
    Ok(())
}

pub(crate) fn is_running(pid: u32) -> bool {
    let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if raw.is_null() {
        return false;
    }
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    // An ended process stays openable while somebody holds a handle to it.
    unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT }
}

pub(crate) fn kill_orphan(identity: ProcessIdentity) -> io::Result<bool> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, identity.pid) };
    if raw.is_null() {
        return Ok(false);
    }
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    if creation_time(process.as_raw_handle())? != identity.started_at {
        return Ok(false);
    }
    // Fails if it has exited but a handle to it is still open somewhere.
    Ok(unsafe { TerminateProcess(process.as_raw_handle(), 1) } != 0)
}
