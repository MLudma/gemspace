use std::{
    net::SocketAddr,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use hex::encode;
use sha2::{Digest, Sha256};
use std::time::SystemTime;
use x509_parser::parse_x509_certificate;

use bytes::Bytes;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinSet,
    time::timeout,
};
use tokio_rustls::TlsAcceptor;

use crate::{
    cache::{Cache, CachedBody, Entry},
    handler::{WhelpExec, is_cacheable},
    protocol::{self, ParseError, Request},
    shutdown,
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

pub async fn run(
    listener: TcpListener,
    tls: Arc<rustls::ServerConfig>,
    whelp_exec: Arc<WhelpExec>,
    cache: Arc<Cache>,
    hostname: Arc<str>,
    mut shutdown_rx: shutdown::Receiver,
) -> std::io::Result<()> {
    let mut join_set: JoinSet<()> = JoinSet::new();

    loop {
        tokio::select! {
            _ = shutdown_rx.recv() => {
                tracing::info!("shutdown signal received, stopping accept loop");
                break;
            }
            result = listener.accept() => {
                let (stream, peer) = result?;
                let acceptor = TlsAcceptor::from(tls.clone());
                let whelp_exec = whelp_exec.clone();
                let cache = cache.clone();
                let hostname = hostname.clone();
                join_set.spawn(async move {
                    handle_connection(stream, peer, acceptor, whelp_exec, cache, hostname).await;
                });
            }
        }

        while join_set.try_join_next().is_some() {}
    }

    tracing::info!(
        "draining in-flight connections (up to {}s)",
        DRAIN_TIMEOUT.as_secs()
    );
    let _ = timeout(DRAIN_TIMEOUT, async {
        while join_set.join_next().await.is_some() {}
    })
    .await;

    Ok(())
}

async fn handle_connection(
    stream: tokio::net::TcpStream,
    peer: SocketAddr,
    acceptor: TlsAcceptor,
    whelp_exec: Arc<WhelpExec>,
    cache: Arc<Cache>,
    hostname: Arc<str>,
) {
    let start = std::time::Instant::now();

    let tls_stream = match timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            tracing::warn!(remote = %peer.ip(), "TLS handshake failed: {e}");
            return;
        }
        Err(_) => {
            tracing::warn!(remote = %peer.ip(), "TLS handshake timed out");
            return;
        }
    };

    let _ = timeout(TOTAL_TIMEOUT, async {
        handle_tls(tls_stream, peer, whelp_exec, cache, &hostname, start).await;
    })
    .await;
}

fn normalise_url_for_cache(url: &str) -> String {
    // Strip trailing slash from path component unless path is bare "/".
    // Query string is preserved. Fragment is not part of Gemini URLs.
    let (path_and_rest, scheme_host) = {
        // Find where path begins: after "gemini://host".
        let after_scheme = url.strip_prefix("gemini://").unwrap_or(url);
        match after_scheme.find('/') {
            Some(pos) => {
                let rest = &after_scheme[pos..];
                (rest, &url[..url.len() - after_scheme.len() + pos])
            }
            None => {
                // No path at all; nothing to strip.
                return url.to_owned();
            }
        }
    };

    let (path, query) = match path_and_rest.find('?') {
        Some(q) => (&path_and_rest[..q], Some(&path_and_rest[q + 1..])),
        None => (path_and_rest, None),
    };

    let normalised_path = if path != "/" && path.ends_with('/') {
        &path[..path.len() - 1]
    } else {
        path
    };

    match query {
        Some(q) => format!("{scheme_host}{normalised_path}?{q}"),
        None => format!("{scheme_host}{normalised_path}"),
    }
}

async fn handle_tls(
    mut stream: tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    peer: SocketAddr,
    whelp_exec: Arc<WhelpExec>,
    cache: Arc<Cache>,
    hostname: &str,
    start: std::time::Instant,
) {
    let Ok(request) = read_request(&mut stream, peer, hostname).await else {
        return;
    };

    let url_string = request.url.clone();
    let cache_key = normalise_url_for_cache(&url_string);

    if let Some(entry) = cache.get(&cache_key) {
        tracing::debug!(url = %url_string, "cache hit");
        let body = match entry.body.materialise() {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(url = %url_string, "cache body decompress failed: {e}");
                let _ = write_response(&mut stream, 50, "server error", &Bytes::new()).await;
                log_request(peer, &request.path, 50, 0, start);
                return;
            }
        };
        let body_len = body.len();
        let _ = timeout(
            WRITE_TIMEOUT,
            write_response(&mut stream, entry.status, &entry.meta, &body),
        )
        .await;
        log_request(peer, &request.path, entry.status, body_len, start);
        return;
    }

    tracing::debug!(url = %url_string, "cache miss");
    dispatch_whelp(
        &mut stream,
        peer,
        whelp_exec,
        cache,
        &request,
        DispatchUrls {
            raw: url_string,
            cache_key,
        },
        start,
    )
    .await;
}

