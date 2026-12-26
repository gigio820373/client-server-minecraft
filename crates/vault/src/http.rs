use anyhow::{ensure, Context, Result};
use serde::de::DeserializeOwned;
use std::time::Duration;

/// Identifies the software to upstream APIs; deliberately carries no user data.
const USER_AGENT: &str = concat!("Cairn/", env!("CARGO_PKG_VERSION"), " (local Minecraft server manager)");
const MAX_METADATA: usize = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
}

impl Http {
    pub fn new() -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            // A redirect must not downgrade to cleartext.
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() < 10 && allowed(attempt.url().as_str()) {
                    attempt.follow()
                } else {
                    attempt.error("refused redirect")
                }
            }))
            .build()?;
        Ok(Self { client })
    }

    /// GET with up to three attempts for connection and server errors.
    pub(crate) async fn get(&self, url: &str) -> Result<reqwest::Response> {
        ensure!(allowed(url), "refusing non-HTTPS address {url}");
        let mut attempt = 1;
        loop {
            let result = self.client.get(url).send().await.and_then(|r| r.error_for_status());
            match result {
                Ok(response) => return Ok(response),
                Err(e) if attempt < 3 && !e.status().is_some_and(|s| s.is_client_error()) => {
                    tokio::time::sleep(Duration::from_secs(attempt)).await;
                    attempt += 1;
                }
                Err(e) => return Err(e).with_context(|| format!("requesting {url}")),
            }
        }
    }

    /// POST with a JSON body, for lookup APIs.
    pub async fn post_json<T: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &serde_json::Value,
    ) -> Result<T> {
        ensure!(allowed(url), "refusing non-HTTPS address {url}");
        let mut request =
            self.client.post(url).header("content-type", "application/json").body(serde_json::to_vec(body)?);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .with_context(|| format!("requesting {url}"))?;
        let body = response.bytes().await?;
        ensure!(body.len() <= MAX_METADATA, "oversized response from {url}");
        serde_json::from_slice(&body).with_context(|| format!("unexpected answer from {url}"))
    }

    pub async fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let mut response = self.get(url).await?;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(body.len() + chunk.len() <= MAX_METADATA, "oversized response from {url}");
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    pub async fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        serde_json::from_slice(&self.bytes(url).await?)
            .with_context(|| format!("unexpected answer from {url}"))
    }
}

/// HTTPS, plus loopback HTTP for tests.
fn allowed(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1:")
}
