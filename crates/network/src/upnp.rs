//! UPnP IGD: asks the router to forward one TCP port to this computer.

use anyhow::{bail, Context, Result};
use igd_next::{aio::tokio::search_gateway, PortMappingProtocol, SearchOptions};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

/// The router forgets the mapping on its own if nobody closes it.
const LEASE_SECS: u32 = 12 * 60 * 60;
const DESCRIPTION: &str = "Cairn Minecraft";

async fn gateway() -> Result<igd_next::aio::Gateway<igd_next::aio::tokio::Tokio>> {
    let options = SearchOptions { timeout: Some(Duration::from_secs(4)), ..Default::default() };
    search_gateway(options).await.context("the router does not answer to UPnP (it may be disabled)")
}

pub async fn router_external_ip() -> Result<Ipv4Addr> {
    match gateway().await?.get_external_ip().await? {
        IpAddr::V4(ip) => Ok(ip),
        IpAddr::V6(_) => bail!("the router reports no IPv4 address"),
    }
}

pub async fn open_port(local_ip: Ipv4Addr, port: u16) -> Result<()> {
    let router = gateway().await?;
    let local = SocketAddr::from((local_ip, port));
    router
        .add_port(PortMappingProtocol::TCP, port, local, LEASE_SECS, DESCRIPTION)
        .await
        .context("the router refused to open the port")
}

pub async fn close_port(port: u16) -> Result<()> {
    gateway().await?.remove_port(PortMappingProtocol::TCP, port).await.context("closing the port")
}
