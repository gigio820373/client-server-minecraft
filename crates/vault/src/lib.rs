//! Verified downloads into a content-addressed store.
//!
//! Blobs are named after their SHA-512; `index/<algo>/<digest>` maps whatever
//! digest upstream publishes to that name.

mod http;

pub use http::Http;

use anyhow::{bail, ensure, Context, Result};
use sha1::Sha1;
use sha2::{digest::DynDigest, Sha256, Sha512};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// Upper bound when upstream does not publish a size.
const MAX_DOWNLOAD: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Digest {
    /// Only for services that publish nothing better.
    Md5(String),
    Sha1(String),
    Sha256(String),
    Sha512(String),
}

impl Digest {
    fn parts(&self) -> (&'static str, &str, usize) {
        match self {
            Self::Md5(hex) => ("md5", hex, 32),
            Self::Sha1(hex) => ("sha1", hex, 40),
            Self::Sha256(hex) => ("sha256", hex, 64),
            Self::Sha512(hex) => ("sha512", hex, 128),
        }
    }

    /// Digests end up in file names: accept nothing but hex of the right size.
    fn validate(&self) -> Result<String> {
        let (algorithm, hex, length) = self.parts();
        ensure!(
            hex.len() == length && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "malformed {algorithm} digest"
        );
        Ok(hex.to_ascii_lowercase())
    }

