use std::{
    io,
    net::SocketAddr,
    time::{Duration, Instant},
};

use display_error_chain::ErrorChainExt;
use http::{Method, Request, Response, Uri, header::HOST};
use http_body_util::Empty;
use hyper::{
    body::{Bytes, Incoming},
    client::conn::http1,
};
use hyper_rustls::ConfigBuilderExt;
use hyper_util::rt::TokioIo;
use serde::Serialize;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::{
    TlsConnector,
    rustls::{ClientConfig, pki_types::ServerName},
};
use tokio_util::task::AbortOnDropHandle;
use tracing::{debug, error, trace, warn};

const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum ConnectionTestStage {
    ProxyConnect,
    HttpRequest,
}

#[derive(Debug, Serialize)]
pub(crate) struct ConnectionTestResult {
    stage: ConnectionTestStage,
    status: u16,
}

fn destination_uri(input: &str) -> Result<Uri, &'static str> {
    let mut url = tauri::Url::parse(input.trim()).map_err(|_| "Enter a valid HTTP or HTTPS URL.")?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err("Enter a valid HTTP or HTTPS URL.");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Enter a URL without embedded credentials.");
    }
    url.set_fragment(None);
    url.as_str().parse().map_err(|_| "Invalid HTTP request URL.")
}

pub(crate) async fn probe(proxy: SocketAddr, input: &str) -> Result<ConnectionTestResult, String> {
    let uri = destination_uri(input).inspect_err(|reason| warn!(reason, "Rejected connection test URL"))?;
    let destination = uri.authority().map_or("", |authority| authority.as_str());
    let started = Instant::now();
    let mut stage = "connect to local proxy";
    trace!(
        %proxy,
        destination,
        stage,
        timeout_secs = PROBE_TIMEOUT.as_secs(),
        "Starting connection test"
    );
    let result = timeout(PROBE_TIMEOUT, request_status(proxy, &uri, &mut stage)).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(Ok(result)) => {
            let status = result.status;
            if status >= 400 {
                warn!(%proxy, destination, stage, status, elapsed_ms, "Connection test returned an HTTP error");
            } else {
                debug!(%proxy, destination, status, elapsed_ms, "Connection test completed");
            }
            Ok(result)
        }
        Ok(Err(err)) => {
            error!(%proxy, destination, stage, elapsed_ms, error = %err.chain(), "Connection test failed");
            Err(err.to_string())
        }
        Err(_) => {
            warn!(%proxy, destination, stage, elapsed_ms, "Connection test timed out");
            Err("Connection test timed out.".into())
        }
    }
}

async fn request_status(proxy: SocketAddr, uri: &Uri, stage: &mut &'static str) -> io::Result<ConnectionTestResult> {
    let mut enter = |next: &'static str| {
        *stage = next;
        trace!(stage = next, "Connection test progress");
    };
    let authority = uri
        .authority()
        .ok_or_else(|| io::Error::other("Missing destination host."))?;
    let socket = TcpStream::connect(proxy).await?;
    if uri.scheme_str() == Some("http") {
        enter("HTTP GET via proxy");
        let response = request(socket, Method::GET, uri.to_string(), authority.as_str()).await?;
        return Ok(ConnectionTestResult {
            stage: ConnectionTestStage::HttpRequest,
            status: response.status().as_u16(),
        });
    }

    let target = format!("{}:{}", authority.host(), authority.port_u16().unwrap_or(443));
    enter("proxy CONNECT");
    let tunnel = request(socket, Method::CONNECT, target.clone(), &target).await?;
    if !tunnel.status().is_success() {
        return Ok(ConnectionTestResult {
            stage: ConnectionTestStage::ProxyConnect,
            status: tunnel.status().as_u16(),
        });
    }
    trace!(status = tunnel.status().as_u16(), "Proxy accepted CONNECT");
    enter("upgrade proxy tunnel");
    let tunnel = hyper::upgrade::on(tunnel).await.map_err(io::Error::other)?;
    let host = crate::proxy::target_resolver::unbracket(authority.host());
    enter("validate TLS server name");
    let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
    enter("load native TLS roots");
    let tls = tokio::task::spawn_blocking(|| {
        Ok::<_, io::Error>(ClientConfig::builder().with_native_roots()?.with_no_client_auth())
    })
    .await??;
    enter("TLS handshake");
    let stream = TlsConnector::from(std::sync::Arc::new(tls))
        .connect(name, TokioIo::new(tunnel))
        .await?;
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    enter("HTTPS GET through tunnel");
    let response = request(stream, Method::GET, path.to_owned(), authority.as_str()).await?;
    Ok(ConnectionTestResult {
        stage: ConnectionTestStage::HttpRequest,
        status: response.status().as_u16(),
    })
}

