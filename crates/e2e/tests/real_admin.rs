//! The plugin, live settings, Arnis's worlds and Live One World on real
//! Minecraft servers. Downloads several hundred MB and accepts the EULA:
//!
//! CAIRN_ACCEPT_EULA=1 cargo test -p cairn-e2e --test real_admin -- --ignored --nocapture
//!
//! `CAIRN_REAL_VERSION` chooses Minecraft (26.3 when absent), `CAIRN_E2E_VAULT` a
//! folder with downloads to start from.

use cairn_client::Client;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const FAKE: &str = env!("CARGO_BIN_EXE_fakeserver");

/// `CAIRN_HOME` belongs to the whole process.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Sandbox {
    home: PathBuf,
    client: Client,
}

fn cairn(args: &[&str]) {
    let cli = PathBuf::from(FAKE).with_file_name(format!("cairn{}", std::env::consts::EXE_SUFFIX));
    let output = Command::new(cli).args(args).stdin(Stdio::null()).output().unwrap();
    assert!(output.status.success(), "cairn {args:?}: {}", String::from_utf8_lossy(&output.stderr));
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::panic::catch_unwind(|| cairn(&["daemon", "stop"]));
        std::thread::sleep(Duration::from_secs(2));
        let _ = fs::remove_dir_all(&self.home);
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

fn version() -> String {
    std::env::var("CAIRN_REAL_VERSION").unwrap_or_else(|_| "26.3".into())
}

/// A free port: other servers may be on.
fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
}

