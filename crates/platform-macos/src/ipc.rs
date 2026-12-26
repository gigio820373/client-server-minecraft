use async_trait::async_trait;
use cairn_platform::{IpcListener, IpcStream};
use std::{fs, io};
use tokio::net::{UnixListener, UnixStream};

pub(crate) struct SocketListener {
    inner: UnixListener,
}

impl SocketListener {
    pub(crate) fn bind(path: &str) -> io::Result<Self> {
        // A leftover socket refuses connections; a live one must not be stolen.
        if std::os::unix::net::UnixStream::connect(path).is_ok() {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        let _ = fs::remove_file(path);
        Ok(Self { inner: UnixListener::bind(path)? })
    }
}

#[async_trait]
impl IpcListener for SocketListener {
    async fn accept(&mut self) -> io::Result<Box<dyn IpcStream>> {
        let (stream, _) = self.inner.accept().await?;
        Ok(Box::new(stream))
    }
}

pub(crate) async fn connect(path: &str) -> io::Result<Box<dyn IpcStream>> {
    Ok(Box::new(UnixStream::connect(path).await?))
}