async fn request(
    stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
    method: Method,
    target: String,
    host: &str,
) -> io::Result<Response<Incoming>> {
    let is_connect = method == Method::CONNECT;
    let request = Request::builder()
        .method(method)
        .uri(target)
        .header(HOST, host)
        .body(Empty::<Bytes>::new())
        .map_err(io::Error::other)?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.map_err(io::Error::other)?;
    let driver = AbortOnDropHandle::new(tokio::spawn(connection.with_upgrades()));
    let response = sender.send_request(request).await.map_err(io::Error::other)?;
    if is_connect && response.status().is_success() {
        driver.await?.map_err(io::Error::other)?;
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    #[derive(Clone, Default)]
    struct LogCapture(Arc<Mutex<Vec<u8>>>);

    impl io::Write for LogCapture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn rejects_invalid_urls_before_contacting_the_proxy() {
        let proxy = "127.0.0.1:0".parse().unwrap();
        for url in ["invalid", "file:///test.pac", "ftp://example.test/"] {
            assert_eq!(probe(proxy, url).await.unwrap_err(), "Enter a valid HTTP or HTTPS URL.");
        }
        assert_eq!(
            probe(proxy, "https://user:password@example.test").await.unwrap_err(),
            "Enter a URL without embedded credentials."
        );
    }

    #[tokio::test]
    async fn successful_connect_followed_by_invalid_tls_is_a_transport_error() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert_eq!(line, "CONNECT example.test:443 HTTP/1.1\r\n");
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
            }
            let socket = reader.get_mut();
            socket
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await
                .unwrap();
            let mut record = [0; 5];
            socket.read_exact(&mut record).await.unwrap();
            assert_eq!(record[0], 22);
            socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        });
        assert!(probe(proxy, "https://example.test/").await.is_err());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn cancelling_a_probe_closes_a_connection_waiting_for_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = listener.local_addr().unwrap();
        let probe = tokio::spawn(probe(proxy, "http://example.test/"));
        let (stream, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        assert!(line.starts_with("GET "));
        probe.abort();
        assert!(probe.await.unwrap_err().is_cancelled());
        timeout(Duration::from_secs(2), reader.read_to_end(&mut Vec::new()))
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn reports_proxy_responses_for_http_and_rejected_https_tunnels() {
        // Keep both dispatchers alive so tracing considers both filters even when
        // another test first hits a probe callsite on a thread without a subscriber.
        let captures = [tracing::Level::DEBUG, tracing::Level::TRACE].map(|level| {
            let capture = LogCapture::default();
            let writer = capture.clone();
            let subscriber = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_env_filter(format!("rs_proxy_facade_lib={level}"))
                .with_writer(move || writer.clone())
                .finish();
            (level, tracing::Dispatch::new(subscriber), capture)
        });
        for (level, dispatch, capture) in &captures {
            let _guard = tracing::dispatcher::set_default(dispatch);
            check_probe_logs(*level, capture).await;
        }
    }

    async fn check_probe_logs(level: tracing::Level, capture: &LogCapture) {
        for (url, request_line, status, stage) in [
            (
                "http://example.test/",
                "GET http://example.test/ HTTP/1.1",
                200,
                "httpRequest",
            ),
            (
                "http://example.test/",
                "GET http://example.test/ HTTP/1.1",
                502,
                "httpRequest",
            ),
            (
                "http://example.test/report?q=1#fragment",
                "GET http://example.test/report?q=1 HTTP/1.1",
                404,
                "httpRequest",
            ),
            (
                "https://example.test:8443/report",
                "CONNECT example.test:8443 HTTP/1.1",
                502,
                "proxyConnect",
            ),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let proxy = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut stream = BufReader::new(stream);
                let mut line = String::new();
                stream.read_line(&mut line).await.unwrap();
                assert_eq!(line.trim_end(), request_line);
                stream
                    .get_mut()
                    .write_all(format!("HTTP/1.1 {status} Error\r\nContent-Length: 0\r\n\r\n").as_bytes())
                    .await
                    .unwrap();
            });
            let result = probe(proxy, url).await.unwrap();
            assert_eq!(
                serde_json::to_value(result).unwrap(),
                serde_json::json!({ "status": status, "stage": stage })
            );
            server.await.unwrap();
        }
        let logs = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
        assert!(logs.contains("example.test") && logs.contains("Connection test completed"));
        assert_eq!(
            logs.contains("Connection test progress"),
            level == tracing::Level::TRACE
        );
        assert!(logs.contains("HTTP GET via proxy") && logs.contains("status=404"));
        assert!(logs.contains("proxy CONNECT") && logs.contains("status=502"));
        assert!(!logs.contains("/report") && !logs.contains("q=1") && !logs.contains("#fragment"));
    }
}
