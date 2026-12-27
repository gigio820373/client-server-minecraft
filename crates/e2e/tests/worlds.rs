//! Worlds in and out of a server, through a real daemon and a fake server. One
//! test only: it sets `CAIRN_HOME` for the process.

use cairn_client::Client;
use fastnbt::Value as Nbt;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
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

fn map(entries: Vec<(&str, Nbt)>) -> Nbt {
    Nbt::Compound(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// A world of the given version, recognisable by its marker file.
fn world(folder: &Path, version: &str, marker: &str) {
    fs::create_dir_all(folder.join("region")).unwrap();
    let version = map(vec![("Name", Nbt::String(version.into()))]);
    let data = map(vec![
        ("LevelName", Nbt::String("Dal gioco".into())),
        ("Version", version),
        ("RandomSeed", Nbt::Long(7)),
    ]);
    let file = fs::File::create(folder.join("level.dat")).unwrap();
    let mut out = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    out.write_all(&fastnbt::to_bytes(&map(vec![("Data", data)])).unwrap()).unwrap();
    out.finish().unwrap();
    fs::write(folder.join("marker"), marker).unwrap();
}

/// Follows a job to its end: its result, or its error.
async fn run(client: &mut Client, method: &str, params: Value) -> Result<Value, String> {
    let started = client.call(method, params).await.map_err(|e| format!("{e:#}"))?;
    for _ in 0..400 {
        let job = client.call("job.get", json!({ "jobId": started["jobId"] })).await.unwrap();
        match job["state"].as_str() {
            Some("running") => tokio::time::sleep(Duration::from_millis(25)).await,
            Some("done") => return Ok(job["result"].clone()),
            _ => return Err(job["error"].as_str().unwrap_or("cancelled").to_owned()),
        }
    }
    panic!("{method} did not finish");
}

async fn worlds(client: &mut Client) -> Vec<Value> {
    client.call("world.list", json!({})).await.unwrap().as_array().unwrap().clone()
}

fn copy_id(database: &Path, name: &str) -> String {
    let query = "SELECT id FROM world WHERE name = ?1";
    rusqlite::Connection::open(database).unwrap().query_row(query, [name], |r| r.get(0)).unwrap()
}

fn find<'a>(all: &'a [Value], id: &Value) -> &'a Value {
    all.iter().find(|w| w["id"] == *id).unwrap_or_else(|| panic!("no world {id} in {all:?}"))
}

