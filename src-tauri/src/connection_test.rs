use std::{io, net::SocketAddr, time::Duration};

use http::{Method, Request, Response, Uri, header::HOST};
use http_body_util::Empty;
use hyper::{
    body::{Bytes, Incoming},
    client::conn::http1,
};
use hyper_rustls::ConfigBuilderExt;
use hyper_util::rt::TokioIo;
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

pub(crate) async fn probe(proxy: SocketAddr, input: &str) -> Result<u16, String> {
    let mut url = tauri::Url::parse(input.trim()).map_err(|_| "Enter a valid HTTP or HTTPS URL.")?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err("Enter a valid HTTP or HTTPS URL.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Enter a URL without embedded credentials.".into());
    }
    url.set_fragment(None);
    let uri: Uri = url.as_str().parse().map_err(|_| "Invalid HTTP request URL.")?;
    timeout(Duration::from_secs(30), request_status(proxy, uri))
        .await
        .map_err(|_| "Connection test timed out.")?
        .map_err(|err| err.to_string())
}

async fn request_status(proxy: SocketAddr, uri: Uri) -> io::Result<u16> {
    let authority = uri
        .authority()
        .ok_or_else(|| io::Error::other("Missing destination host."))?;
    let socket = TcpStream::connect(proxy).await?;
    if uri.scheme_str() == Some("http") {
        let response = request(socket, Method::GET, uri.to_string(), authority.as_str()).await?;
        return Ok(response.status().as_u16());
    }

    let target = format!("{}:{}", authority.host(), authority.port_u16().unwrap_or(443));
    let tunnel = request(socket, Method::CONNECT, target.clone(), &target).await?;
    if !tunnel.status().is_success() {
        return Ok(tunnel.status().as_u16());
    }
    let tunnel = hyper::upgrade::on(tunnel).await.map_err(io::Error::other)?;
    let host = crate::proxy::target_resolver::unbracket(authority.host());
    let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
    let tls = tokio::task::spawn_blocking(|| {
        Ok::<_, io::Error>(ClientConfig::builder().with_native_roots()?.with_no_client_auth())
    })
    .await??;
    let stream = TlsConnector::from(std::sync::Arc::new(tls))
        .connect(name, TokioIo::new(tunnel))
        .await?;
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    let response = request(stream, Method::GET, path.to_owned(), authority.as_str()).await?;
    Ok(response.status().as_u16())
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
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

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
        for (url, request_line, status) in [
            (
                "http://example.test/report?q=1#fragment",
                "GET http://example.test/report?q=1 HTTP/1.1",
                404,
            ),
            (
                "https://example.test:8443/report",
                "CONNECT example.test:8443 HTTP/1.1",
                502,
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
            assert_eq!(probe(proxy, url).await.unwrap(), status);
            server.await.unwrap();
        }
    }
}
