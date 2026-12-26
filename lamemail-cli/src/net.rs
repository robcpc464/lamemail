use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{self, Poll, ready};
use std::time::Duration;
use std::{fmt, io};

use anyhow::{Context, Result};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::Sleep;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug)]
pub struct Refused(pub String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

pub const CLOSED: &str = "the server closed the connection";
const SILENT: &str = "no response from the server";

#[derive(Debug)]
pub struct KeptOpen<S> {
    stream: S,
    patience: Option<Duration>,
    silence: Option<Pin<Box<Sleep>>>,
}

impl<S> KeptOpen<S> {
    pub fn new(stream: S) -> KeptOpen<S> {
        KeptOpen {
            stream,
            patience: Some(RESPONSE_TIMEOUT),
            silence: None,
        }
    }

    pub fn into_inner(self) -> S {
        self.stream
    }

    pub fn wait_at_most(&mut self, patience: Option<Duration>) {
        self.patience = patience;
        self.silence = None;
    }

    fn unless_silent<T>(
        &mut self,
        cx: &mut task::Context<'_>,
        moved: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if moved.is_ready() {
            self.silence = None;
            return moved;
        }
        let Some(patience) = self.patience else {
            return Poll::Pending;
        };
        let silence = self
            .silence
            .get_or_insert_with(|| Box::pin(tokio::time::sleep(patience)));
        ready!(silence.as_mut().poll(cx));
        self.silence = None;
        Poll::Ready(Err(io::Error::new(io::ErrorKind::TimedOut, SILENT)))
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for KeptOpen<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let filled = buf.filled().len();
        let read = Pin::new(&mut self.stream).poll_read(cx, buf);
        ready!(self.unless_silent(cx, read))?;
        if buf.filled().len() == filled && buf.remaining() > 0 {
            return Poll::Ready(Err(io::Error::new(io::ErrorKind::UnexpectedEof, CLOSED)));
        }
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for KeptOpen<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(cx, buf);
        self.unless_silent(cx, written)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut task::Context<'_>) -> Poll<io::Result<()>> {
        let flushed = Pin::new(&mut self.stream).poll_flush(cx);
        self.unless_silent(cx, flushed)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut task::Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

pub fn tls_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            Arc::new(
                ClientConfig::builder()
                    .with_root_certificates(roots)
                    .with_no_client_auth(),
            )
        })
        .clone()
}

pub async fn tcp(host: &str, port: u16) -> Result<TcpStream> {
    tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port)))
        .await
        .with_context(|| format!("connecting to {host}:{port} timed out"))?
        .with_context(|| format!("connecting to {host}:{port}"))
}

pub async fn tls(host: &str, tcp: TcpStream) -> Result<TlsStream<TcpStream>> {
    let server_name = ServerName::try_from(host.to_string())
        .with_context(|| format!("invalid host name {host}"))?;
    tokio::time::timeout(
        CONNECT_TIMEOUT,
        TlsConnector::from(tls_config()).connect(server_name, tcp),
    )
    .await
    .context("TLS handshake timed out")?
    .context("TLS handshake")
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    const SLOWLY: Duration = Duration::from_secs(100);

    #[tokio::test(start_paused = true)]
    async fn a_slow_transfer_is_waited_for_and_a_silent_server_is_not() {
        let (client, mut server) = tokio::io::duplex(8);
        let mut client = KeptOpen::new(client);
        let slow = async {
            for _ in 0..5 {
                tokio::time::sleep(SLOWLY).await;
                server.write_all(b"12345678").await.unwrap();
            }
            for _ in 0..5 {
                tokio::time::sleep(SLOWLY).await;
                server.read_exact(&mut [0; 8]).await.unwrap();
            }
            server
        };
        let transfer = async {
            client.read_exact(&mut [0; 40]).await.unwrap();
            client.write_all(&[0; 40]).await.unwrap();
        };
        let (_server, ()) = tokio::join!(slow, transfer);

        let silent = client.read_u8().await.unwrap_err();
        assert_eq!(silent.kind(), io::ErrorKind::TimedOut);
        assert_eq!(silent.to_string(), SILENT);

        client.wait_at_most(None);
        let patient = tokio::time::timeout(RESPONSE_TIMEOUT * 10, client.read_u8());
        assert!(patient.await.is_err());
    }
}
