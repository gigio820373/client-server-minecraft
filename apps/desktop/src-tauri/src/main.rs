//! Thin bridge between the WebView and `cairnd`. The daemon token stays on the
//! Rust side; closing the window only hides it, and servers belong to the daemon.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cairn_client::Client;
use serde_json::Value;
use std::time::Duration;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};

const CLIENT: &str = concat!("desktop/", env!("CARGO_PKG_VERSION"));

/// Everything the WebView may ask for. Notably absent: `instance.create`, which
/// runs an arbitrary program and is reserved to the CLI.
const METHODS: &[&str] = &[
    "system.info",
    "catalog.providers",
    "catalog.versions",
    "compose.validate",
    "server.create",
    "job.get",
    "job.cancel",
    "job.list",
    "instance.list",
    "instance.start",
    "instance.stop",
    "instance.kill",
    "instance.delete",
    "instance.command",
    "instance.logs",
    "instance.setNetwork",
    "instance.drift",
    "tuner.get",
    "tuner.set",
    "instance.resolveDrift",
    "instance.audit",
    "share.status",
    "share.setCrossplay",
    "share.setBedrock",
    "share.setPlayit",
    "helper.get",
    "helper.set",
    "world.fromMap",
    "world.map",
    "live.create",
    "map.generate",
    "map.options",
    "map.check",
    "map.setToken",
    "map.tile",
    "map.search",
    "map.relief",
    "map.drawings",
    "map.save",
    "map.delete",
    "map.saveProfile",
    "map.deleteProfile",
    "world.list",
    "world.import",
    "world.export",
    "world.duplicate",
    "world.fromBackup",
    "world.attach",
    "world.detach",
    "world.fresh",
    "world.check",
    "world.open",
    "world.rename",
    "world.trash",
    "world.untrash",
    "world.purge",
    "link.get",
    "link.set",
    "link.newCode",
    "remote.get",
    "remote.connect",
    "remote.disconnect",
    "remote.pair",
    "remote.unlink",
    "remote.options",
    "storage.get",
    "storage.clean",
    "access.check",
    "admin.status",
    "admin.install",
    "admin.link",
    "admin.revoke",
    "admin.call",
    "admin.run",
    "admin.paste",
    "admin.log",
    "properties.get",
    "properties.set",
    "properties.forget",
    "properties.setLive",
    "files.list",
    "files.read",
    "files.write",
    "bots.status",
    "bots.install",
    "bots.setMode",
    "bots.start",
    "bots.stop",
    "share.checkRouter",
    "share.openRouter",
    "share.closeRouter",
    "share.saveAddress",
    "modpack.inspect",
    "modpack.create",
    "modpack.setCurseforgeKey",
    "instance.mods",
    "instance.setMod",
    "backup.list",
    "backup.create",
    "backup.restore",
    "backup.delete",
    "backup.verify",
    "backup.setPolicy",
    "instance.diagnose",
    "instance.metrics",
    "instance.setMemory",
    "instance.setPort",
];

/// One connection per request, so a slow catalogue call blocks nothing else.
#[tauri::command]
async fn rpc(method: String, params: Value) -> Result<Value, String> {
    if !METHODS.contains(&method.as_str()) {
        return Err(format!("method '{method}' is not available to the interface"));
    }
    async {
        let mut client = Client::connect(CLIENT).await?;
        client.call(&method, params).await
    }
    .await
    .map_err(|e: anyhow::Error| format!("{e:#}"))
}

/// Opens the pages of the bot set-up in the system browser, and nothing else.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    const ALLOWED: &[&str] = &[
        "https://t.me/",
        "https://playit.gg/",
        "https://ko-fi.com/gigiogi820373",
        "https://discord.com/",
        "https://github.com/louis-e/arnis",
        "https://www.openstreetmap.org/",
        "https://tiles.arnisproject.com/entries/v1/TERMS.txt",
        "https://aka.ms/MinecraftEULA",
    ];
    let plain = url.bytes().all(|b| b.is_ascii_alphanumeric() || b":/.?=&_-@".contains(&b));
    if !plain || !ALLOWED.iter().any(|prefix| url.starts_with(prefix)) {
        return Err("link not allowed".into());
    }
    #[cfg(windows)]
    let mut command = {
        let mut command = std::process::Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("/usr/bin/open");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(url).spawn().map(drop).map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_daemon() -> Result<(), String> {
    cairn_client::ensure_daemon(CLIENT).await.map(drop).map_err(|e| format!("{e:#}"))
}

/// Forwards daemon events to the WebView, reconnecting for as long as we run.
async fn forward_events(app: AppHandle) {
    loop {
        let session: anyhow::Result<()> = async {
            let mut client = Client::connect(CLIENT).await?;
            client.subscribe(&["instance.state", "instance.log", "job.progress", "gap"]).await?;
            app.emit("daemon-connection", true)?;
            loop {
                let event = client.next_event().await?;
                app.emit("daemon-event", event)?;
            }
        }
        .await;
        if session.is_err() {
            let _ = app.emit("daemon-connection", false);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit("window-visible", true);
    }
}

fn tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Apri Cairn", true, None::<&str>)?;
    let keep = MenuItem::with_id(app, "quit", "Esci (i server restano accesi)", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Ferma i server ed esci", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &keep, &stop])?;
    let mut builder = TrayIconBuilder::new()
        .tooltip("Cairn")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "quit" => app.exit(0),
            "stop" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    // The daemon finishes stopping the servers on its own.
                    if let Ok(mut client) = Client::connect(CLIENT).await {
                        let _ = client.call("system.shutdown", Value::Null).await;
                    }
                    app.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = event {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)))
        .invoke_handler(tauri::generate_handler![rpc, start_daemon, open_link])
        .setup(|app| {
            tray(app)?;
            tauri::async_runtime::spawn(forward_events(app.handle().clone()));
            Ok(())
        })
        .on_window_event(|window, event| {
            // The tray keeps the app reachable.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                // The page rests until the window is back.
                let _ = window.emit("window-visible", false);
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to start the desktop app");
}
