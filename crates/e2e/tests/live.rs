//! A program that saves only on Ctrl+C is stopped the way it wants, and the
//! engine goes on. One test only: it sets `CAIRN_HOME` for the process.

use cairn_client::Client;
use serde_json::{json, Value};
use std::{path::PathBuf, process::Command, time::Duration};

const FAKE: &str = env!("CARGO_BIN_EXE_fakearnis");

struct Sandbox(PathBuf);

fn cairn(args: &[&str]) -> std::process::Output {
    let cli = PathBuf::from(FAKE).with_file_name(format!("cairn{}", std::env::consts::EXE_SUFFIX));
    Command::new(cli).args(args).stdin(std::process::Stdio::null()).output().unwrap()
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        cairn(&["daemon", "stop"]);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn wait_for(client: &mut Client, target: &Value, state: &str) -> Value {
    for _ in 0..200 {
        let view = client.call("instance.get", target.clone()).await.unwrap();
        if view["state"] == state {
            return view;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never {state}");
}

#[tokio::test]
async fn a_live_world_is_saved_when_it_stops() {
    let home = std::env::temp_dir().join(format!("cairn vivo è {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::env::set_var("CAIRN_HOME", &home);
    let _sandbox = Sandbox(home.clone());
    assert!(cairn(&["daemon", "start"]).status.success());
    let mut client = Client::connect("e2e").await.unwrap();

    // Never without the user's own yes to the EULA.
    let live = json!({ "name": "Vivo", "version": "26.3", "port": 25565, "acceptEula": false,
        "map": { "spawn": [44.49, 11.34] } });
    let refused = client.call("live.create", live).await.unwrap_err();
    assert!(format!("{refused:#}").contains("EULA"));

    let spec =
        json!({ "name": "vivo", "program": FAKE, "args": [], "stopCommand": "\u{3}", "stopTimeoutSecs": 20 });
    let id = client.call("instance.create", spec).await.unwrap()["id"].clone();
    let folder = home.join("instances").join(id.as_str().unwrap());
    std::fs::write(folder.join("live.json"), r#"{"version":"26.3","port":25565,"lan":false}"#).unwrap();
    let target = json!({ "instanceId": id });
    client.call("instance.start", target.clone()).await.unwrap();
    for _ in 0..100 {
        let logs = client.call("instance.logs", json!({ "instanceId": id, "fromOffset": 0 })).await.unwrap();
        if logs.to_string().contains("[live] running") {
            assert!(logs.to_string().contains("live-server"), "{logs}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let view = client.call("instance.get", target.clone()).await.unwrap();
    assert_eq!((&view["state"], &view["live"]["version"]), (&json!("running"), &json!("26.3")));

    // Its land changes at any moment: no copies while it is on.
    let job = client.call("backup.create", target.clone()).await.unwrap()["jobId"].clone();
    let mut outcome = Value::Null;
    for _ in 0..100 {
        outcome = client.call("job.get", json!({ "jobId": job })).await.unwrap();
        if outcome["state"] != "running" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(outcome["state"], "failed", "{outcome}");

    assert!(!folder.join("saved").exists());
    client.call("instance.stop", target.clone()).await.unwrap();
    let view = wait_for(&mut client, &target, "stopped").await;
    assert_eq!(view["exitCode"], 0, "{view}");
    assert!(folder.join("saved").exists(), "it was killed instead of asked");
}
