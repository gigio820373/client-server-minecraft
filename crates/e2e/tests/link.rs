//! What a phone may ask through the encrypted link. One test only: it sets
//! `CAIRN_HOME` for the process.

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm,
};
use cairn_client::Client;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const FAKE: &str = env!("CARGO_BIN_EXE_fakeserver");

fn cairn(args: &[&str]) -> std::process::Output {
    let cli = PathBuf::from(FAKE).with_file_name(format!("cairn{}", std::env::consts::EXE_SUFFIX));
    Command::new(cli).args(args).stdin(Stdio::null()).output().unwrap()
}

struct Sandbox(PathBuf);

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = cairn(&["daemon", "stop"]);
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Phone {
    code: String,
    port: u16,
    sent: u32,
}

impl Phone {
    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new(&Sha256::digest(format!("cairn-link-1:{}", self.code.replace('-', ""))))
    }

    /// The status line and what came with it.
    fn post(&self, body: &[u8]) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "POST /cairn HTTP/1.1\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
        stream.write_all(body).unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let end = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&all[..end]);
        (head.lines().next().unwrap().to_owned(), all[end + 4..].to_vec())
    }

    fn seal(&mut self, action: &str, id: &str, more: Value) -> (String, Vec<u8>) {
        self.sent += 1;
        let once = format!("{:032x}", self.sent);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        let plain = json!({ "t": now, "n": once, "a": action, "id": id, "m": more }).to_string();
        let mut iv = [0u8; 12];
        iv[..4].copy_from_slice(&self.sent.to_le_bytes());
        let payload = Payload { msg: plain.as_bytes(), aad: b"cairn-req" };
        let text = self.cipher().encrypt(&iv.into(), payload).unwrap();
        (once, [&iv[..], &text].concat())
    }

    fn open(&self, once: &str, sealed: &[u8]) -> Value {
        let (iv, text) = sealed.split_at(12);
        let aad = format!("cairn-res:{once}");
        let plain = self.cipher().decrypt(iv.into(), Payload { msg: text, aad: aad.as_bytes() }).unwrap();
        serde_json::from_slice(&plain).unwrap()
    }

    fn ask(&mut self, action: &str, id: &str, more: Value) -> Value {
        let (once, body) = self.seal(action, id, more);
        let (status, sealed) = self.post(&body);
        assert!(status.contains("200"), "{status}");
        self.open(&once, &sealed)
    }
}

#[tokio::test]
async fn a_phone_asks_for_maps_and_touches_nothing_else() {
    let home = std::env::temp_dir().join(format!("cairn telefono {}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let port = 20000 + ((std::process::id() + 29) % 20000) as u16;
    std::env::set_var("CAIRN_HOME", &home);
    std::env::set_var("CAIRN_LINK_PORT", port.to_string());
    let _sandbox = Sandbox(home.clone());
    assert!(cairn(&["daemon", "start"]).status.success());
    assert!(cairn(&["create", "mc", "--", FAKE]).status.success());
    // Phones see game servers, not any program.
    let server = json!({ "provider": "vanilla", "version": "1.21.4", "build": null, "javaId": "x",
        "memoryMb": 1024, "port": 25999, "lan": false });
    rusqlite::Connection::open(home.join("cairn.db"))
        .unwrap()
        .execute("UPDATE instance SET server_json = ?1", [server.to_string()])
        .unwrap();
    let mut client = Client::connect("e2e").await.unwrap();
    let on = client.call("link.set", json!({ "enabled": true })).await.unwrap();
    assert!(on["error"].is_null(), "{on}");
    client.call("map.saveProfile", json!({ "name": "Neve", "settings": { "winter": true } })).await.unwrap();

    let mut phone = Phone { code: on["code"].as_str().unwrap().to_owned(), port, sent: 0 };
    let list = phone.ask("list", "", Value::Null);
    assert!(
        list["ok"] == true && list["maps"] == true && list["servers"].as_array().unwrap().len() == 1,
        "{list}"
    );
    let profiles = phone.ask("profiles", "", Value::Null);
    assert!(profiles["profiles"].as_array().unwrap().contains(&json!("Neve")), "{profiles}");

    let map = |side: f64, center: [f64; 2], profile: &str| json!({ "name": "Casa", "side": side, "center": center, "profile": profile });
    for bad in [
        map(50.0, [44.0, 11.0], ""),
        map(1.0, [89.0, 11.0], ""),
        map(1.0, [44.0, 11.0], "altro"),
        json!({}),
        Value::Null,
    ] {
        let refused = phone.ask("map", "", bad.clone());
        assert!(refused["ok"] == false && refused["error"].is_string(), "{bad} {refused}");
    }
    // What the computer can do is not what a phone may ask for.
    let server = list["servers"][0]["id"].as_str().unwrap().to_owned();
    for action in ["world.trash", "world.purge", "world.attach", "delete", "admin.call", "map.generate", ""] {
        assert_eq!(phone.ask(action, &server, Value::Null)["ok"], false, "{action}");
    }
    assert_eq!(phone.ask("jobs", "", Value::Null)["jobs"], json!([]));
    assert_eq!(phone.ask("cancel", "1", Value::Null)["ok"], false);
    assert_eq!(client.call("world.list", json!({})).await.unwrap().as_array().map(Vec::len), Some(0));

    // The same message twice, and a message sealed with another code.
    let (once, body) = phone.seal("list", "", Value::Null);
    assert_eq!(phone.open(&once, &phone.post(&body).1)["ok"], true);
    assert_eq!(phone.open(&once, &phone.post(&body).1)["ok"], false);
    let mut stranger = Phone { code: "AAAA-AAAA-AAAA-AAAA".into(), port, sent: 500 };
    let forged = stranger.seal("list", "", Value::Null).1;
    assert!(phone.post(&forged).0.contains("403"));
}
