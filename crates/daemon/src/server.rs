//! JSON-RPC 2.0 over WebSocket framing, over the platform's local transport.

use crate::instances::Manager;
use anyhow::Result;
use cairn_platform::{IpcListener, IpcStream};
use cairn_protocol::rpc::*;
use futures_util::{SinkExt, StreamExt};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::sync::{broadcast::error::RecvError, mpsc};
use tokio_tungstenite::{
    tungstenite::{error::ProtocolError, protocol::WebSocketConfig, Error, Message},
    WebSocketStream,
};

const MAX_MESSAGE: usize = 1024 * 1024;

type Socket = WebSocketStream<Box<dyn IpcStream>>;
/// `Some(detach)` asks the daemon to exit.
type Shutdown = mpsc::Sender<bool>;

pub async fn run(manager: Arc<Manager>, mut listener: Box<dyn IpcListener>, token: String) -> Result<()> {
    let token: Arc<str> = token.into();
    let (shutdown, mut shutdown_rx) = mpsc::channel(1);

    // Dedicated tasks: `accept` and `refresh` must not be cancelled midway.
    tokio::spawn({
        let manager = manager.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                manager.refresh().await;
            }
        }
    });
    tokio::spawn({
        let manager = manager.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if let Err(e) = manager.sample_metrics().await {
                    eprintln!("metrics: {e:#}");
                }
            }
        }
    });
    tokio::spawn({
        let manager = manager.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                if let Err(e) = manager.scheduled_backups().await {
                    eprintln!("scheduled backups: {e:#}");
                }
            }
        }
    });
    tokio::spawn({
        let manager = manager.clone();
        async move {
            loop {
                match listener.accept().await {
                    Ok(stream) => {
                        let (manager, token, shutdown) = (manager.clone(), token.clone(), shutdown.clone());
                        tokio::spawn(async move {
                            if let Err(e) = connection(stream, &manager, &token, shutdown).await {
                                eprintln!("client disconnected: {e:#}");
                            }
                        });
                    }
                    Err(e) => {
                        eprintln!("accept: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        }
    });

    let detach = tokio::select! {
        Some(detach) = shutdown_rx.recv() => detach,
        () = termination_signal() => false,
    };
    manager.finish_copies().await;
    if !detach {
        manager.shutdown().await?;
    }
    // Let the reply to `system.shutdown` reach the client.
    tokio::time::sleep(Duration::from_millis(100)).await;
    Ok(())
}

async fn termination_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
            return;
        }
    }
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

async fn connection(
    stream: Box<dyn IpcStream>,
    manager: &Arc<Manager>,
    token: &str,
    shutdown: Shutdown,
) -> Result<()> {
    let config = WebSocketConfig {
        max_message_size: Some(MAX_MESSAGE),
        max_frame_size: Some(MAX_MESSAGE),
        ..Default::default()
    };
    let handshake = tokio_tungstenite::accept_async_with_config(stream, Some(config));
    let mut socket = tokio::time::timeout(Duration::from_secs(5), handshake).await??;

    // Authentication comes first; anything else closes the connection.
    let Ok(Some(Ok(Message::Text(text)))) = tokio::time::timeout(Duration::from_secs(5), socket.next()).await
    else {
        return Ok(());
    };
    let Ok(request) = serde_json::from_str::<Request>(&text) else { return Ok(()) };
    let accepted = request.method == "session.hello"
        && serde_json::from_value::<HelloParams>(request.params)
            .is_ok_and(|h| h.protocol == PROTOCOL_VERSION && same_secret(&h.token, token));
    if !accepted {
        let error = RpcError::new(UNAUTHORIZED, "invalid token or protocol version");
        return reply(&mut socket, request.id, Err(error)).await;
    }
    reply(&mut socket, request.id, Ok(json!({ "protocol": PROTOCOL_VERSION }))).await?;

    let mut events = manager.subscribe();
    let mut topics: Vec<String> = Vec::new();
    loop {
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<Request>(&text) {
                    Ok(request) => {
                        let id = request.id;
                        let result = dispatch(manager, request, &mut topics, &shutdown).await;
                        reply(&mut socket, id, result).await?;
                    }
                    Err(e) => reply(&mut socket, 0, Err(RpcError::new(PARSE_ERROR, e.to_string()))).await?,
                },
                Some(Ok(Message::Close(_))) | None => return Ok(()),
                Some(Ok(_)) => {}
                // Clients that just exit are not worth a log line.
                Some(Err(Error::Protocol(ProtocolError::ResetWithoutClosingHandshake))) => return Ok(()),
                Some(Err(e)) => return Err(e.into()),
            },
            event = events.recv() => {
                let event = match event {
                    Ok(event) if topics.contains(&event.topic) => event,
                    Ok(_) => continue,
                    // Slow client: tell it to re-read the log from disk.
                    Err(RecvError::Lagged(missed)) => Event { topic: "gap".into(), seq: 0, data: json!({ "missed": missed }) },
                    Err(RecvError::Closed) => return Ok(()),
                };
                let note = Notification { jsonrpc: "2.0".into(), method: "event".into(), params: event };
                socket.send(Message::Text(serde_json::to_string(&note)?)).await?;
            }
        }
    }
}

