//! `cairnd`: headless engine. Owns the database and the instance lifecycle;
//! the game processes belong to their shims.

mod access;
mod admin;
mod arnis;
mod arnis_options;
mod bots;
mod crossplay;
mod data;
mod diagnose;
mod files;
mod guard;
mod helper;
mod instances;
mod jobs;
mod link;
mod live;
mod management;
mod map_services;
mod maps;
mod metrics;
mod packs;
mod playit;
mod properties;
mod remote;
mod server;
mod servers;
mod share;
mod snapshots;
mod storage;
mod tuning;
mod worlds;

use anyhow::{Context, Result};
use cairn_protocol::rpc::{ENDPOINT_NAME, TOKEN_FILE};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    let platform = cairn_host::adapter();
    let dirs = platform.dirs()?;
    for dir in [dirs.data.clone(), dirs.run(), dirs.instances()] {
        platform.create_private_dir(&dir)?;
    }

    // One daemon per data directory; released by the OS if we crash.
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dirs.run().join("daemon.lock"))?;
    lock.try_lock().context("another cairnd is already running")?;

    let token = instances::random_hex(32)?;
    platform.write_private(&dirs.run().join(TOKEN_FILE), token.as_bytes())?;
    let endpoint = platform.endpoint(&dirs, ENDPOINT_NAME)?;
    let listener = platform.listen(&endpoint).context("opening the IPC endpoint")?;

    let shim = match std::env::var_os("CAIRN_SHIM") {
        Some(path) => path.into(),
        None => {
            std::env::current_exe()?.with_file_name(format!("cairn-shim{}", std::env::consts::EXE_SUFFIX))
        }
    };
    let manager = Arc::new(instances::Manager::new(platform, dirs, shim)?);
    manager.discard_unfinished_worlds();
    manager.discard_old_map_work();
    manager.prune_map_cache();
    manager.refresh().await;
    manager.remote_start();
    manager.link_start().await;

    server::run(manager, listener, token).await?;
    drop(lock);
    Ok(())
}