#[tokio::test]
async fn worlds_move_between_servers_and_library() {
    let home = std::env::temp_dir().join(format!("cairn mondi è {}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    std::env::set_var("CAIRN_HOME", home.join("dati"));
    let _sandbox = Sandbox(home.clone());
    cairn(&["daemon", "start"]);
    let id = cairn(&["create", "mc", "--", FAKE]);
    let mut client = Client::connect("e2e").await.unwrap();
    let data =
        PathBuf::from(client.call("system.info", json!({})).await.unwrap()["dataDir"].as_str().unwrap());
    let port = 20000 + ((std::process::id() + 7) % 20000) as u16;
    let server = json!({ "provider": "vanilla", "version": "1.21.4", "build": null, "javaId": "x",
        "memoryMb": 2048, "port": port, "lan": false });
    rusqlite::Connection::open(data.join("cairn.db"))
        .unwrap()
        .execute("UPDATE instance SET server_json = ?1", [server.to_string()])
        .unwrap();
    let folder = data.join("instances").join(&id);
    fs::write(
        folder.join("server.properties"),
        format!("# mio\nlevel-name=citt\\u00E0\nserver-ip=127.0.0.1\nserver-port={port}\n"),
    )
    .unwrap();
    let current = folder.join("città");
    let marker = || fs::read_to_string(current.join("marker")).unwrap();
    world(&current, "1.21.4", "originale");

    // The world the server made is found by itself.
    let all = worlds(&mut client).await;
    assert_eq!(all.len(), 1);
    let original = all[0]["id"].clone();
    assert_eq!((&all[0]["name"], &all[0]["current"]), (&json!("mc"), &json!(true)));
    assert_eq!(all[0]["info"]["seed"], "7");

    // In come a world of the same version, from Paper, and a newer one.
    let outside = home.join("fuori");
    world(&outside.join("isola"), "1.21.4", "isola");
    fs::create_dir_all(outside.join("isola_nether/DIM-1/region")).unwrap();
    fs::write(outside.join("isola_nether/DIM-1/region/r.0.0.mca"), "").unwrap();
    world(&outside.join("nuovo"), "26.3", "nuovo");
    let source = |name: &str| json!({ "source": outside.join(name), "name": name });
    let island = run(&mut client, "world.import", source("isola")).await.unwrap()["worldId"].clone();
    let newer = run(&mut client, "world.import", source("nuovo")).await.unwrap()["worldId"].clone();
    assert!(run(&mut client, "world.import", source("niente")).await.is_err());
    let own = json!({ "source": current });
    assert!(run(&mut client, "world.import", own).await.unwrap_err().contains("già dentro Cairn"));

    // A newer world never reaches an older server.
    let attach = |world: &Value| json!({ "worldId": world, "instanceId": id });
    let message = run(&mut client, "world.attach", attach(&newer)).await.unwrap_err();
    assert!(message.contains("26.3") && marker() == "originale", "{message}");

    // Nothing moves while the server is on.
    let target = json!({ "instanceId": id });
    client.call("instance.start", target.clone()).await.unwrap();
    assert!(run(&mut client, "world.attach", attach(&island)).await.unwrap_err().contains("stop the server"));
    let detach = json!({ "worldId": original });
    assert!(run(&mut client, "world.detach", detach).await.unwrap_err().contains("stop the server"));
    assert_eq!(find(&worlds(&mut client).await, &original)["running"], true);
    client.call("instance.stop", target.clone()).await.unwrap();
    for _ in 0..200 {
        if client.call("instance.get", target.clone()).await.unwrap()["state"] == "stopped" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    // The swap: the old world is in the library, the Nether where Vanilla looks.
    run(&mut client, "world.attach", attach(&island)).await.unwrap();
    assert_eq!(marker(), "isola");
    assert!(current.join("DIM-1/region/r.0.0.mca").exists());
    assert_eq!(fs::read_to_string(outside.join("isola/marker")).unwrap(), "isola");
    let all = worlds(&mut client).await;
    assert_eq!(find(&all, &island)["current"], true);
    assert_eq!(find(&all, &original)["instanceId"], Value::Null);
    let backups = client.call("backup.list", target.clone()).await.unwrap();
    let backup = backups["backups"][0].clone();
    assert_eq!(backup["kind"], "before_change");

    // The backup is whole, and gives back the world it saved as a new one.
    let saved = json!({ "instanceId": id, "backupId": backup["id"], "name": "Dal backup" });
    let checked = run(&mut client, "backup.verify", saved.clone()).await.unwrap();
    assert_eq!(checked["damaged"], json!([]));
    let copy = run(&mut client, "world.fromBackup", saved).await.unwrap()["worldId"].clone();
    let library = data.join("worlds");
    let copied = library.join(copy.as_str().unwrap()).join("world/marker");
    assert_eq!(fs::read_to_string(copied).unwrap(), "originale");

    // Out as an archive and in again.
    let export = json!({ "worldId": island, "folder": outside });
    let path = run(&mut client, "world.export", export).await.unwrap()["path"].clone();
    let again = run(&mut client, "world.import", json!({ "source": path })).await.unwrap();
    assert_eq!(again["name"], "Dal gioco");

    // A new world from a seed: the current one is set aside, comments stay.
    run(&mut client, "world.fresh", json!({ "instanceId": id, "seed": "caffè" })).await.unwrap();
    assert!(!current.exists());
    let properties = fs::read_to_string(folder.join("server.properties")).unwrap();
    assert!(properties.starts_with("# mio\n") && properties.contains("level-seed=caff\\u00E8\n"));

    // Deleting takes the trash and the exact name.
    let purge = |name: &str| json!({ "worldId": newer, "name": name });
    assert!(client.call("world.purge", purge("nuovo")).await.is_err());
    client.call("world.trash", json!({ "worldId": newer })).await.unwrap();
    assert!(run(&mut client, "world.attach", attach(&newer)).await.unwrap_err().contains("cestino"));
    assert!(client.call("world.purge", purge("altro")).await.is_err());
    client.call("world.purge", purge("nuovo")).await.unwrap();
    assert!(!library.join(newer.as_str().unwrap()).exists());

    // A copy holds its server still until the end.
    world(&current, "1.21.4", "grande");
    fs::write(current.join("region/r.5.5.mca"), vec![0; 192 << 20]).unwrap();
    let big = worlds(&mut client).await.into_iter().find(|w| w["current"] == true).unwrap()["id"].clone();
    let copy = json!({ "worldId": big, "name": "Grande copia" });
    let started = client.call("world.duplicate", copy).await.unwrap();
    let refused = client.call("instance.start", target.clone()).await;
    let state = client.call("job.get", json!({ "jobId": started["jobId"] })).await.unwrap()["state"].clone();
    assert!(refused.is_err() || state != "running", "the server started while its world was being copied");
    for _ in 0..400 {
        let job = client.call("job.get", json!({ "jobId": started["jobId"] })).await.unwrap();
        if job["state"] != "running" {
            assert_eq!(job["state"], "done", "{job}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    // Power goes: a world is out of the server, the database does not know yet.
    let database = data.join("cairn.db");
    cairn(&["daemon", "stop"]);
    // It answers just before it leaves; the lock is free once it is gone.
    let lock = data.join("run/daemon.lock");
    for _ in 0..100 {
        let free = fs::File::options().write(true).open(&lock).is_ok_and(|file| file.try_lock().is_ok());
        if free {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let aside = library.join(big.as_str().unwrap());
    fs::create_dir_all(&aside).unwrap();
    fs::rename(&current, aside.join("world")).unwrap();
    let note = json!({ "world": big, "from": folder, "from_level": "città", "to": aside, "to_level": "world",
        "place": null, "keep": null });
    fs::write(library.join(format!("moving-{}", big.as_str().unwrap())), note.to_string()).unwrap();
    // A new version was coming in: the old one waits in a folder of its own.
    let project = library.join(copy_id(&database, "Grande copia"));
    let kept = library.join("abcdef012345");
    fs::create_dir_all(&kept).unwrap();
    fs::rename(project.join("world"), kept.join("world")).unwrap();
    let project_id = project.file_name().unwrap().to_str().unwrap();
    let note = json!({ "world": project_id, "from": home.join("niente"), "from_level": "", "to": project,
        "to_level": "world", "place": null, "keep": "abcdef012345" });
    fs::write(library.join(format!("moving-{project_id}")), note.to_string()).unwrap();
    // And a world the database has never heard of.
    world(&library.join("0123456789ab/world"), "1.21.4", "ritrovato");
    cairn(&["daemon", "start"]);
    let mut client = Client::connect("e2e").await.unwrap();
    let log = fs::read_to_string(data.join("daemon.log")).unwrap_or_default();
    let all = worlds(&mut client).await;
    assert!(current.exists(), "not recovered: {log}");
    assert_eq!(marker(), "grande");
    assert_eq!(find(&all, &big)["current"], true);
    assert_eq!(fs::read_to_string(project.join("world/marker")).unwrap(), "grande");
    assert_eq!(find(&all, &json!("0123456789ab"))["name"], "Dal gioco");
    assert!(!all.iter().any(|w| w["id"] == "abcdef012345"), "{all:?}");
    let left = fs::read_dir(&library).unwrap().flatten();
    assert!(!left.into_iter().any(|e| e.file_name().to_string_lossy().starts_with("moving-")));

    // Nothing half-made is left, and every job had a title.
    let left: Vec<_> = fs::read_dir(&library)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let jobs = client.call("job.list", json!({})).await.unwrap();
    assert!(jobs.as_array().unwrap().iter().all(|j| j["title"] != "" && j["endedAt"].is_u64()), "{jobs}");
}