    fn hasher(&self) -> Box<dyn DynDigest + Send> {
        match self {
            Self::Md5(_) => Box::new(md5::Md5::default()),
            Self::Sha1(_) => Box::new(Sha1::default()),
            Self::Sha256(_) => Box::new(Sha256::default()),
            Self::Sha512(_) => Box::new(Sha512::default()),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hash_file(path: &Path, digest: &Digest) -> io::Result<String> {
    let mut hasher = digest.hasher();
    let mut file = fs::File::open(path)?;
    let mut buffer = vec![0; 128 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hasher.finalize())),
            n => hasher.update(&buffer[..n]),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Remote {
    pub url: String,
    pub digest: Digest,
    pub size: Option<u64>,
}

/// Called with bytes received so far and the total, when known.
pub type Progress<'a> = &'a (dyn Fn(u64, Option<u64>) + Send + Sync);

/// Fails when the disk cannot take that many more bytes.
pub type Room = Box<dyn Fn(u64) -> Result<()> + Send + Sync>;

pub struct Vault {
    room: Option<Room>,
    root: PathBuf,
    http: Http,
    next_temp: AtomicU64,
}

impl Vault {
    /// Also discards partial downloads left by a previous run.
    pub fn open(root: PathBuf, http: Http) -> Result<Self> {
        let temp = root.join("tmp");
        if temp.exists() {
            fs::remove_dir_all(&temp)?;
        }
        fs::create_dir_all(&temp)?;
        Ok(Self { room: None, root, http, next_temp: AtomicU64::new(0) })
    }

    /// Asked before each download that says how big it is.
    pub fn with_room(self, room: Room) -> Self {
        Self { room: Some(room), ..self }
    }

    /// Forgets every download. Files already placed in servers are unaffected.
    pub fn clear(&self) -> Result<()> {
        for folder in ["sha512", "index"] {
            match fs::remove_dir_all(self.root.join(folder)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn http(&self) -> &Http {
        &self.http
    }

    fn blob_path(&self, sha512: &str) -> PathBuf {
        self.root.join("sha512").join(&sha512[..2]).join(sha512)
    }

    /// A cached blob, re-hashed on every use: a hardlinked copy that was
    /// modified in place must never spread to another instance.
    fn cached(&self, algorithm: &str, expected: &str) -> Option<PathBuf> {
        let name = fs::read_to_string(self.root.join("index").join(algorithm).join(expected)).ok()?;
        Digest::Sha512(name.clone()).validate().ok()?;
        let blob = self.blob_path(&name);
        if hash_file(&blob, &Digest::Sha512(name.clone())).ok()? == name {
            return Some(blob);
        }
        let _ = fs::remove_file(&blob);
        None
    }

    /// Returns the path of a blob matching `remote.digest`, downloading it if
    /// needed. The blob must be treated as read-only.
    pub async fn fetch(&self, remote: &Remote, progress: Progress<'_>) -> Result<PathBuf> {
        let expected = remote.digest.validate()?;
        let algorithm = remote.digest.parts().0;
        if let Some(blob) = self.cached(algorithm, &expected) {
            return Ok(blob);
        }

        let temp = self.root.join("tmp").join(format!(
            "{}-{}",
            std::process::id(),
            self.next_temp.fetch_add(1, Ordering::SeqCst)
        ));
        let result = self.download(remote, &temp, progress).await;
        let (actual, sha512) = match result {
            Ok(hashes) => hashes,
            Err(e) => {
                let _ = fs::remove_file(&temp);
                return Err(e.context(format!("downloading {}", remote.url)));
            }
        };
        if actual != expected {
            let _ = fs::remove_file(&temp);
            bail!("checksum mismatch for {}: expected {expected}, got {actual}", remote.url);
        }

        let blob = self.blob_path(&sha512);
        fs::create_dir_all(blob.parent().context("blob path")?)?;
        if blob.exists() {
            fs::remove_file(&temp)?;
        } else {
            fs::rename(&temp, &blob)?;
        }
        let index = self.root.join("index").join(algorithm);
        fs::create_dir_all(&index)?;
        fs::write(index.join(expected), sha512)?;
        Ok(blob)
    }

    /// Streams to `temp`, returning (digest in the expected algorithm, SHA-512).
    async fn download(
        &self,
        remote: &Remote,
        temp: &Path,
        progress: Progress<'_>,
    ) -> Result<(String, String)> {
        use tokio::io::AsyncWriteExt;
        let mut response = self.http.get(&remote.url).await?;
        let total = remote.size.or(response.content_length());
        let limit = remote.size.unwrap_or(MAX_DOWNLOAD);
        if let (Some(room), Some(total)) = (&self.room, total) {
            room(total)?;
        }
        let mut expected = remote.digest.hasher();
        let mut sha512: Box<dyn DynDigest + Send> = Box::new(Sha512::default());
        let mut file = tokio::fs::File::create(temp).await?;
        let mut received = 0u64;
        while let Some(chunk) = response.chunk().await? {
            received += chunk.len() as u64;
            ensure!(received <= limit, "server sent more than {limit} bytes");
            expected.update(&chunk);
            sha512.update(&chunk);
            file.write_all(&chunk).await?;
            progress(received, total);
        }
        if let Some(size) = remote.size {
            ensure!(received == size, "truncated: {received} of {size} bytes");
        }
        file.sync_all().await?;
        Ok((hex(&expected.finalize()), hex(&sha512.finalize())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener, sync::Arc};

    /// Serves `body` to every request, counting them.
    fn serve(body: &'static [u8]) -> (String, Arc<AtomicU64>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/file", listener.local_addr().unwrap().port());
        let hits = Arc::new(AtomicU64::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = stream.read(&mut [0; 4096]);
                let head =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        (url, hits)
    }

    fn vault(name: &str) -> Vault {
        let root = std::env::temp_dir().join(format!("cairn-vault-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Vault::open(root, Http::new().unwrap()).unwrap()
    }

    const ABC_SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

    #[tokio::test]
    async fn caches_and_repairs_blobs() {
        let (url, hits) = serve(b"abc");
        let vault = vault("cache");
        let remote = Remote { url, digest: Digest::Sha1(ABC_SHA1.into()), size: Some(3) };

        let blob = vault.fetch(&remote, &|_, _| {}).await.unwrap();
        assert_eq!(fs::read(&blob).unwrap(), b"abc");
        vault.fetch(&remote, &|_, _| {}).await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        fs::write(&blob, b"tampered").unwrap();
        let blob = vault.fetch(&remote, &|_, _| {}).await.unwrap();
        assert_eq!(fs::read(blob).unwrap(), b"abc");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        let _ = fs::remove_dir_all(&vault.root);
    }

    #[tokio::test]
    async fn rejects_wrong_content() {
        let (url, _) = serve(b"abd");
        let vault = vault("bad");
        let remote = Remote { url, digest: Digest::Sha1(ABC_SHA1.into()), size: None };
        let error = vault.fetch(&remote, &|_, _| {}).await.unwrap_err();
        assert!(error.to_string().contains("checksum mismatch"), "{error}");
        assert_eq!(fs::read_dir(vault.root.join("tmp")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&vault.root);
    }

    #[tokio::test]
    async fn a_full_disk_stops_the_download() {
        let (url, _) = serve(b"abc");
        let vault = vault("full").with_room(Box::new(|bytes| {
            assert_eq!(bytes, 3);
            bail!("disk full")
        }));
        let remote = Remote { url, digest: Digest::Sha1(ABC_SHA1.into()), size: None };
        let error = vault.fetch(&remote, &|_, _| {}).await.unwrap_err();
        assert!(format!("{error:#}").contains("disk full"), "{error:#}");
        assert_eq!(fs::read_dir(vault.root.join("tmp")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&vault.root);
    }

    #[test]
    fn digest_cannot_escape_the_index() {
        assert!(Digest::Sha1("../../../../etc/passwd".into()).validate().is_err());
    }
}
