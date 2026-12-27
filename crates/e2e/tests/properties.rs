//! `server.properties` through a real daemon and a fake server. One test only:
//! it sets `CAIRN_HOME` for the process.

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
async fn settings_are_saved_told_or_kept_waiting() {
    let home = std::env::temp_dir().join(format!("cairn proprietà è {}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    std::env::set_var("CAIRN_HOME", &home);
    let _sandbox = Sandbox(home.clone());
    cairn(&["daemon", "start"]);
    let id = cairn(&["create", "mc", "--", FAKE]);
    let mut client = Client::connect("e2e").await.unwrap();
    let port = 20000 + ((std::process::id() + 13) % 20000) as u16;
    let server = json!({ "provider": "vanilla", "version": "26.3", "build": null, "javaId": "x",
        "memoryMb": 2048, "port": port, "lan": false });
    rusqlite::Connection::open(home.join("cairn.db"))
        .unwrap()
        .execute("UPDATE instance SET server_json = ?1", [server.to_string()])
        .unwrap();
    let file = home.join("instances").join(&id).join("server.properties");
    let read = || fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        format!("# mio\nmotd=Ciao\ndifficulty=easy\nmod-key=1\nserver-ip=127.0.0.1\nserver-port={port}\n"),
    )
    .unwrap();
    let target = json!({ "instanceId": id });
    let set = |changes: Value| json!({ "instanceId": id, "changes": changes });

    // Off: checked together, saved in place, with the comment kept.
    let mixed = set(json!({ "motd": "Città", "view-distance": "99" }));
    assert!(client.call("properties.set", mixed).await.is_err() && read().contains("motd=Ciao"));
    for bad in [json!({ "server-port": "1" }), json!({ "pvp": "true" }), json!({ "typo": "1" })] {
        assert!(client.call("properties.set", set(bad)).await.is_err());
    }
    client.call("properties.set", set(json!({ "motd": "Città", "mod-key": "2" }))).await.unwrap();
    assert!(read().starts_with("# mio\nmotd=Citt\\u00E0\ndifficulty=easy\nmod-key=2\n"), "{}", read());

    // Going offline changes who the players are: it wants a clear yes.
    let offline = json!({ "online-mode": "false" });
    let refused = client.call("properties.set", set(offline.clone())).await.unwrap_err();
    assert!(format!("{refused:#}").contains("identità"));
    let mut sure = set(offline);
    sure["identities"] = json!(true);
    client.call("properties.set", sure).await.unwrap();
    let report = client.call("access.check", target.clone()).await.unwrap();
    assert_eq!(report[0]["title"], "Account non verificati");

    // On: told through the console and believed only when the server says so.
    client.call("properties.setLive", json!({ "instanceId": id, "enabled": true })).await.unwrap();
    client.call("instance.start", target.clone()).await.unwrap();
    assert!(read().contains("management-server-host=127.0.0.1\n"));
    let changes = json!({ "difficulty": "normal", "white-list": "true", "max-players": "7" });
    let told = client.call("properties.set", set(changes)).await.unwrap();
    assert_eq!(
        (&told["difficulty"]["state"], &told["white-list"]["state"]),
        (&json!("live"), &json!("live"))
    );
    assert_eq!(told["max-players"]["state"], "restart");
    let deaf = client.call("properties.set", set(json!({ "difficulty": "hard" }))).await.unwrap();
    assert_eq!(deaf["difficulty"]["state"], "restart");
    assert!(deaf["difficulty"]["problem"].as_str().unwrap().contains("non ha confermato"));

    let view = client.call("properties.get", target.clone()).await.unwrap();
    let one =
        |key: &str| view["properties"].as_array().unwrap().iter().find(|p| p["key"] == key).unwrap().clone();
    let difficulty = one("difficulty");
    assert_eq!(
        (&difficulty["active"], &difficulty["saved"], &difficulty["pending"]),
        (&json!("normal"), &json!("easy"), &json!("hard"))
    );
    assert!(!view.to_string().contains("management-server-secret"));

    // Something else rewrites the file, as the game does: nothing is lost.
    fs::write(&file, read().replace("mod-key=2", "mod-key=3")).unwrap();
    client.call("properties.forget", json!({ "instanceId": id, "key": "white-list" })).await.unwrap();
    client.call("instance.stop", target.clone()).await.unwrap();
    stopped(&mut client, &target).await;
    client.call("properties.setLive", json!({ "instanceId": id, "enabled": false })).await.unwrap();
    client.call("instance.start", target.clone()).await.unwrap();
    let text = read();
    for line in ["difficulty=hard\n", "max-players=7\n", "mod-key=3\n", "management-server-enabled=false\n"] {
        assert!(text.contains(line), "{line} not in {text}");
    }
    assert!(!text.contains("white-list"));
    client.call("instance.stop", target.clone()).await.unwrap();
    stopped(&mut client, &target).await;
}
