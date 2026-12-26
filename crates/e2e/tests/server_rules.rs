//! The rules that protect a Minecraft server, through a real daemon. A fake
//! server is turned into a "Minecraft" one by editing its database row, so
//! nothing is downloaded. One test only: it sets `CAIRN_HOME` for the process.

use cairn_client::Client;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

const FAKE: &str = env!("CARGO_BIN_EXE_fakeserver");

fn cairn(args: &[&str]) -> String {
    let cli = PathBuf::from(FAKE).with_file_name(format!("cairn{}", std::env::consts::EXE_SUFFIX));
    let output = Command::new(cli).args(args).stdin(Stdio::null()).output().unwrap();
    assert!(output.status.success(), "cairn {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

struct Sandbox(PathBuf);

impl Drop for Sandbox {
    fn drop(&mut self) {
        let cli = PathBuf::from(FAKE).with_file_name(format!("cairn{}", std::env::consts::EXE_SUFFIX));
        let _ = Command::new(cli).args(["daemon", "stop"]).output();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn error(client: &mut Client, method: &str, params: Value) -> String {
    format!("{:#}", client.call(method, params).await.unwrap_err())
}

#[tokio::test]
async fn offline_mode_outside_changes_and_backups_before_changes() {
    let home = std::env::temp_dir().join(format!("cairn regole è {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::env::set_var("CAIRN_HOME", &home);
    let _sandbox = Sandbox(home);
    cairn(&["daemon", "start"]);
    let id = cairn(&["create", "mc", "--", FAKE]);
    let mut client = Client::connect("e2e").await.unwrap();

    let data =
        PathBuf::from(client.call("system.info", json!({})).await.unwrap()["dataDir"].as_str().unwrap());
    let port = 20000 + (std::process::id() % 20000) as u16;
    let server = json!({ "provider": "fabric", "version": "26.3", "build": null, "javaId": "x",
        "memoryMb": 2048, "port": port, "lan": false });
    rusqlite::Connection::open(data.join("cairn.db"))
        .unwrap()
        .execute("UPDATE instance SET server_json = ?1", [server.to_string()])
        .unwrap();

    let folder = data.join("instances").join(&id);
    let properties = folder.join("server.properties");
    let read = || std::fs::read_to_string(&properties).unwrap();
    std::fs::create_dir_all(folder.join("mods")).unwrap();
    std::fs::create_dir_all(folder.join(".cairn")).unwrap();
    std::fs::write(folder.join("mods/a.jar"), "jar").unwrap();
    let mods = json!([{ "file": "a.jar", "ids": ["a"], "name": "A", "quarantined": false,
        "reason": "", "ask": false }]);
    std::fs::write(folder.join(".cairn/mods.json"), mods.to_string()).unwrap();
    let target = json!({ "instanceId": id });

    // Offline mode never leaves this computer, however it is asked for.
    std::fs::write(&properties, format!("online-mode=false\nserver-ip=127.0.0.1\nserver-port={port}\n"))
        .unwrap();
    let message = error(&mut client, "instance.setNetwork", json!({ "instanceId": id, "lan": true })).await;
    assert!(message.contains("online-mode=false"), "{message}");
    std::fs::write(&properties, format!("online-mode=false\nserver-ip=0.0.0.0\nserver-port={port}\n"))
        .unwrap();
    let message = error(&mut client, "instance.start", target.clone()).await;
    assert!(message.contains("online-mode=false"), "{message}");

    // The same edit is reported as an outside change and can be undone.
    let drift = client.call("instance.drift", target.clone()).await.unwrap();
    assert_eq!(drift["offline"], true);
    assert_eq!(drift["changes"][0]["key"], "server-ip");
    let message = error(
        &mut client,
        "instance.resolveDrift",
        json!({ "instanceId": id, "key": "server-ip", "keep": true }),
    )
    .await;
    assert!(message.contains("online-mode=false"), "{message}");
    client
        .call("instance.resolveDrift", json!({ "instanceId": id, "key": "server-ip", "keep": false }))
        .await
        .unwrap();
    assert!(read().contains("server-ip=127.0.0.1") && read().contains("online-mode=false"));

    // Keeping an outside change updates what Cairn knows.
    std::fs::write(&properties, format!("server-ip=127.0.0.1\nserver-port={}\n", port + 1)).unwrap();
    client
        .call("instance.resolveDrift", json!({ "instanceId": id, "key": "server-port", "keep": true }))
        .await
        .unwrap();
    let drift = client.call("instance.drift", target.clone()).await.unwrap();
    assert_eq!(drift["changes"], json!([]));

    // Two mod changes in a row share the one backup taken before the first.
    let toggle = |enabled: bool| json!({ "instanceId": id, "file": "a.jar", "enabled": enabled });
    client.call("instance.setMod", toggle(false)).await.unwrap();
    assert!(!folder.join("mods/a.jar").exists());
    client.call("instance.setMod", toggle(true)).await.unwrap();
    let backups = client.call("backup.list", target.clone()).await.unwrap();
    assert_eq!(backups["backups"].as_array().unwrap().len(), 1);
    assert_eq!(backups["backups"][0]["kind"], "before_change");

    // Restoring it brings the mod back where it was.
    client.call("instance.setMod", toggle(false)).await.unwrap();
    let backup = backups["backups"][0]["id"].clone();
    let job = client.call("backup.restore", json!({ "instanceId": id, "backupId": backup })).await.unwrap();
    let job = job.as_u64().or_else(|| job["jobId"].as_u64()).unwrap();
    for _ in 0..200 {
        let state = client.call("job.get", json!({ "jobId": job })).await.unwrap();
        if state["state"] == "done" {
            break;
        }
        assert_ne!(state["state"], "failed", "{state}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(folder.join("mods/a.jar").exists());

    // Automatic tuning writes its values at start and respects a pin.
    std::fs::write(&properties, format!("server-ip=127.0.0.1\nserver-port={}\n", port + 1)).unwrap();
    let store = rusqlite::Connection::open(data.join("cairn.db")).unwrap();
    store.execute("UPDATE instance SET args = ?1", [json!(["-Xms1024M", "-Xmx2048M"]).to_string()]).unwrap();
    let set = |extra: Value| {
        let mut params = extra;
        params["instanceId"] = json!(id);
        params
    };
    client.call("tuner.set", set(json!({ "mode": "auto" }))).await.unwrap();
    let pin = json!({ "key": "view-distance", "setting": { "type": "pinned", "value": 7 } });
    client.call("tuner.set", set(pin)).await.unwrap();
    client.call("instance.start", target.clone()).await.unwrap();
    // Preserving vanilla, the reach of farms is left as it was.
    assert!(read().contains("view-distance=7") && !read().contains("simulation-distance="), "{}", read());
    let args: String = store.query_row("SELECT args FROM instance", [], |r| r.get(0)).unwrap();
    assert!(args.contains("-XX:+UseG1GC") && args.contains("-Xmx"), "{args}");
    client.call("instance.stop", target.clone()).await.unwrap();
    for _ in 0..200 {
        let list = client.call("instance.list", json!({})).await.unwrap();
        if list[0]["state"] == "stopped" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    // A later hand edit is reported, not overwritten.
    let edited = read().replace("view-distance=7", "view-distance=20");
    std::fs::write(&properties, edited).unwrap();
    client.call("instance.start", target.clone()).await.unwrap();
    assert!(read().contains("view-distance=20"), "{}", read());
    let drift = client.call("instance.drift", target.clone()).await.unwrap();
    assert_eq!(drift["changes"][0]["key"], "view-distance", "{drift}");
    client.call("instance.kill", target.clone()).await.unwrap();

    // A proposal is written on request and can be taken back exactly.
    client.call("tuner.set", set(json!({ "mode": "manual" }))).await.unwrap();
    for _ in 0..100 {
        if client.call("instance.list", json!({})).await.unwrap()[0]["state"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let pin = json!({ "key": "view-distance", "setting": { "type": "pinned", "value": 9 } });
    client.call("tuner.set", set(pin)).await.unwrap();
    let before = read();
    client.call("tuner.apply", target.clone()).await.unwrap();
    assert!(read().contains("view-distance=9"), "{}", read());
    assert_eq!(client.call("tuner.get", target.clone()).await.unwrap()["canRestore"], true);
    client.call("tuner.restore", target.clone()).await.unwrap();
    assert_eq!(read(), before);
    let view = client.call("tuner.get", target.clone()).await.unwrap();
    assert_eq!((&view["canRestore"], &view["mode"]), (&json!(false), &json!("manual")));
    let message =
        error(&mut client, "tuner.bench", set(json!({ "scenario": "Redstone", "seconds": 60 }))).await;
    assert!(message.contains("start the server first"), "{message}");
    client.call("tuner.set", set(json!({ "mode": "auto" }))).await.unwrap();

    // The bridge plugin is there only while the governor is on.
    let paper = json!({ "provider": "paper", "version": "26.3", "build": null, "javaId": "x",
        "memoryMb": 2048, "port": port, "lan": false });
    store.execute("UPDATE instance SET server_json = ?1", [paper.to_string()]).unwrap();
    let bridge = properties.with_file_name("plugins").join("CairnBridge.jar");
    for wanted in [true, false] {
        client.call("tuner.set", set(json!({ "governor": wanted }))).await.unwrap();
        // The kill before this may still be releasing the process on a slow machine.
        for attempt in 0.. {
            match client.call("instance.start", target.clone()).await {
                Ok(_) => break,
                Err(_) if attempt < 100 => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
                Err(e) => panic!("{e}"),
            }
        }
        assert_eq!(bridge.exists(), wanted);
        client.call("instance.kill", target.clone()).await.unwrap();
        for _ in 0..200 {
            if client.call("instance.list", json!({})).await.unwrap()[0]["state"] != "running" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }

    let log = client.call("instance.audit", target).await.unwrap();
    let keys: Vec<&str> = log.as_array().unwrap().iter().filter_map(|e| e["key"].as_str()).collect();
    assert!(
        keys.contains(&"restore") && keys.contains(&"mod a.jar") && keys.contains(&"server-port"),
        "{keys:?}"
    );
}
