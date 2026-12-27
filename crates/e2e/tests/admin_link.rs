//! The engine against the plugin's real protocol, with land that exists only in
//! memory instead of Minecraft. Needs Java 21 and the plugin's test classes:
//!
//! (cd plugin && ./gradlew stub)
//! cargo test -p cairn-e2e --test admin_link -- --ignored

use cairn_client::Client;
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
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

struct Stub(std::process::Child);

impl Drop for Stub {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts the protocol in a folder that is the plugin's own.
fn stub(folder: &std::path::Path) -> Stub {
    let build = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugin/build/stub.classpath");
    let classpath = fs::read_to_string(build).expect("run ./gradlew stub in plugin/ first");
    let java = std::env::var_os("JAVA_HOME").map_or("java".into(), |h| PathBuf::from(h).join("bin/java"));
    let command = Command::new(java)
        .args(["-cp", &classpath, "dev.cairn.admin.Stub"])
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn();
    Stub(command.unwrap())
}

/// Follows a job to its end: its result, or its error.
async fn run(client: &mut Client, method: &str, params: Value) -> Result<Value, String> {
    let started = client.call(method, params).await.map_err(|e| format!("{e:#}"))?;
    follow(client, &started["jobId"]).await
}

async fn follow(client: &mut Client, id: &Value) -> Result<Value, String> {
    for _ in 0..800 {
        let job = client.call("job.get", json!({ "jobId": id })).await.unwrap();
        match job["state"].as_str() {
            Some("running") => tokio::time::sleep(Duration::from_millis(25)).await,
            Some("done") => return Ok(job["result"].clone()),
            _ => return Err(job["error"].as_str().unwrap_or("cancelled").to_owned()),
        }
    }
    panic!("the job did not finish");
}

async fn stopped(client: &mut Client, target: &Value) {
    for _ in 0..200 {
        if client.call("instance.get", target.clone()).await.unwrap()["state"] == "stopped" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the server did not stop");
}

#[tokio::test]
#[ignore = "needs Java 21 and ./gradlew stub"]
async fn the_engine_and_the_plugin_understand_each_other() {
    let home = std::env::temp_dir().join(format!("cairn plugin è {}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    std::env::set_var("CAIRN_HOME", &home);
    let _sandbox = Sandbox(home.clone());
    cairn(&["daemon", "start"]);
    let id = cairn(&["create", "mc", "--", FAKE]);
    let mut client = Client::connect("e2e").await.unwrap();
    let port = 20000 + ((std::process::id() + 29) % 20000) as u16;
    let become_a = |provider: &str| {
        let server = json!({ "provider": provider, "version": "26.3", "build": null, "javaId": "x",
            "memoryMb": 2048, "port": port, "lan": false });
        rusqlite::Connection::open(home.join("cairn.db"))
            .unwrap()
            .execute("UPDATE instance SET server_json = ?1", [server.to_string()])
            .unwrap();
    };
    let folder = home.join("instances").join(&id);
    fs::write(folder.join("server.properties"), format!("server-ip=127.0.0.1\nserver-port={port}\n"))
        .unwrap();
    let target = json!({ "instanceId": id });
    let install = json!({ "instanceId": id, "enabled": true });

    become_a("vanilla");
    assert_eq!(client.call("admin.status", target.clone()).await.unwrap()["supported"], false);
    assert!(client.call("admin.install", install.clone()).await.is_err());
    become_a("paper");
    assert!(client.call("admin.link", target.clone()).await.is_err(), "a link without a plugin");
    client.call("admin.install", install).await.unwrap();
    client.call("admin.link", target.clone()).await.unwrap();
    let link = folder.join("plugins/CairnAdmin/link.json");
    let first = fs::read_to_string(&link).unwrap();
    client.call("instance.start", target.clone()).await.unwrap();
    assert_ne!(first, fs::read_to_string(&link).unwrap(), "every run has its own key");

    let _stub = stub(&folder.join("plugins/CairnAdmin"));
    let mut status = Value::Null;
    for _ in 0..200 {
        status = client.call("admin.status", target.clone()).await.unwrap();
        if status["connected"].is_object() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        status["connected"]["capabilities"].as_array().unwrap().contains(&json!("blocks.apply")),
        "{status}"
    );
    assert_eq!(status["connected"]["proof"], Value::Null);

    // Quick operations, and one the usual permissions leave out.
    let call = |op: &str, args: Value| json!({ "instanceId": id, "op": op, "args": args });
    assert_eq!(client.call("admin.call", call("server.status", json!({}))).await.unwrap()["server"], "Paper");
    let refused = client.call("admin.call", call("inventory.set", json!({}))).await.unwrap_err();
    assert!(format!("{refused:#}").contains("inventories.write"), "{refused:#}");
    let told = json!({ "instanceId": id, "changes": { "max-players": "7" } });
    let told = client.call("properties.set", told).await.unwrap();
    assert_eq!(told["max-players"]["state"], "live");

    // A structure goes in, piece by piece, and comes out again.
    let size = 60 * 30 * 30;
    let schem = home.join("casa.schem");
    write_schem(&schem, [60, 30, 30]);
    let paste = json!({ "instanceId": id, "world": "world", "at": [0, 64, 0], "source": { "path": schem } });
    let started = client.call("admin.paste", paste).await.unwrap();
    let done = follow(&mut client, &started["jobId"]).await.unwrap();
    assert_eq!((&done["changed"], &done["size"]), (&json!(size), &json!([60, 30, 30])));
    let block = || call("block.get", json!({ "x": 59 }));
    assert_eq!(client.call("admin.call", block()).await.unwrap(), "minecraft:stone");

    // Stopped halfway, what was undone so far is kept as an edit of its own.
    let undo = |edit: &Value| call("blocks.undo", json!({ "editId": edit }));
    let started = client.call("admin.run", undo(&done["editId"])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    client.call("job.cancel", json!({ "jobId": started["jobId"] })).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let undone = run(&mut client, "admin.run", undo(&done["editId"])).await.unwrap();
    assert!(undone["changed"].as_u64().unwrap() < size, "{undone}");
    assert_eq!(client.call("admin.call", block()).await.unwrap(), "minecraft:air");
    assert!(run(&mut client, "admin.run", undo(&done["editId"])).await.is_err());

    let log = client.call("admin.log", target.clone()).await.unwrap().to_string();
    assert!(log.contains("CANCELLED") && log.contains("forbidden") && log.contains("blocks.undo"), "{log}");

    // Taking the key away works while the server is on.
    client.call("admin.revoke", target.clone()).await.unwrap();
    assert!(client.call("admin.call", call("server.status", json!({}))).await.is_err());
    for _ in 0..100 {
        if !folder.join("plugins/CairnAdmin/port").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!folder.join("plugins/CairnAdmin/port").exists());
    client.call("instance.stop", target.clone()).await.unwrap();
    stopped(&mut client, &target).await;
}

/// A solid block of stone.
fn write_schem(path: &std::path::Path, [x, y, z]: [i16; 3]) {
    use fastnbt::Value as Nbt;
    use std::io::Write;
    let cells = x as usize * y as usize * z as usize;
    let palette = Nbt::Compound([("minecraft:stone".to_owned(), Nbt::Int(0))].into());
    let root = Nbt::Compound(
        [
            ("Width".to_owned(), Nbt::Short(x)),
            ("Height".to_owned(), Nbt::Short(y)),
            ("Length".to_owned(), Nbt::Short(z)),
            ("Palette".to_owned(), palette),
            ("BlockData".to_owned(), Nbt::ByteArray(fastnbt::ByteArray::new(vec![0; cells]))),
        ]
        .into(),
    );
    let mut out = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), flate2::Compression::fast());
    out.write_all(&fastnbt::to_bytes(&root).unwrap()).unwrap();
    out.finish().unwrap();
}
