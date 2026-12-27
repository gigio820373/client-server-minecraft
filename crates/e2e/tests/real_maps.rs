//! The map generator with the real Arnis and its real services: downloads
//! about 80 MB the first time. No Minecraft server is started.
//!
//! `CAIRN_E2E_VAULT` names a folder that keeps the download for the next run.
//!
//! cargo test -p cairn-e2e --test real_maps -- --ignored --nocapture

use cairn_client::Client;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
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
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

async fn run(client: &mut Client, method: &str, params: Value) -> Result<Value, String> {
    let started = client.call(method, params).await.map_err(|e| format!("{e:#}"))?;
    let mut last = String::new();
    loop {
        let job = client.call("job.get", json!({ "jobId": started["jobId"] })).await.unwrap();
        let line = format!("{} {}/{}", job["stage"], job["done"], job["total"]);
        if line != last {
            println!("{line}");
            last = line;
        }
        match job["state"].as_str() {
            Some("running") => tokio::time::sleep(Duration::from_millis(200)).await,
            Some("done") => return Ok(job["result"].clone()),
            _ => return Err(job["error"].as_str().unwrap_or("cancelled").to_owned()),
        }
    }
}

#[tokio::test]
#[ignore = "network access required"]
async fn real_places_become_worlds() {
    let home = std::env::temp_dir().join(format!("cairn mappe è {}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    std::env::set_var("CAIRN_HOME", &home);
    let data = home.clone();
    let _sandbox = Sandbox(home);
    let kept = std::env::var_os("CAIRN_E2E_VAULT").map(PathBuf::from);
    if let Some(kept) = kept.as_ref().filter(|k| k.is_dir()) {
        copy(kept, &data.join("vault"));
    }
    cairn(&["daemon", "start"]);
    let id = cairn(&["create", "mc", "--", FAKE]);
    let mut client = Client::connect("e2e").await.unwrap();
    let info = client.call("system.info", json!({})).await.unwrap();
    assert_eq!(PathBuf::from(info["dataDir"].as_str().unwrap()), data);
    let server = json!({ "provider": "vanilla", "version": "26.3", "build": null, "javaId": "x",
        "memoryMb": 2048, "port": 25999, "lan": false });
    rusqlite::Connection::open(data.join("cairn.db"))
        .unwrap()
        .execute("UPDATE instance SET server_json = ?1", [server.to_string()])
        .unwrap();
    let quick = json!({ "threads": 4, "overture": false });

    // A triangle, straight into the server.
    let triangle = json!([[44.4935, 11.3425], [44.4953, 11.3430], [44.4945, 11.3450]]);
    let request = json!({ "name": "Triangolo", "shapes": [triangle], "settings": quick, "instanceId": id });
    let made = run(&mut client, "map.generate", request).await.unwrap();
    assert_eq!((&made["problem"], &made["damaged"]), (&Value::Null, &json!([])));
    if let Some(kept) = kept.filter(|k| !k.exists()) {
        copy(&data.join("vault"), &kept);
    }
    let world = data.join("instances").join(&id).join("world");
    assert!(world.join("level.dat").is_file() && world.join("CREDITI-MAPPA.txt").is_file());
    let picture = client.call("world.map", json!({ "worldId": made["worldId"] })).await.unwrap();
    assert!(picture["image"].as_str().unwrap().starts_with("data:image/png;base64,"));

    // A project grows beside itself, and over itself only with consent.
    let area = |west: f64| json!([44.4935, west, 44.4953, west + 0.0025]);
    let start = json!({ "name": "Bologna", "area": area(11.3425), "settings": quick, "project": true });
    let project = run(&mut client, "map.generate", start).await.unwrap()["worldId"].clone();
    let grow = |west: f64, overwrite: bool| json!({ "worldId": project, "area": area(west), "settings": quick, "overwrite": overwrite });
    let marker = data.join("worlds").join(project.as_str().unwrap()).join("world/marker");
    fs::write(&marker, "mio").unwrap();
    run(&mut client, "map.generate", grow(11.3480, false)).await.unwrap();
    let mut winter = grow(11.3425, false);
    winter["settings"]["winter"] = json!(true);
    let refused = run(&mut client, "map.generate", winter.clone()).await.unwrap_err();
    assert!(refused.contains("chunk già esistenti"), "{refused}");
    winter["overwrite"] = json!(true);
    run(&mut client, "map.generate", winter).await.unwrap();
    assert_eq!(fs::read_to_string(&marker).unwrap(), "mio");

    let worlds = client.call("world.list", json!({})).await.unwrap();
    let project = worlds.as_array().unwrap().iter().find(|w| w["id"] == project).unwrap();
    println!("areas: {}", project["areas"]);
    assert!(project["areas"].as_array().unwrap().len() >= 2);

    // Cancelling stops Arnis and leaves nothing.
    let slow = json!({ "name": "Annullato", "area": [44.48, 11.32, 44.50, 11.36], "settings": quick });
    let started = client.call("map.generate", slow).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    client.call("job.cancel", json!({ "jobId": started["jobId"] })).await.unwrap();
    for _ in 0..50 {
        if fs::read_dir(data.join("arnis")).unwrap().count() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(fs::read_dir(data.join("arnis")).unwrap().count(), 0);
}
