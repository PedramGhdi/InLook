//! Talking to IMAP servers: sign in, then fetch the newest messages.

use std::time::Duration;

use async_imap::Session;
use futures::TryStreamExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use crate::providers::{Security, is_local_host};

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub security: Security,
}

#[derive(Debug, thiserror::Error)]
pub enum ImapError {
    #[error("couldn't reach {host}:{port}: {source}")]
    Connect {
        host: String,
        port: u16,
        source: std::io::Error,
    },
    #[error("{host} took too long to answer")]
    Timeout { host: String },
    #[error("secure connection to {host} failed: {message}")]
    Tls { host: String, message: String },
    #[error("the server didn't accept that address and password")]
    Login,
    #[error("unencrypted connections are only allowed to this computer, not {0}")]
    PlainRemote(String),
    #[error("mail server error: {0}")]
    Protocol(#[from] async_imap::error::Error),
}

pub type Result<T> = std::result::Result<T, ImapError>;

/// A message as the server sent it.
pub struct Fetched {
    pub uid: u32,
    pub raw: Vec<u8>,
}

async fn timed<T>(host: &str, f: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(TIMEOUT, f)
        .await
        .map_err(|_| ImapError::Timeout {
            host: host.to_owned(),
        })?
}

/// Signs in and returns up to `limit` of the newest messages in `mailbox`.
pub async fn sign_in_and_fetch(
    server: &Server,
    user: &str,
    password: &str,
    mailbox: &str,
    limit: u32,
) -> Result<Vec<Fetched>> {
    let host = server.host.as_str();
    if server.security == Security::PlainLocal && !is_local_host(host) {
        return Err(ImapError::PlainRemote(host.to_owned()));
    }
    let tcp = timed(host, async {
        TcpStream::connect((host, server.port))
            .await
            .map_err(|source| ImapError::Connect {
                host: host.to_owned(),
                port: server.port,
                source,
            })
    })
    .await?;

    match server.security {
        Security::Tls => {
            let tls = timed(host, async {
                async_native_tls::TlsConnector::new()
                    .connect(host, tcp)
                    .await
                    .map_err(|e| ImapError::Tls {
                        host: host.to_owned(),
                        message: e.to_string(),
                    })
            })
            .await?;
            run(tls, host, user, password, mailbox, limit).await
        }
        Security::PlainLocal => run(tcp, host, user, password, mailbox, limit).await,
    }
}

async fn run<S>(
    stream: S,
    host: &str,
    user: &str,
    password: &str,
    mailbox: &str,
    limit: u32,
) -> Result<Vec<Fetched>>
where
    S: AsyncRead + AsyncWrite + Unpin + std::fmt::Debug + Send,
{
    let mut client = async_imap::Client::new(stream);
    timed(host, async {
        client
            .read_response()
            .await
            .map_err(|e| ImapError::Protocol(e.into()))?
            .ok_or(ImapError::Protocol(async_imap::error::Error::ConnectionLost))
    })
    .await?;
    let mut session = timed(host, async {
        client.login(user, password).await.map_err(|_| ImapError::Login)
    })
    .await?;
    let fetched = timed(host, fetch_newest(&mut session, mailbox, limit)).await;
    // A failed logout doesn't undo a good fetch.
    let _ = session.logout().await;
    fetched
}

async fn fetch_newest<S>(session: &mut Session<S>, mailbox: &str, limit: u32) -> Result<Vec<Fetched>>
where
    S: AsyncRead + AsyncWrite + Unpin + std::fmt::Debug + Send,
{
    let selected = session.select(mailbox).await?;
    if selected.exists == 0 || limit == 0 {
        return Ok(Vec::new());
    }
    let first = selected.exists.saturating_sub(limit - 1).max(1);
    let range = format!("{first}:{}", selected.exists);
    let messages: Vec<_> = session
        .fetch(range, "(UID BODY.PEEK[])")
        .await?
        .try_collect()
        .await?;
    Ok(messages
        .iter()
        .filter_map(|m| {
            Some(Fetched {
                uid: m.uid?,
                raw: m.body()?.to_vec(),
            })
        })
        .collect())
}
