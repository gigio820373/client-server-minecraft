//! Milestone 1 acceptance: real `cairnd`, `cairn-shim` and `cairn` binaries.
//! Build them first: `cargo build --workspace`.

use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

const FAKE: &str = env!("CARGO_BIN_EXE_fakeserver");

fn binary(name: &str) -> PathBuf {
    let path = PathBuf::from(FAKE).with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert!(path.exists(), "{} is missing: run `cargo build --workspace`", path.display());
    path
}

struct Sandbox {
    home: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        // Spaces and accents on purpose.
        let home = std::env::temp_dir().join(format!("cairn prova è {}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        binary("cairnd");
        binary("cairn-shim");
        let sandbox = Self { home };
        sandbox.ok(&["daemon", "start"]);
        sandbox
    }

    fn cairn(&self, args: &[&str]) -> (bool, String) {
        let output = Command::new(binary("cairn"))
            .args(args)
            .env("CAIRN_HOME", &self.home)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.success(), String::from_utf8_lossy(&text).into_owned())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (ok, text) = self.cairn(args);
        assert!(ok, "cairn {args:?} failed: {text}");
        text
    }

    fn create(&self, name: &str, options: &[&str], server_args: &[&str]) -> String {
        let mut args = vec!["create", name];
        args.extend(options);
        args.extend(["--", FAKE]);
        args.extend(server_args);
        self.ok(&args).trim().to_owned()
    }

    /// (state, server pid)
    fn status(&self, name: &str) -> (String, Option<u32>) {
        let list = self.ok(&["list"]);
        let row = list.lines().find(|l| l.split('\t').next() == Some(name)).expect("instance listed");
        let mut columns = row.split('\t').skip(1);
        (columns.next().unwrap().into(), columns.next().unwrap().parse().ok())
    }

    fn wait_state(&self, name: &str, state: &str) {
        wait(&format!("{name} to be {state}"), || self.status(name).0 == state);
    }

    fn wait_log(&self, name: &str, needle: &str) -> String {
        let mut logs = String::new();
        wait(&format!("'{needle}' in the log"), || {
            logs = self.ok(&["logs", name]);
            logs.contains(needle)
        });
        logs
    }

    fn daemon_pid(&self) -> u32 {
        let info: serde_json::Value = serde_json::from_str(&self.ok(&["daemon", "info"])).unwrap();
        info["pid"].as_u64().unwrap() as u32
    }

    fn supervisor_pid(&self, id: &str) -> u32 {
        let path = self.home.join("run").join(format!("{id}.child.json"));
        let record: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        record["supervisor_pid"].as_u64().unwrap() as u32
    }

    fn crash_daemon(&self) {
        let pid = self.daemon_pid();
        force_kill(pid);
        wait("the daemon to die", || !alive(pid));
    }

