use std::time::Duration;

use reqwest::StatusCode;
use serde::Serialize;
use serde_json::Value;
use thiserror::Error;
use url::Url;

/// Errors produced by [`RpcClient`].
#[derive(Debug, Error)]
pub enum RpcClientError {
    #[error("invalid base url: {0}")]
    InvalidBaseUrl(String),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Url(#[from] url::ParseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// Minimal async client for the Dota Machine Gym RPC server.
#[derive(Clone, Debug)]
pub struct RpcClient {
    client: reqwest::Client,
    base: Url,
}

impl RpcClient {
    /// Begin building a new [`RpcClient`].
    pub fn builder() -> RpcClientBuilder {
        RpcClientBuilder::default()
    }

    /// Creates a client with default settings pointing to `http://127.0.0.1:5000`.
    pub fn new() -> Result<Self, RpcClientError> {
        Self::builder().build()
    }

    /// Returns the base URL the client talks to.
    pub fn base_url(&self) -> &Url {
        &self.base
    }

    /// Push a command payload onto the server queue.
    pub async fn enqueue_command<T>(&self, command: &T) -> Result<(), RpcClientError>
    where
        T: Serialize + ?Sized,
    {
        let url = self.base.join("/command")?;
        self.client
            .post(url)
            .json(command)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    /// Drain queued commands, optionally limiting the number of entries returned.
    pub async fn drain_commands(&self, limit: Option<usize>) -> Result<Vec<Value>, RpcClientError> {
        let mut url = self.base.join("/commands")?;
        if let Some(limit) = limit {
            url.query_pairs_mut()
                .append_pair("limit", &limit.to_string());
        }
        let resp = self.client.get(url).send().await?.error_for_status()?;
        Ok(resp.json::<Vec<Value>>().await?)
    }

    /// Fetch the most recent state snapshot.
    pub async fn latest_state(&self) -> Result<Value, RpcClientError> {
        let url = self.base.join("/latest_state")?;
        let resp = self.client.get(url).send().await?.error_for_status()?;
        Ok(resp.json::<Value>().await?)
    }

    /// Simple health probe for `/healthz`.
    pub async fn healthz(&self) -> Result<(), RpcClientError> {
        let url = self.base.join("/healthz")?;
        let resp = self.client.get(url).send().await?;
        if matches!(resp.status(), StatusCode::NO_CONTENT | StatusCode::OK) {
            Ok(())
        } else {
            Err(RpcClientError::Http(resp.error_for_status().unwrap_err()))
        }
    }
}

/// Builder for [`RpcClient`].
#[derive(Default)]
pub struct RpcClientBuilder {
    base: Option<Result<Url, RpcClientError>>,
    timeout: Option<Duration>,
    user_agent: Option<String>,
}

impl RpcClientBuilder {
    /// Set the base URL for the RPC service.
    pub fn base_url(mut self, url: &str) -> Self {
        self.base = Some(match Url::parse(url) {
            Ok(parsed) => Ok(parsed),
            Err(_) => Err(RpcClientError::InvalidBaseUrl(url.to_string())),
        });
        self
    }

    /// Set the HTTP client timeout (defaults to 2 seconds).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Set a custom user-agent header.
    pub fn user_agent<S: Into<String>>(mut self, agent: S) -> Self {
        self.user_agent = Some(agent.into());
        self
    }

    /// Consume the builder, returning a constructed [`RpcClient`].
    pub fn build(self) -> Result<RpcClient, RpcClientError> {
        let base = match self.base {
            Some(Ok(url)) => url,
            Some(Err(err)) => return Err(err),
            None => Url::parse("http://127.0.0.1:5000")
                .map_err(|_| RpcClientError::InvalidBaseUrl("http://127.0.0.1:5000".to_string()))?,
        };

        let mut builder = reqwest::Client::builder()
            .timeout(self.timeout.unwrap_or_else(|| Duration::from_secs_f32(2.0)));
        if let Some(agent) = self.user_agent {
            builder = builder.user_agent(agent);
        }

        let client = builder.build()?;

        Ok(RpcClient { client, base })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_defaults() {
        let client = RpcClient::builder().build().unwrap();
        assert_eq!(client.base_url().as_str(), "http://127.0.0.1:5000/");
    }

    #[test]
    fn invalid_url() {
        let err = RpcClient::builder()
            .base_url("::bad::")
            .build()
            .unwrap_err();
        matches!(err, RpcClientError::InvalidBaseUrl(_));
    }
}