async fn read_request(
    stream: &mut tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    peer: SocketAddr,
    hostname: &str,
) -> Result<Request, ()> {
    let mut buf = vec![0u8; 1027];
    let n = match timeout(REQUEST_TIMEOUT, read_until_crlf(stream, &mut buf)).await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => {
            tracing::warn!(remote = %peer.ip(), "request read error: {e}");
            let _ = write_response(stream, 59, "read error", &Bytes::new()).await;
            return Err(());
        }
        Err(_) => {
            tracing::warn!(remote = %peer.ip(), "request read timed out");
            let _ = write_response(stream, 59, "request timeout", &Bytes::new()).await;
            return Err(());
        }
    };

    let mut request = match protocol::parse_request(&buf[..n], hostname) {
        Ok(r) => Ok(r),
        Err(ParseError::Overflow) => {
            tracing::warn!(remote = %peer.ip(), "request URL too long");
            let _ = write_response(stream, 59, "URL too long", &Bytes::new()).await;
            Err(())
        }
        Err(ParseError::MissingCrlf) => {
            tracing::warn!(remote = %peer.ip(), "request missing CRLF");
            let _ = write_response(stream, 59, "missing CRLF", &Bytes::new()).await;
            Err(())
        }
        Err(ParseError::InvalidUtf8) => {
            tracing::warn!(remote = %peer.ip(), "request not UTF-8");
            let _ = write_response(stream, 59, "invalid UTF-8", &Bytes::new()).await;
            Err(())
        }
        Err(ParseError::InvalidUrl | ParseError::WrongScheme) => {
            tracing::warn!(remote = %peer.ip(), "request has invalid URL or wrong scheme");
            let _ = write_response(stream, 59, "invalid URL", &Bytes::new()).await;
            Err(())
        }
        Err(ParseError::HostnameMismatch) => {
            tracing::warn!(remote = %peer.ip(), "hostname mismatch");
            let _ = write_response(stream, 53, "proxy request refused", &Bytes::new()).await;
            Err(())
        }
    }?;

    if let Some(certs) = stream.get_ref().1.peer_certificates() {
        if let Some(first) = certs.first() {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();

            let valid = parse_x509_certificate(first.as_ref())
                .ok()
                .and_then(|(_, cert)| {
                    let not_after = cert.validity().not_after.timestamp();
                    if now < not_after as u64 {
                        Some(())
                    } else {
                        None
                    }
                })
                .is_some();

            if valid {
                let fingerprint = Sha256::digest(first.as_ref());
                request.peer_cert_fingerprint = Some(encode(fingerprint));
            }
        }
    }

    Ok(request)
}

struct DispatchUrls {
    raw: String,
    cache_key: String,
}

async fn dispatch_whelp(
    stream: &mut tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    peer: SocketAddr,
    whelp_exec: Arc<WhelpExec>,
    cache: Arc<Cache>,
    request: &Request,
    urls: DispatchUrls,
    start: std::time::Instant,
) {
    let DispatchUrls {
        raw: url_string,
        cache_key,
    } = urls;
    match whelp_exec.run(&request).await {
        Ok(r) => {
            let body_len = r.body.len();
            let status = r.status;
            let write_result = timeout(
                WRITE_TIMEOUT,
                write_response(stream, r.status, &r.meta, &r.body),
            )
            .await;

            if r.ttl > 0 && is_cacheable(r.status) {
                let expires_at = std::time::Instant::now() + Duration::from_secs(r.ttl);
                cache.put(
                    cache_key,
                    Arc::new(Entry {
                        body: CachedBody::from_body(r.body),
                        status: r.status,
                        meta: r.meta,
                        expires_at,
                    }),
                );
            }

            log_request(peer, &request.path, status, body_len, start);

            if let Err(e) = write_result {
                tracing::warn!(remote = %peer.ip(), "write timed out: {e}");
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "whelp exec failed");
            let _ = tokio::time::timeout(
                WRITE_TIMEOUT,
                write_response(stream, 50, "server error", &Bytes::new()),
            )
            .await;
            log_request(peer, &request.path, 50, 0, start);
        }
    }
}

fn log_request(peer: SocketAddr, path: &str, status: u16, bytes: usize, start: std::time::Instant) {
    tracing::info!(
        remote = %peer.ip(),
        path = %path,
        status = status,
        bytes = bytes,
        elapsed_ms = start.elapsed().as_millis(),
        "request"
    );
}

async fn read_until_crlf(
    stream: &mut tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    buf: &mut [u8],
) -> std::io::Result<usize> {
    let mut total = 0usize;

    loop {
        if total >= buf.len() {
            return Ok(total);
        }
        let n = stream.read(&mut buf[total..]).await?;
        if n == 0 {
            return Ok(total);
        }
        let new_end = total + n;
        // Include one byte before the new data so a CR at the end of the
        // previous read is paired with an LF at the start of this one.
        let scan_start = total.saturating_sub(1);
        if let Some(pos) = memchr::memchr(b'\n', &buf[scan_start..new_end]) {
            let abs = scan_start + pos;
            if abs > 0 && buf[abs - 1] == b'\r' {
                return Ok(abs + 1);
            }
        }
        total = new_end;
    }
}

async fn write_response(
    stream: &mut tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    status: u16,
    meta: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!("{status} {meta}\r\n");
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;

    stream.shutdown().await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailing_slash_stripped_from_path() {
        assert_eq!(
            normalise_url_for_cache("gemini://i-am.love/posts/"),
            normalise_url_for_cache("gemini://i-am.love/posts"),
        );
    }

    #[test]
    fn bare_root_not_stripped() {
        assert_eq!(
            normalise_url_for_cache("gemini://i-am.love/"),
            "gemini://i-am.love/",
        );
    }

    #[test]
    fn query_string_preserved() {
        assert_eq!(
            normalise_url_for_cache("gemini://i-am.love/foo?x=1"),
            "gemini://i-am.love/foo?x=1",
        );
    }

    #[test]
    fn trailing_slash_with_query_stripped() {
        assert_eq!(
            normalise_url_for_cache("gemini://i-am.love/posts/?page=2"),
            normalise_url_for_cache("gemini://i-am.love/posts?page=2"),
        );
    }
}
