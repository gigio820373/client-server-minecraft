//! Named pipes, local only, restricted to the current user.

use crate::security;
use async_trait::async_trait;
use cairn_platform::{IpcListener, IpcStream};
use std::{io, time::Duration};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use windows_sys::Win32::{Foundation::ERROR_PIPE_BUSY, Security::SECURITY_ATTRIBUTES};

pub(crate) struct PipeListener {
    name: String,
    next: NamedPipeServer,
}

impl PipeListener {
    pub(crate) fn bind(name: &str) -> io::Result<Self> {
        // `first` fails if anyone already owns the name: no squatting.
        Ok(Self { name: name.to_owned(), next: create(name, true)? })
    }
}

fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    let descriptor = security::current_user_only(false)?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    // SAFETY: `attributes` and its descriptor outlive the call.
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(name, (&mut attributes as *mut SECURITY_ATTRIBUTES).cast())
    }
}

#[async_trait]
impl IpcListener for PipeListener {
    async fn accept(&mut self) -> io::Result<Box<dyn IpcStream>> {
        self.next.connect().await?;
        let connected = std::mem::replace(&mut self.next, create(&self.name, false)?);
        Ok(Box::new(connected))
    }
}

pub(crate) async fn connect(name: &str) -> io::Result<Box<dyn IpcStream>> {
    let mut attempts = 0;
    loop {
        match ClientOptions::new().open(name) {
            Ok(client) => return Ok(Box::new(client)),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && attempts < 100 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(e) => return Err(e),
        }
    }
}
