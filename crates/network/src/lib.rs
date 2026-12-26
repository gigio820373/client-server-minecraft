//! How friends can reach a server. Everything here is read-only except
//! `open_port` and `close_port`, which run only when the user asks.

mod announce;
mod tools;
mod upnp;

pub use announce::announce_on_lan;

use anyhow::{Context, Result};
use serde::Serialize;
use std::{net::Ipv4Addr, time::Duration};

pub use tools::{playit, tailscale, Tool};
pub use upnp::{close_port, open_port, router_external_ip};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lan {
    pub local_ip: Ipv4Addr,
    pub gateway: Ipv4Addr,
}

/// This computer's address and the router's, taken from the default route.
pub async fn lan() -> Result<Lan> {
    if cfg!(windows) {
        let text = tools::run("route", &["print", "-4", "0.0.0.0"]).await?;
        parse_windows_route(&text).context("no default route: is this computer connected?")
    } else {
        let text = tools::run("/sbin/route", &["-n", "get", "default"]).await?;
        let (gateway, interface) = parse_macos_route(&text).context("no default route")?;
        let ip = tools::run("/usr/sbin/ipconfig", &["getifaddr", &interface]).await?;
        Ok(Lan { local_ip: ip.trim().parse()?, gateway })
    }
}

/// Lines of `route print`: destination, mask, gateway, interface, metric.
/// The column titles are localised; the numbers are not.
fn parse_windows_route(text: &str) -> Option<Lan> {
    text.lines()
        .filter_map(|line| match line.split_whitespace().collect::<Vec<_>>()[..] {
            ["0.0.0.0", "0.0.0.0", gateway, interface, metric] => Some((
                metric.parse::<u32>().ok()?,
                Lan { local_ip: interface.parse().ok()?, gateway: gateway.parse().ok()? },
            )),
            _ => None,
        })
        .min_by_key(|(metric, _)| *metric)
        .map(|(_, lan)| lan)
}

fn parse_macos_route(text: &str) -> Option<(Ipv4Addr, String)> {
    let field =
        |name: &str| text.lines().find_map(|l| l.trim().strip_prefix(name).map(|v| v.trim().to_owned()));
    Some((field("gateway:")?.parse().ok()?, field("interface:")?))
}

/// Asks a third party (api.ipify.org), which necessarily sees the address.
pub async fn public_ip() -> Result<Ipv4Addr> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build()?;
    let body = client.get("https://api.ipify.org").send().await?.error_for_status()?.text().await?;
    body.trim().parse().context("unexpected answer from api.ipify.org")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reachability {
    /// The router holds the public address: opening a port can work.
    Direct,
    /// The provider shares one address among customers: it cannot.
    CarrierNat,
    /// The router sits behind another router.
    DoubleNat,
    Unknown,
}

/// Compares what the router believes its address is with what the world sees.
pub fn reachability(router: Option<Ipv4Addr>, public: Option<Ipv4Addr>) -> Reachability {
    let Some(router) = router else { return Reachability::Unknown };
    let [a, b, ..] = router.octets();
    if a == 100 && (64..128).contains(&b) {
        Reachability::CarrierNat
    } else if router.is_private() {
        Reachability::DoubleNat
    } else {
        match public {
            Some(public) if public == router => Reachability::Direct,
            Some(_) => Reachability::CarrierNat,
            None => Reachability::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_cheapest_default_route() {
        let text = "Route attive:\n     Indirizzo rete   Mask   Gateway   Interfaccia Metrica\n\
                    0.0.0.0          0.0.0.0      10.8.0.1      10.8.0.2     50\n\
                    0.0.0.0          0.0.0.0   192.168.1.1  192.168.1.20     25\n";
        let lan = parse_windows_route(text).unwrap();
        assert_eq!(lan.local_ip, Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(lan.gateway, Ipv4Addr::new(192, 168, 1, 1));
        assert!(parse_windows_route("nothing").is_none());
    }

    #[test]
    fn reads_the_macos_route() {
        let text = "   route to: default\n    gateway: 192.168.0.1\n  interface: en0\n";
        assert_eq!(parse_macos_route(text), Some((Ipv4Addr::new(192, 168, 0, 1), "en0".into())));
    }

    #[test]
    fn recognises_addresses_that_cannot_be_opened() {
        let ip = |s: &str| Some(s.parse().unwrap());
        assert_eq!(reachability(ip("100.72.1.1"), None), Reachability::CarrierNat);
        assert_eq!(reachability(ip("192.168.100.2"), ip("93.1.2.3")), Reachability::DoubleNat);
        assert_eq!(reachability(ip("93.1.2.3"), ip("93.1.2.3")), Reachability::Direct);
        assert_eq!(reachability(ip("93.1.2.3"), ip("93.9.9.9")), Reachability::CarrierNat);
        assert_eq!(reachability(None, ip("93.1.2.3")), Reachability::Unknown);
    }
}
