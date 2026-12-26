//! The message a Java "Open to LAN" world sends, so that a server shows up by
//! itself in the Multiplayer list of the same network.

use std::{io, net::Ipv4Addr, net::UdpSocket};

const GROUP: (Ipv4Addr, u16) = (Ipv4Addr::new(224, 0, 2, 60), 4445);

fn message(name: &str, port: u16) -> String {
    // Brackets would end the field early.
    let name: String = name.chars().filter(|c| !"[]".contains(*c) && !c.is_control()).take(60).collect();
    format!("[MOTD]{name}[/MOTD][AD]{port}[/AD]")
}

/// Sent every couple of seconds while the server runs; players stop seeing it
/// shortly after the last one.
pub fn announce_on_lan(name: &str, port: u16) -> io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.send_to(message(name, port).as_bytes(), GROUP)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_name_inside_its_field() {
        assert_eq!(message("Casa [mia]", 25565), "[MOTD]Casa mia[/MOTD][AD]25565[/AD]");
    }
}
