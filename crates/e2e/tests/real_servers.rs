//! Milestone 2 acceptance against the real upstream services. Downloads several
//! hundred MB and accepts the Minecraft EULA, so it only runs when asked:
//!
//! CAIRN_ACCEPT_EULA=1 cargo test -p cairn-e2e --test real_servers -- --ignored --nocapture

use std::{
    path::PathBuf,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

struct Sandbox(PathBuf);

impl Sandbox {
    fn cairn(&self, args: &[&str]) -> String {
        let exe = PathBuf::from(env!("CARGO_BIN_EXE_fakeserver"))
            .with_file_name(format!("cairn{}", std::env::consts::EXE_SUFFIX));
        let output =
            Command::new(exe).args(args).env("CAIRN_HOME", &self.0).stdin(Stdio::null()).output().unwrap();
        let text = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
        assert!(output.status.success(), "cairn {args:?} failed: {text}");
        text
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.cairn(&["daemon", "stop"])));
        sleep(Duration::from_secs(2));
        if std::env::var_os("CAIRN_E2E_HOME").is_none() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn wait_for(sandbox: &Sandbox, args: &[&str], needle: &str, seconds: u64) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let text = sandbox.cairn(args);
        if text.contains(needle) {
            return;
        }
        assert!(
            !sandbox.cairn(&["list"]).contains("Crashed"),
            "crashed while waiting for '{needle}':\n{text}"
        );
        assert!(Instant::now() < deadline, "no '{needle}' in:\n{text}");
        sleep(Duration::from_secs(1));
    }
}

#[test]
#[ignore = "network access and EULA acceptance required"]
fn vanilla_and_paper_reach_done() {
    assert_eq!(std::env::var("CAIRN_ACCEPT_EULA").as_deref(), Ok("1"), "set CAIRN_ACCEPT_EULA=1");
    // Spaces and accents on purpose.
    // CAIRN_E2E_HOME keeps the folder, to reuse its downloads on the next run.
    let home = std::env::var_os("CAIRN_E2E_HOME").map_or_else(
        || std::env::temp_dir().join(format!("cairn reale è {}", std::process::id())),
        PathBuf::from,
    );
    let sandbox = Sandbox(home);
    sandbox.cairn(&["daemon", "start"]);
    let mut port = 25710;
    for version in ["1.21.11", "26.3"] {
        for kind in ["vanilla", "paper"] {
            let name = format!("{kind}-{version}");
            port += 1;
            sandbox.cairn(&[
                "server",
                "create",
                &name,
                "--type",
                kind,
                "--version",
                version,
                "--port",
                &port.to_string(),
                "--memory",
                "2048",
                "--accept-eula",
            ]);
            sandbox.cairn(&["start", &name]);
            wait_for(&sandbox, &["logs", &name], "Done (", 600);
            println!("{name}: Done");
            sandbox.cairn(&["stop", &name]);
            wait_for(&sandbox, &["list"], &format!("{name}\tStopped"), 120);
        }
    }
    println!("{}", sandbox.cairn(&["java", "list"]));
}