impl Sandbox {
    async fn new(name: &str) -> Self {
        assert_eq!(std::env::var("CAIRN_ACCEPT_EULA").as_deref(), Ok("1"), "set CAIRN_ACCEPT_EULA=1");
        let home = std::env::temp_dir().join(format!("cairn vero è {name} {}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        std::env::set_var("CAIRN_HOME", &home);
        if let Some(kept) = std::env::var_os("CAIRN_E2E_VAULT") {
            copy(Path::new(&kept), &home.join("vault"));
        }
        cairn(&["daemon", "start"]);
        Sandbox { home, client: Client::connect("e2e").await.unwrap() }
    }

    async fn call(&mut self, method: &str, params: Value) -> Value {
        self.client.call(method, params.clone()).await.unwrap_or_else(|e| panic!("{method} {params}: {e:#}"))
    }

    async fn run(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let started = self.client.call(method, params).await.map_err(|e| format!("{e:#}"))?;
        loop {
            let job = self.call("job.get", json!({ "jobId": started["jobId"] })).await;
            match job["state"].as_str() {
                Some("running") => tokio::time::sleep(Duration::from_millis(100)).await,
                Some("done") => return Ok(job["result"].clone()),
                _ => return Err(job["error"].as_str().unwrap_or("cancelled").to_owned()),
            }
        }
    }

    async fn server(&mut self, provider: &str, port: u16) -> String {
        let params = json!({ "name": provider, "provider": provider, "version": version(), "memoryMb": 2048,
            "port": port, "acceptEula": true });
        self.run("server.create", params).await.unwrap();
        self.call("instance.list", json!({})).await[0]["id"].as_str().unwrap().to_owned()
    }

    async fn logs(&mut self, id: &str) -> String {
        let logs = self.call("instance.logs", json!({ "instanceId": id, "fromOffset": 0 })).await;
        logs.as_object().map_or_else(|| logs.to_string(), |o| o.values().map(|v| v.to_string()).collect())
    }

    async fn wait_log(&mut self, id: &str, needle: &str, seconds: u64) {
        let end = Instant::now() + Duration::from_secs(seconds);
        while !self.logs(id).await.contains(needle) {
            let view = self.call("instance.get", json!({ "instanceId": id })).await;
            let off = view["state"] == "stopped" || view["state"] == "crashed";
            assert!(!off && Instant::now() < end, "no {needle}: {}", self.logs(id).await);
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    async fn stop(&mut self, id: &str) {
        self.call("instance.stop", json!({ "instanceId": id })).await;
        for _ in 0..240 {
            let view = self.call("instance.get", json!({ "instanceId": id })).await;
            if view["state"] == "stopped" {
                assert_eq!(view["exitCode"], 0, "{view}");
                return;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        panic!("the server did not stop: {}", self.logs(id).await);
    }

    /// A small real place, put in the server.
    async fn arnis_world(&mut self, id: &str) {
        let map = json!({ "name": "Bologna", "area": [44.4935, 11.3425, 44.4953, 11.3450],
            "settings": { "threads": 4, "overture": false }, "instanceId": id });
        let made = self.run("map.generate", map).await.unwrap();
        assert_eq!(made["problem"], Value::Null, "{made}");
    }

    async fn plugin(&mut self, id: &str, op: &str, args: Value) -> Value {
        self.call("admin.call", json!({ "instanceId": id, "op": op, "args": args })).await
    }

    /// The states of a region, one for each block.
    async fn blocks(&mut self, id: &str, from: [i64; 3], to: [i64; 3]) -> Vec<String> {
        let read = self.plugin(id, "blocks.read", json!({ "world": "world", "from": from, "to": to })).await;
        let runs = read["runs"].as_array().unwrap();
        let mut all = Vec::new();
        for run in runs.chunks(2) {
            let state = read["palette"][run[0].as_u64().unwrap() as usize].as_str().unwrap();
            all.extend(std::iter::repeat_n(state.to_owned(), run[1].as_u64().unwrap() as usize));
        }
        all
    }
}

fn no_errors(log: &str) {
    for bad in [
        "Encountered an unexpected exception",
        "Failed to load chunk",
        "Couldn't load chunk",
        "Can't keep up! Is the server overloaded? Running 1",
    ] {
        assert!(!log.contains(bad), "{bad}: {log}");
    }
}

#[tokio::test]
#[ignore = "network access and EULA acceptance required"]
async fn the_plugin_on_a_real_paper_with_a_world_from_arnis() {
    let _one = ONE.lock().await;
    let mut s = Sandbox::new("paper").await;
    let port = free_port();
    // Purpur is Paper with more settings: `CAIRN_REAL_PROVIDER=purpur`.
    let provider = std::env::var("CAIRN_REAL_PROVIDER").unwrap_or_else(|_| "paper".into());
    let id = s.server(&provider, port).await;
    let target = json!({ "instanceId": id });
    s.arnis_world(&id).await;
    s.call("admin.install", json!({ "instanceId": id, "enabled": true })).await;
    let all = json!([
        "server.read",
        "worlds.read",
        "players.read",
        "blocks.read",
        "entities.read",
        "settings.write",
        "worlds.write",
        "players.write",
        "blocks.write",
        "entities.write"
    ]);
    s.call("admin.link", json!({ "instanceId": id, "permissions": all })).await;
    s.call("instance.start", target.clone()).await;
    s.wait_log(&id, "Done (", 300).await;
    let mut status = Value::Null;
    for _ in 0..100 {
        status = s.call("admin.status", target.clone()).await;
        if status["connected"].is_object() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(status["connected"].is_object(), "{status} {}", s.logs(&id).await);
    let about = s.plugin(&id, "server.status", json!({})).await;
    println!("{about}");
    assert!(
        about["server"].as_str().unwrap().to_lowercase() == provider
            && about["minecraft"] == version()
            && about["onlineMode"] == true
    );

    // The land is Arnis's, whole around the spawn, and the game did not make it again.
    let worlds = s.plugin(&id, "worlds.list", json!({})).await;
    let main = worlds.as_array().unwrap().iter().find(|w| w["main"] == true).unwrap().clone();
    println!("{main}");
    let spawn: Vec<i64> =
        main["spawn"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as i64).collect();
    let [x, y, z] = spawn[..] else { panic!("{main}") };
    let around = s.blocks(&id, [x - 8, y - 6, z - 8], [x + 8, y + 6, z + 8]).await;
    let mut kinds: Vec<&String> = around.iter().collect();
    kinds.sort();
    kinds.dedup();
    println!("around the spawn: {kinds:?}");
    assert!(!around.iter().any(String::is_empty) && kinds.len() > 2, "{kinds:?}");

    // The world.
    let day = json!({ "world": "world", "time": 6000, "weather": "rain", "difficulty": "hard",
        "spawn": [x, y, z], "borderSize": 5000 });
    let now = s.plugin(&id, "world.set", day).await;
    assert!(
        now["weather"] == "rain" && now["difficulty"] == "hard" && now["border"]["size"] == 5000.0,
        "{now}"
    );
    let rules = s.plugin(&id, "world.rules", json!({ "world": "world" })).await;
    println!("{} rules", rules.as_object().unwrap().len());
    let clock = rules.as_object().unwrap().keys().find(|k| {
        let k = k.to_ascii_lowercase();
        k.ends_with("dodaylightcycle") || k.ends_with("advance_time")
    });
    let clock = clock.unwrap_or_else(|| panic!("no rule for the time: {rules}")).clone();
    let rules =
        s.plugin(&id, "world.rule", json!({ "world": "world", "rule": clock, "value": "false" })).await;
    assert_eq!(rules[&clock], false);
    let wrong = json!({ "instanceId": id, "op": "world.rule", "args": { "world": "world", "rule": "nonsense", "value": "1" } });
    assert!(s.client.call("admin.call", wrong).await.is_err());
    s.plugin(&id, "world.save", json!({ "world": "world" })).await;

    // Settings: the server says they are in force.
    let changes = json!({ "difficulty": "normal", "max-players": "7", "motd": "Città §aviva", "view-distance": "6",
        "simulation-distance": "5", "gamemode": "creative" });
    let told = s.call("properties.set", json!({ "instanceId": id, "changes": changes })).await;
    println!("{told}");
    for (key, outcome) in told.as_object().unwrap() {
        assert_eq!(outcome["state"], "live", "{key} {told}");
    }

    // Blocks: looked at, changed and put back.
    let (from, to) = ([x + 2, y + 20, z + 2], [x + 21, y + 24, z + 21]);
    let before = s.blocks(&id, from, to).await;
    let fill = |op: &str, state: &str, from: [i64; 3], to: [i64; 3]| json!({ "instanceId": id, "op": op, "args": { "world": "world", "from": from, "to": to, "state": state } });
    let seen = s.run("admin.run", fill("blocks.preview", "minecraft:oak_planks", from, to)).await.unwrap();
    assert_eq!(s.blocks(&id, from, to).await, before, "a preview changes nothing");
    let done = s.run("admin.run", fill("blocks.apply", "minecraft:oak_planks", from, to)).await.unwrap();
    assert_eq!(seen["changed"], done["changed"], "{seen} {done}");
    assert!(s.blocks(&id, from, to).await.iter().all(|b| b == "minecraft:oak_planks"));

    // Somebody else's block, and a chest with something in it, stay.
    // Commands reach only loaded land, and nobody is here to load it.
    let command = |line: String| json!({ "instanceId": id, "line": line });
    s.call("instance.command", command(format!("forceload add {} {} {} {}", x - 32, z - 32, x + 32, z + 32)))
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let [cx, cy, cz] = [x + 5, y + 22, z + 5];
    s.call("instance.command", command(format!("setblock {} {cy} {cz} minecraft:gold_block", cx + 1))).await;
    s.call("instance.command", command(format!("setblock {cx} {cy} {cz} minecraft:chest"))).await;
    s.call(
        "instance.command",
        command(format!("item replace block {cx} {cy} {cz} container.0 with minecraft:diamond 3")),
    )
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let over = s
        .run("admin.run", fill("blocks.apply", "minecraft:stone", [cx, cy, cz], [cx, cy, cz]))
        .await
        .unwrap();
    assert_eq!((&over["changed"], &over["keptContainers"]), (&json!(0), &json!(1)), "{over}");
    let undo = |edit: &Value| json!({ "instanceId": id, "op": "blocks.undo", "args": { "editId": edit } });
    let undone = s.run("admin.run", undo(&done["editId"])).await.unwrap();
    println!("undone: {undone}");
    let after = s.blocks(&id, from, to).await;
    let left: Vec<_> = after.iter().zip(&before).filter(|(a, b)| a != b).map(|(a, _)| a.clone()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(
        left.iter().any(|b| b == "minecraft:gold_block")
            && left.iter().any(|b| b.starts_with("minecraft:chest"))
    );
    s.call("instance.command", command(format!("data get block {cx} {cy} {cz} Items"))).await;
    s.wait_log(&id, "minecraft:diamond", 10).await;

    // A big edit must not stop the game.
    let (from, to) = ([x - 40, y + 30, z - 40], [x + 39, y + 60, z + 39]);
    let big = s.run("admin.run", fill("blocks.apply", "minecraft:glass", from, to)).await.unwrap();
    let load = s.plugin(&id, "server.status", json!({})).await;
    println!("{} blocks, mspt {}", big["changed"], load["mspt"]);
    let undone = s.run("admin.run", undo(&big["editId"])).await.unwrap();
    assert_eq!(undone["changed"], big["changed"]);

    // Animals: one with a name is somebody's.
    s.call("instance.command", command(format!("summon minecraft:pig {x} {} {z}", y + 30))).await;
    let named = format!("summon minecraft:pig {x} {} {z} {{CustomName:\"Rosa\"}}", y + 30);
    s.call("instance.command", command(named)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut region =
        json!({ "world": "world", "from": [x - 30, y - 30, z - 30], "to": [x + 30, y + 60, z + 30] });
    let there = s.plugin(&id, "entities.list", region.clone()).await;
    println!("{} creatures", there["total"]);
    region["types"] = json!(["minecraft:pig"]);
    let gone = s.plugin(&id, "entities.remove", region).await;
    assert!(gone["removed"].as_u64() >= Some(1) && gone["kept"].as_u64() >= Some(1), "{gone} {there}");

    let access =
        s.plugin(&id, "access.set", json!({ "list": "whitelist", "name": "jeb_", "on": true })).await;
    assert_eq!(access["whitelist"], json!(["jeb_"]));

    let log = s.logs(&id).await;
    no_errors(&log);
    s.stop(&id).await;
    let log = s.logs(&id).await;
    for line in log
        .split("\",\"")
        .filter(|l| l.contains("ERROR]") || l.contains("Exception") || l.contains("deprecat"))
    {
        println!("log: {line}");
    }
    assert!(!log.contains("Error occurred while") && !log.contains("dev.cairn.admin."), "{log}");

    // The game wrote its own values on the way out: Cairn's come back with the next start.
    s.call("instance.start", target.clone()).await;
    let mut about = Value::Null;
    for _ in 0..300 {
        let status = json!({ "instanceId": id, "op": "server.status", "args": {} });
        if let Ok(answer) = s.client.call("admin.call", status).await {
            about = answer;
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert_eq!(about["maxPlayers"], 7, "{about}");
    let worlds = s.plugin(&id, "worlds.list", json!({})).await;
    let main = worlds.as_array().unwrap().iter().find(|w| w["main"] == true).unwrap().clone();
    assert!(main["viewDistance"] == 6 && main["difficulty"] == "normal", "{main}");
    assert_eq!(main["border"]["size"], 5000.0);
    s.stop(&id).await;
}

#[tokio::test]
#[ignore = "network access and EULA acceptance required"]
async fn a_real_vanilla_takes_settings_while_it_runs() {
    let _one = ONE.lock().await;
    let mut s = Sandbox::new("vanilla").await;
    let port = free_port();
    let id = s.server("vanilla", port).await;
    let target = json!({ "instanceId": id });
    s.arnis_world(&id).await;
    s.call("properties.setLive", json!({ "instanceId": id, "enabled": true })).await;
    s.call("instance.start", target.clone()).await;
    s.wait_log(&id, "Done (", 300).await;
    let mut view = Value::Null;
    for _ in 0..100 {
        view = s.call("properties.get", target.clone()).await;
        if view["management"]["connected"] == true {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(view["management"]["connected"], true, "{} {}", view["management"], s.logs(&id).await);
    let changes = json!({ "difficulty": "hard", "max-players": "7", "motd": "Città viva", "view-distance": "6",
        "spawn-protection": "3", "white-list": "true" });
    let told = s.call("properties.set", json!({ "instanceId": id, "changes": changes })).await;
    println!("{told}");
    for (key, outcome) in told.as_object().unwrap() {
        assert_eq!(outcome["state"], "live", "{key} {told}");
    }
    let view = s.call("properties.get", target.clone()).await;
    let difficulty =
        view["properties"].as_array().unwrap().iter().find(|p| p["key"] == "difficulty").unwrap();
    assert_eq!(difficulty["active"], "hard", "{difficulty}");
    let log = s.logs(&id).await;
    no_errors(&log);
    s.stop(&id).await;
}

#[tokio::test]
#[ignore = "network access and EULA acceptance required"]
async fn arnis_plays_live() {
    let _one = ONE.lock().await;
    let mut s = Sandbox::new("vivo").await;
    let live = json!({ "name": "Vivo", "version": version(), "port": free_port(), "acceptEula": true, "viewDistance": 5,
        "map": { "spawn": [44.4942, 11.3437], "settings": { "threads": 4, "overture": false } } });
    let made = s.run("live.create", live).await.unwrap();
    let id = made["id"].as_str().unwrap().to_owned();
    s.call("instance.start", json!({ "instanceId": id })).await;
    s.wait_log(&id, "[live] Ready!", 400).await;
    // It lists itself in our folder, not in the player's own game.
    let folder = s.home.join("instances").join(&id);
    assert!(folder.join("live-server/servers.dat").is_file());
    tokio::time::sleep(Duration::from_secs(5)).await;
    s.stop(&id).await;
    println!(
        "{}",
        s.logs(&id).await.replace("\\n", "\n").lines().rev().take(15).collect::<Vec<_>>().join("\n")
    );
    let worlds = s.call("world.list", json!({})).await;
    println!("{worlds}");
    assert!(folder.join("world/level.dat").is_file());

    // On again, on the land already made.
    s.call("instance.start", json!({ "instanceId": id })).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    s.wait_log(&id, "Starting the Minecraft", 120).await;
    tokio::time::sleep(Duration::from_secs(15)).await;
    s.stop(&id).await;
}