async fn reply(socket: &mut Socket, id: u64, result: Result<Value, RpcError>) -> Result<()> {
    let (result, error) = match result {
        Ok(value) => (Some(value), None),
        Err(error) => (None, Some(error)),
    };
    let response = Response { jsonrpc: "2.0".into(), id, result, error };
    socket.send(Message::Text(serde_json::to_string(&response)?)).await?;
    Ok(())
}

/// Compares without leaking the matching prefix length through timing.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn parse<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    serde_json::from_value(params).map_err(|e| RpcError::new(INVALID_PARAMS, e.to_string()))
}

fn app<T: serde::Serialize>(result: Result<T>) -> Result<Value, RpcError> {
    let value = result.map_err(|e| RpcError::new(APP_ERROR, format!("{e:#}")))?;
    serde_json::to_value(value).map_err(|e| RpcError::new(APP_ERROR, e.to_string()))
}

/// The answer of everything that goes on after the call returns.
fn job(started: Result<u64>) -> Result<Value, RpcError> {
    app(started.map(|id| json!({ "jobId": id })))
}

async fn dispatch(
    manager: &Arc<Manager>,
    request: Request,
    topics: &mut Vec<String>,
    shutdown: &Shutdown,
) -> Result<Value, RpcError> {
    let params = request.params;
    match request.method.as_str() {
        "system.info" => app(manager.info()),
        "system.shutdown" => {
            let p: ShutdownParams = if params.is_null() { Default::default() } else { parse(params)? };
            // A second request while shutting down is harmless.
            let _ = shutdown.try_send(p.detach);
            Ok(Value::Null)
        }
        "instance.create" => app(manager.create(parse(params)?).await),
        "instance.list" => app(manager.list().await),
        "instance.get" => app(manager.view(&parse::<IdParams>(params)?.instance_id).await),
        "instance.start" => app(manager.start(&parse::<IdParams>(params)?.instance_id).await),
        "instance.stop" => app(manager.stop(&parse::<IdParams>(params)?.instance_id).await),
        "instance.kill" => app(manager.kill(&parse::<IdParams>(params)?.instance_id).await),
        "instance.delete" => app(manager.delete(&parse::<IdParams>(params)?.instance_id).await),
        "instance.command" => {
            let p: CommandParams = parse(params)?;
            app(manager.command(&p.instance_id, p.line).await)
        }
        "instance.logs" => {
            let p: LogsParams = parse(params)?;
            app(manager.logs(&p.instance_id, p.from_offset).await)
        }
        "catalog.providers" => app(Ok(cairn_providers::IDS)),
        "catalog.versions" => app(manager.versions(&parse::<VersionsParams>(params)?.provider).await),
        "instance.setNetwork" => {
            let p: SetNetworkParams = parse(params)?;
            app(manager.set_network(&p.instance_id, p.lan).await)
        }
        "share.status" => app(manager.share_status(&parse::<IdParams>(params)?.instance_id).await),
        "share.checkRouter" => {
            let p: CheckRouterParams = parse(params)?;
            app(manager.check_router(&p.instance_id, p.ask_public_ip).await)
        }
        "share.setCrossplay" => {
            let params: CrossplayParams = parse(params)?;
            app(manager.set_crossplay(&params.instance_id, params.enabled).await)
        }
        "share.setPlayit" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Params {
                instance_id: String,
                enabled: bool,
            }
            let p = parse::<Params>(params)?;
            app(manager.set_playit(&p.instance_id, p.enabled).await)
        }
        "share.setBedrock" => {
            let params: CrossplayParams = parse(params)?;
            app(manager.set_bedrock(&params.instance_id, params.enabled).await)
        }
        "helper.get" => app(manager.helper_status(&parse::<IdParams>(params)?.instance_id)),
        "helper.set" => {
            let params: CrossplayParams = parse(params)?;
            app(manager.set_helper(&params.instance_id, params.enabled).await)
        }
        // The same thing: the older name is what the Mac app calls.
        "world.fromMap" | "map.generate" => job(manager.map_job(parse(params)?).await),
        "map.options" => app(Ok(manager.map_options())),
        "map.check" => app(manager.map_check(&parse(params)?)),
        "map.tile" => app(manager.map_tile(parse(params)?).await),
        "map.search" => app(manager.map_search(params["words"].as_str().unwrap_or_default()).await),
        "map.relief" => app(manager.map_relief(parse(params["area"].clone())?).await),
        "map.setToken" => app(manager.set_mapillary_token(&parse::<KeyParams>(params)?.key)),
        "map.drawings" => app(Ok(manager.map_drawings())),
        "map.save" => app(manager.map_save(parse(params)?)),
        "map.delete" => app(manager.map_delete(&parse::<ItemParams>(params)?.id)),
        "map.saveProfile" => app(manager.map_save_profile(parse(params)?)),
        "map.deleteProfile" => app(manager.map_delete_profile(&parse::<ItemParams>(params)?.id)),
        "live.create" => job(manager.live_create(parse(params)?).await),
        "world.map" => {
            let p: WorldMapParams = parse(params)?;
            app(manager.world_map(&p.world_id, p.area).await)
        }
        "world.list" => app(manager.worlds().await),
        "world.import" => job(manager.world_import(parse(params)?)),
        "world.export" => job(manager.world_export(parse(params)?).await),
        "world.duplicate" => job(manager.world_duplicate(parse(params)?).await),
        "world.fromBackup" => job(manager.world_from_backup(parse(params)?).await),
        "world.attach" => job(manager.world_attach(parse(params)?).await),
        "world.detach" => job(manager.world_detach(&parse::<WorldParams>(params)?.world_id).await),
        "world.fresh" => job(manager.world_fresh(parse(params)?).await),
        "world.open" => app(manager.world_open(&parse::<WorldParams>(params)?.world_id)),
        "world.check" => job(manager.world_check(&parse::<WorldParams>(params)?.world_id).await),
        "world.rename" => {
            let p: WorldNameParams = parse(params)?;
            app(manager.world_rename(&p.world_id, &p.name))
        }
        "world.trash" => app(manager.world_trash(&parse::<WorldParams>(params)?.world_id, true).await),
        "world.untrash" => app(manager.world_trash(&parse::<WorldParams>(params)?.world_id, false).await),
        "world.purge" => {
            let p: WorldNameParams = parse(params)?;
            app(manager.world_purge(&p.world_id, &p.name).await)
        }
        "link.get" => app(manager.link_status().await),
        "link.set" => app(manager.link_set(params["enabled"] == true).await),
        "link.newCode" => app(manager.link_new_code().await),
        "remote.get" => app(Ok(manager.remote_status())),
        "remote.connect" => {
            let p: RemoteConnectParams = parse(params)?;
            app(manager.remote_connect(p.service, &p.token).await)
        }
        "remote.disconnect" => app(manager.remote_disconnect(parse::<RemoteServiceParams>(params)?.service)),
        "remote.pair" => app(manager.remote_pair(parse::<RemoteServiceParams>(params)?.service)),
        "remote.unlink" => {
            let p: RemoteUnlinkParams = parse(params)?;
            app(manager.remote_unlink(p.service, &p.id))
        }
        "remote.options" => {
            let p: RemoteOptionsParams = parse(params)?;
            app(manager.remote_options(p.console, p.notices))
        }
        "storage.get" => app(manager.storage()),
        "storage.clean" => app(manager.storage_clean().await),
        "properties.get" => app(manager.properties(&parse::<IdParams>(params)?.instance_id).await),
        "properties.set" => app(manager.set_properties(parse(params)?).await),
        "properties.forget" => {
            let p: PropertyParams = parse(params)?;
            app(manager.forget_property(&p.instance_id, &p.key).await)
        }
        "admin.status" => app(manager.admin_status(&parse::<IdParams>(params)?.instance_id).await),
        "admin.install" => {
            let p: CrossplayParams = parse(params)?;
            app(manager.admin_install(&p.instance_id, p.enabled).await)
        }
        "admin.link" => app(manager.admin_set_link(parse(params)?)),
        "admin.revoke" => app(manager.admin_revoke(&parse::<IdParams>(params)?.instance_id)),
        "admin.call" => app(manager.admin_call(parse(params)?).await),
        "admin.run" => job(manager.admin_run(parse(params)?).await),
        "admin.paste" => job(manager.admin_paste(parse(params)?).await),
        "admin.log" => app(manager.admin_log(&parse::<IdParams>(params)?.instance_id)),
        "access.check" => app(manager.access(&parse::<IdParams>(params)?.instance_id)),
        "properties.setLive" => {
            let p: CrossplayParams = parse(params)?;
            app(manager.set_management(&p.instance_id, p.enabled).await)
        }
        "files.list" => app(manager.files_list(&parse::<IdParams>(params)?.instance_id)),
        "files.read" => {
            let p: FileParams = parse(params)?;
            app(manager.files_read(&p.instance_id, &p.path))
        }
        "files.write" => {
            let p: FileWriteParams = parse(params)?;
            app(manager.files_write(&p.instance_id, &p.path, &p.text, &p.hash).await)
        }
        "bots.status" => app(manager.bots_status(&parse::<IdParams>(params)?.instance_id).await),
        "bots.install" => app(manager.bots_install()),
        "bots.setMode" => {
            let params: CrossplayParams = parse(params)?;
            app(manager.set_bot_mode(&params.instance_id, params.enabled).await)
        }
        "bots.start" => {
            let params: BotsParams = parse(params)?;
            app(manager.bots_start(&params.instance_id, params.count).await)
        }
        "bots.stop" => {
            manager.bots_stop(&parse::<IdParams>(params)?.instance_id);
            app(Ok(()))
        }
        "share.openRouter" => app(manager.open_router(&parse::<IdParams>(params)?.instance_id).await),
        "share.closeRouter" => app(manager.close_router(&parse::<IdParams>(params)?.instance_id).await),
        "share.saveAddress" => {
            let p: SaveAddressParams = parse(params)?;
            app(manager.save_address(&p.instance_id, &p.address))
        }
        "compose.validate" => app(manager.validate(parse(params)?).await),
        "server.create" => {
            let p: CreateServerParams = parse(params)?;
            app(Ok(json!({ "jobId": manager.create_server_job(p) })))
        }
        "modpack.inspect" => {
            let p: InspectParams = parse(params)?;
            app(Ok(json!({ "jobId": manager.inspect_job(p) })))
        }
        "modpack.create" => {
            let p: CreateFromPackParams = parse(params)?;
            app(Ok(json!({ "jobId": manager.create_from_pack_job(p) })))
        }
        "modpack.setCurseforgeKey" => app(manager.set_curseforge_key(&parse::<KeyParams>(params)?.key)),
        "instance.mods" => app(manager.mods(&parse::<IdParams>(params)?.instance_id)),
        "instance.setMod" => {
            let p: ModParams = parse(params)?;
            app(manager.set_mod(&p.instance_id, &p.file, p.enabled).await)
        }
        "tuner.get" => app(manager.tuner_view(&parse::<IdParams>(params)?.instance_id)),
        "tuner.set" => app(manager.tuner_set(parse(params)?).await),
        "instance.drift" => app(manager.drift(&parse::<IdParams>(params)?.instance_id)),
        "instance.resolveDrift" => {
            let p: ResolveDriftParams = parse(params)?;
            app(manager.resolve_drift(&p.instance_id, &p.key, p.keep).await)
        }
        "instance.audit" => app(manager.audit_log(&parse::<IdParams>(params)?.instance_id)),
        "backup.list" => app(manager.backups(&parse::<IdParams>(params)?.instance_id)),
        "backup.create" => app(manager.backup_job(parse(params)?).map(|job| json!({ "jobId": job }))),
        "backup.restore" => {
            let p: BackupParams = parse(params)?;
            app(manager.restore_job(&p.instance_id, &p.backup_id).await.map(|job| json!({ "jobId": job })))
        }
        "backup.verify" => job(manager.backup_verify(parse(params)?).await),
        "backup.delete" => {
            let p: BackupParams = parse(params)?;
            app(manager.delete_backup(&p.instance_id, &p.backup_id).await)
        }
        "backup.setPolicy" => {
            let p: SetPolicyParams = parse(params)?;
            app(manager.set_policy(&p.instance_id, p.policy))
        }
        "instance.diagnose" => app(manager.diagnose(&parse::<IdParams>(params)?.instance_id)),
        "instance.metrics" => app(manager.metrics(&parse::<IdParams>(params)?.instance_id)),
        "instance.setMemory" => {
            let p: SetMemoryParams = parse(params)?;
            app(manager.set_memory(&p.instance_id, p.memory_mb).await)
        }
        "instance.setPort" => {
            let p: SetPortParams = parse(params)?;
            app(manager.set_port(&p.instance_id, p.port).await)
        }
        "java.list" => app(manager.java_list()),
        "java.import" => app(manager.java_import(&parse::<JavaImportParams>(params)?.path).await),
        "job.list" => app(Ok(manager.jobs.list())),
        "job.get" => app(manager.jobs.get(parse::<JobParams>(params)?.job_id)),
        "job.cancel" => app(manager.cancel_job(parse::<JobParams>(params)?.job_id)),
        "events.subscribe" => {
            *topics = parse::<SubscribeParams>(params)?.topics;
            Ok(Value::Null)
        }
        other => Err(RpcError::new(METHOD_NOT_FOUND, format!("unknown method '{other}'"))),
    }
}