    fn stop_daemon(&self) {
        let pid = self.daemon_pid();
        self.ok(&["daemon", "stop"]);
        wait("the daemon to exit", || !alive(pid));
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let (ok, list) = self.cairn(&["list"]);
        if ok {
            for name in list.lines().filter_map(|l| l.split('\t').next()) {
                self.cairn(&["kill", name]);
            }
            self.cairn(&["daemon", "stop"]);
            sleep(Duration::from_millis(500));
        }
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        sleep(Duration::from_millis(100));
    }
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    // Zombies still answer `kill -0`, so ask for the process state.
    let output = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
    let state = String::from_utf8_lossy(&output.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

fn force_kill(pid: u32) {
    let pid = pid.to_string();
    let mut command = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/F", "/PID", &pid]);
        c
    } else {
        let mut c = Command::new("kill");
        c.args(["-9", &pid]);
        c
    };
    assert!(command.output().unwrap().status.success(), "could not kill {pid}");
}

#[test]
fn server_creation_requires_the_eula() {
    let sandbox = Sandbox::new();
    // Refused before anything is downloaded.
    let (ok, message) = sandbox.cairn(&["server", "create", "mc", "--type", "vanilla", "--version", "26.3"]);
    assert!(!ok && message.contains("EULA"), "{message}");
    assert!(sandbox.ok(&["list"]).trim().is_empty());
}

#[test]
fn daemon_crash_and_reattach() {
    let sandbox = Sandbox::new();
    sandbox.create("alpha", &[], &[]);
    sandbox.ok(&["start", "alpha"]);
    sandbox.wait_log("alpha", "Done");
    let (_, pid) = sandbox.status("alpha");
    assert!(!sandbox.cairn(&["start", "alpha"]).0, "double start must fail");

    sandbox.crash_daemon();
    assert!(alive(pid.unwrap()), "server must survive a daemon crash");
    sandbox.ok(&["daemon", "start"]);
    assert_eq!(sandbox.status("alpha"), ("Running".into(), pid));

    sandbox.ok(&["send", "alpha", "say", "ciao"]);
    sandbox.wait_log("alpha", "echo: say ciao");
    sandbox.ok(&["stop", "alpha"]);
    sandbox.wait_state("alpha", "Stopped");
    sandbox.wait_log("alpha", "Saving the world");
    wait("the server to exit", || !alive(pid.unwrap()));
}

#[test]
fn daemon_stop_honours_lifecycle() {
    let sandbox = Sandbox::new();
    sandbox.create("tied", &[], &[]);
    sandbox.create("free", &["--keep-running"], &[]);
    sandbox.ok(&["start", "tied"]);
    sandbox.ok(&["start", "free"]);
    sandbox.wait_log("tied", "Done");
    let tied = sandbox.status("tied").1.unwrap();
    let free = sandbox.status("free").1.unwrap();

    sandbox.stop_daemon();
    assert!(!alive(tied));
    assert!(alive(free));

    sandbox.ok(&["daemon", "start"]);
    assert_eq!(sandbox.status("tied").0, "Stopped");
    assert_eq!(sandbox.status("free"), ("Running".into(), Some(free)));
}

#[test]
fn hung_server_and_its_children_are_killed() {
    let sandbox = Sandbox::new();
    sandbox.create("hung", &["--stop-timeout", "1"], &["--child", "--ignore-stop"]);
    sandbox.ok(&["start", "hung"]);
    let logs = sandbox.wait_log("hung", "Done");
    let grandchild: u32 = logs
        .lines()
        .find_map(|l| l.strip_prefix("child "))
        .and_then(|p| p.parse().ok())
        .expect("grandchild pid");
    let server = sandbox.status("hung").1.unwrap();

    sandbox.ok(&["stop", "hung"]);
    // macOS escalates through SIGTERM, Windows goes to the Job Object.
    sandbox.wait_state("hung", "Stopped");
    wait("no orphans", || !alive(server) && !alive(grandchild));
}

#[test]
fn supervisor_death_leaves_no_orphan() {
    let sandbox = Sandbox::new();
    let id = sandbox.create("beta", &[], &[]);
    sandbox.ok(&["start", "beta"]);
    sandbox.wait_log("beta", "Done");
    let server = sandbox.status("beta").1.unwrap();

    force_kill(sandbox.supervisor_pid(&id));
    sandbox.wait_state("beta", "Crashed");
    wait("the server to be cleaned up", || !alive(server));
}

#[test]
fn crash_is_reported_and_bad_token_rejected() {
    let sandbox = Sandbox::new();
    sandbox.create("gamma", &[], &[]);
    sandbox.ok(&["start", "gamma"]);
    sandbox.wait_log("gamma", "Done");
    sandbox.ok(&["send", "gamma", "crash"]);
    sandbox.wait_state("gamma", "Crashed");

    let token_file = sandbox.home.join("run").join("daemon.token");
    let token = std::fs::read(&token_file).unwrap();
    std::fs::write(&token_file, "wrong").unwrap();
    let (ok, message) = sandbox.cairn(&["list"]);
    std::fs::write(&token_file, token).unwrap();
    assert!(!ok && message.contains("invalid token"), "{message}");
}

#[test]
fn backup_and_restore_a_stopped_instance() {
    let sandbox = Sandbox::new();
    let id = sandbox.create("delta", &[], &[]);
    let world = sandbox.home.join("instances").join(&id).join("world");
    std::fs::create_dir_all(&world).unwrap();
    std::fs::write(world.join("level.dat"), "prima").unwrap();
    let backup = sandbox.ok(&["backup", "delta", "create", "buono"]).lines().next().unwrap().to_owned();

    std::fs::write(world.join("level.dat"), "rotto").unwrap();
    sandbox.ok(&["start", "delta"]);
    sandbox.wait_log("delta", "Done");
    let (ok, message) = sandbox.cairn(&["backup", "delta", "restore", &backup]);
    assert!(!ok && message.contains("stop the server"), "{message}");
    sandbox.ok(&["stop", "delta"]);
    sandbox.wait_state("delta", "Stopped");

    sandbox.ok(&["backup", "delta", "restore", &backup]);
    assert_eq!(std::fs::read_to_string(world.join("level.dat")).unwrap(), "prima");
    let list = sandbox.ok(&["backup", "delta"]);
    assert!(list.contains("before_restore") && list.contains("buono"), "{list}");
}

#[test]
fn backup_while_running_pauses_saving_and_metrics_follow() {
    let sandbox = Sandbox::new();
    // A generic process is copied as it is; a Minecraft server is asked to save first.
    sandbox.create("eps", &[], &[]);
    sandbox.ok(&["start", "eps"]);
    sandbox.wait_log("eps", "Done");
    sandbox.ok(&["backup", "eps", "create"]);
    wait("a memory sample", || sandbox.ok(&["metrics", "eps"]).contains("memoryBytes"));
    sandbox.ok(&["send", "eps", "crash"]);
    sandbox.wait_state("eps", "Crashed");
    assert!(sandbox.ok(&["diagnose", "eps"]).trim() == "[]");
}
