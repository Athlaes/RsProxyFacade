use std::{future::Future, net::SocketAddr, sync::Arc};

use crate::commands::ProxyModeCommand;
use crate::pac_loader;
use crate::proxy::resolver_cache::ResolverCache;
use crate::proxy::target_resolver::{self, ResolvedDestination};
use crate::system::proxy_settings::{SystemProxyError, SystemProxyMode, read_system_proxy};
use crate::{ExecutionStatus, commands::ProxyServerCommand};
use display_error_chain::ErrorChainExt;
use http_body_util::{BodyExt, Empty, Full, combinators::BoxBody};
use hyper::{Method, Request, Response, body::Bytes, client, server, service::service_fn, upgrade::Upgraded};
use hyper_util::rt::TokioIo;
use proxy_watch::pac::PacScript;
use serde::Serialize;
use tokio::sync::Mutex;
use tokio::{
    io,
    net::{TcpListener, TcpStream, ToSocketAddrs, lookup_host},
    task::{JoinError, JoinHandle},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{debug, error, info, warn};

#[derive(thiserror::Error, Debug, Serialize)]
pub enum ProxyServerError {
    #[error(transparent)]
    SystemSettings(#[from] SystemProxyError),
    #[error(transparent)]
    PacLoad(#[from] crate::pac_loader::LoaderError),
    #[error("Couldn't start proxy server on {host}:{port}")]
    Binding {
        host: String,
        port: u16,
        #[source]
        #[serde(skip_serializing)]
        source: io::Error,
    },
    #[error("Couldn't stop proxy server")]
    Stopping(
        #[from]
        #[serde(skip_serializing)]
        JoinError,
    ),
}

pub struct ProxyServer {
    pub config: Arc<ProxyServerConfig>,
    runtime: Arc<ProxyRuntime>,
    join_handle: Option<JoinHandle<()>>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProxyServerConfig {
    pub host: String,
    pub port: u16,
    pub proxy_mode: ProxyMode,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    Direct,
    Manual {
        host: String,
        port: u16,
        bypass: String,
    },
    Pac {
        url: String,
        #[serde(skip_serializing)]
        pac_file: Arc<PacScript>,
    },
}

// Shared by the listener, HTTP connections and CONNECT tunnels.
struct ProxyRuntime {
    resolver_cache: Mutex<ResolverCache>,
    listeners: Vec<SocketAddr>,
    cancel: CancellationToken,
    tasks: TaskTracker,
}

impl ProxyRuntime {
    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        let cancel = self.cancel.clone();
        self.tasks.spawn(async move {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {},
                _ = future => {},
            }
        });
    }
}

impl Drop for ProxyServer {
    fn drop(&mut self) {
        self.runtime.cancel.cancel();
    }
}

impl ProxyMode {
    pub(super) async fn from_command(proxy_mode_command: ProxyModeCommand) -> Result<Self, ProxyServerError> {
        Ok(match proxy_mode_command {
            ProxyModeCommand::Direct => ProxyMode::Direct,
            ProxyModeCommand::Manual { host, port, bypass } => ProxyMode::Manual { host, port, bypass },
            ProxyModeCommand::System => ProxyMode::from_system(read_system_proxy()?).await?,
            ProxyModeCommand::Pac { url } => ProxyMode::Pac {
                url: url.clone(),
                pac_file: Arc::new(pac_loader::load_script(&url).await?),
            },
        })
    }

    async fn from_system(proxy_mode_system: SystemProxyMode) -> Result<Self, ProxyServerError> {
        Ok(match proxy_mode_system {
            SystemProxyMode::Direct => ProxyMode::Direct,
            SystemProxyMode::Pac { url } => ProxyMode::Pac {
                url: url.clone(),
                pac_file: Arc::new(pac_loader::load_script(&url).await?),
            },
            SystemProxyMode::Manual { host, port, bypass } => ProxyMode::Manual { host, port, bypass },
        })
    }
}

impl ProxyServerConfig {
    async fn new(command: ProxyServerCommand) -> Result<Self, ProxyServerError> {
        Ok(Self {
            host: command.host,
            port: command.port,
            proxy_mode: ProxyMode::from_command(command.proxy_mode).await?,
        })
    }
}

impl ProxyServer {
    pub fn listener_address(&self) -> SocketAddr {
        self.runtime.listeners[0]
    }

    pub async fn new(command: ProxyServerCommand) -> Result<Self, ProxyServerError> {
        let mut config = ProxyServerConfig::new(command).await?;
        let localhost = config.host.eq_ignore_ascii_case("localhost");
        let host = if localhost {
            "127.0.0.1"
        } else {
            target_resolver::unbracket(&config.host)
        };

        let listener = TcpListener::bind((host, config.port))
            .await
            .map_err(|err| ProxyServerError::Binding {
                host: config.host.to_string(),
                port: config.port,
                source: err,
            })?;

        let address = listener.local_addr().map_err(|err| ProxyServerError::Binding {
            host: config.host.clone(),
            port: config.port,
            source: err,
        })?;
        config.port = address.port();
        let mut listeners = vec![address];
        let ipv6 = if localhost {
            let address = SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, config.port));
            let socket = TcpListener::bind(address)
                .await
                .map_err(|source| ProxyServerError::Binding {
                    host: "::1".into(),
                    port: config.port,
                    source,
                })?;
            listeners.push(address);
            Some(socket)
        } else {
            None
        };
        info!(?listeners, "Proxy server listening");
        let cancel = CancellationToken::new();
        let runtime = Arc::new(ProxyRuntime {
            resolver_cache: Mutex::new(ResolverCache::default()),
            listeners,
            cancel: cancel.clone(),
            tasks: TaskTracker::new(),
        });
        let config = Arc::new(config);

        let server_config = config.clone();
        let server_runtime = runtime.clone();
        let handle = tokio::task::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    biased;
                    _ = runtime.cancel.cancelled() => break,
                    accepted = async {
                        match &ipv6 {
                            Some(ipv6) => tokio::select! {
                                result = listener.accept() => result,
                                result = ipv6.accept() => result,
                            },
                            None => listener.accept().await,
                        }
                    } => accepted,
                };
                let (stream, peer) = match accepted {
                    Ok(connection) => connection,
                    Err(err) => {
                        error!(error = %err.chain(), "Cannot accept proxy connection");
                        runtime.cancel.cancel();
                        break;
                    }
                };
                stream.set_nodelay(true).unwrap_or_else(
                    |err| error!(error = %err.chain(), "Couldn't activate nodelay on listening proxy server stream"),
                );
                debug!(%peer, "Accepted proxy client connection");
                let io = TokioIo::new(stream);
                let connection_runtime = runtime.clone();
                let config = config.clone();

                runtime.spawn(async move {
                    if let Err(err) = server::conn::http1::Builder::new()
                        .preserve_header_case(true)
                        .title_case_headers(true)
                        .serve_connection(
                            io,
                            service_fn(move |req| Self::proxy_req(req, config.clone(), connection_runtime.clone())),
                        )
                        .with_upgrades()
                        .await
                    {
                        warn!(error = %err.chain(), "Proxy client connection failed");
                    }
                });
            }
            drop((listener, ipv6));
            runtime.tasks.close();
            runtime.tasks.wait().await;
        });
        Ok(ProxyServer {
            config: server_config,
            runtime: server_runtime,
            join_handle: Some(handle),
        })
    }

    pub async fn shutdown(&mut self) -> Result<(), ProxyServerError> {
        self.runtime.cancel.cancel();
        if let Some(handle) = self.join_handle.take()
            && let Err(err) = handle.await
        {
            return Err(ProxyServerError::from(err));
        }
        info!(listener = %self.runtime.listeners[0], "Proxy server stopped");
        Ok(())
    }

    pub fn proxy_status(&self) -> ExecutionStatus {
        if self.runtime.cancel.is_cancelled() || self.join_handle.as_ref().is_none_or(|handle| handle.is_finished()) {
            ExecutionStatus::Fail
        } else {
            ExecutionStatus::Success
        }
    }

    async fn proxy_req(
        mut req: Request<hyper::body::Incoming>,
        config: Arc<ProxyServerConfig>,
        runtime: Arc<ProxyRuntime>,
    ) -> Result<Response<BoxBody<Bytes, hyper::Error>>, hyper::Error> {
        req.headers_mut().remove(http::header::PROXY_AUTHORIZATION);
        let routes = match target_resolver::resolve_destination(&req, &config, &runtime.resolver_cache).await {
            Ok(routes) => {
                debug!(count = routes.len(), method = %req.method(), "Resolved proxy routes");
                routes
            }
            Err(err) => {
                warn!(error = %err.chain(), "Failed to resolve proxy routes");
                return Ok(Self::error_response(http::StatusCode::BAD_GATEWAY));
            }
        };
        let connect = req.method() == Method::CONNECT;
        let Some(authority) = req.uri().authority().cloned() else {
            return Ok(Self::error_response(http::StatusCode::BAD_REQUEST));
        };
        if authority.as_str().contains('@')
            || (connect && authority.port_u16().is_none())
            || (!connect && req.uri().scheme_str() != Some("http"))
        {
            return Ok(Self::error_response(http::StatusCode::BAD_REQUEST));
        }
        let destination_host = authority.host().trim_start_matches('[').trim_end_matches(']');
        let destination_port = authority.port_u16().unwrap_or(80);
        let (route, stream) =
            match Self::connect_routes(routes, destination_host, destination_port, &runtime.listeners).await {
                Ok(selected) => selected,
                Err(status) => return Ok(Self::error_response(status)),
            };

        if connect {
            match &route {
                ResolvedDestination::Direct => Self::spawn_tunnel(req, stream, &runtime),
                ResolvedDestination::HttpProxy { .. } => {
                    match Self::connect_upstream(stream, authority.as_str(), &runtime).await {
                        Ok(upgraded) => Self::spawn_tunnel(req, TokioIo::new(upgraded), &runtime),
                        Err(status) => return Ok(Self::error_response(status)),
                    }
                }
            }
            return Ok(Response::new(
                Empty::<Bytes>::new()
                    .map_err(|never| -> hyper::Error { match never {} })
                    .boxed(),
            ));
        }

        // Origins expect origin-form; forward proxies expect absolute-form.
        if matches!(route, ResolvedDestination::Direct) {
            let path = req.uri().path_and_query().map(|path| path.as_str()).unwrap_or("/");
            let uri = match path.parse::<http::Uri>() {
                Ok(uri) => uri,
                Err(err) => {
                    warn!(error = %err.chain(), "Invalid forwarding request");
                    return Ok(Self::error_response(http::StatusCode::BAD_REQUEST));
                }
            };
            *req.uri_mut() = uri;
        }
        Self::strip_hop_headers(req.headers_mut());
        let host_header = match http::HeaderValue::from_str(authority.as_str()) {
            Ok(value) => value,
            Err(err) => {
                warn!(error = %err.chain(), "Invalid forwarding request");
                return Ok(Self::error_response(http::StatusCode::BAD_REQUEST));
            }
        };
        req.headers_mut().insert(http::header::HOST, host_header);
        let (mut sender, conn) = match client::conn::http1::handshake(TokioIo::new(stream)).await {
            Ok(connection) => connection,
            Err(err) => return Ok(Self::upstream_error_response(err)),
        };
        let connection_cancel = CancellationToken::new();
        let connection_guard = connection_cancel.clone().drop_guard();
        runtime.spawn(async move {
            tokio::select! {
                _ = connection_cancel.cancelled() => {},
                result = conn => if let Err(err) = result { warn!(error = %err.chain(), "HTTP connection failed"); },
            }
        });
        let mut response = match sender.send_request(req).await {
            Ok(response) => response,
            Err(err) => return Ok(Self::upstream_error_response(err)),
        };
        debug!(status = %response.status(), "Received HTTP response from destination route");
        if response.status() == http::StatusCode::PROXY_AUTHENTICATION_REQUIRED {
            // TODO: implement upstream authentication.
            warn!("Proxy authentication required; returning 407");
            return Ok(Self::error_response(http::StatusCode::PROXY_AUTHENTICATION_REQUIRED));
        }
        // Upgrades other than CONNECT are not supported by this forwarding path.
        if response.status() == http::StatusCode::SWITCHING_PROTOCOLS {
            return Ok(Self::error_response(http::StatusCode::BAD_GATEWAY));
        }
        Self::strip_hop_headers(response.headers_mut());
        response.headers_mut().remove(http::header::PROXY_AUTHENTICATE);
        // Keep the driver alive for the streaming response; all earlier error paths
        // cancel it, including an authentication rejection during an upload.
        connection_guard.disarm();
        Ok(response.map(|body| body.boxed()))
    }

    async fn connect_upstream(
        stream: TcpStream,
        authority: &str,
        runtime: &ProxyRuntime,
    ) -> Result<Upgraded, http::StatusCode> {
        let (mut sender, conn) = client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|err| {
                warn!(error = %err.chain(), "Upstream CONNECT handshake failed");
                http::StatusCode::BAD_GATEWAY
            })?;
        let connection_cancel = CancellationToken::new();
        let _connection_guard = connection_cancel.clone().drop_guard();
        runtime.spawn(async move {
            tokio::select! {
                _ = connection_cancel.cancelled() => {},
                result = conn.with_upgrades() => if let Err(err) = result { warn!(error = %err.chain(), "Upstream CONNECT failed"); },
            }
        });
        let request = Request::builder()
            .method(Method::CONNECT)
            .uri(authority)
            .header(http::header::HOST, authority)
            .body(Empty::<Bytes>::new())
            .map_err(|err| {
                warn!(error = %err.chain(), "Could not build CONNECT request");
                http::StatusCode::BAD_REQUEST
            })?;
        let response = sender.send_request(request).await.map_err(|err| {
            warn!(error = %err.chain(), "Could not send upstream CONNECT request");
            http::StatusCode::BAD_GATEWAY
        })?;
        debug!(status = %response.status(), "Received upstream CONNECT response");
        if response.status() == http::StatusCode::PROXY_AUTHENTICATION_REQUIRED {
            // TODO: implement upstream authentication.
            warn!("Upstream CONNECT requires authentication; returning 407");
            return Err(http::StatusCode::PROXY_AUTHENTICATION_REQUIRED);
        }
        if !response.status().is_success() {
            warn!(status = %response.status(), "Upstream rejected CONNECT");
            return Err(if response.status() == http::StatusCode::GATEWAY_TIMEOUT {
                http::StatusCode::GATEWAY_TIMEOUT
            } else {
                http::StatusCode::BAD_GATEWAY
            });
        }
        // Keep Hyper's buffered tunnel bytes instead of extracting the raw TCP stream.
        hyper::upgrade::on(response).await.map_err(|err| {
            warn!(error = %err.chain(), "Could not upgrade upstream CONNECT tunnel");
            http::StatusCode::BAD_GATEWAY
        })
    }

    fn spawn_tunnel<T>(req: Request<hyper::body::Incoming>, stream: T, runtime: &ProxyRuntime)
    where
        T: io::AsyncRead + io::AsyncWrite + Unpin + Send + 'static,
    {
        runtime.spawn(async move {
            match hyper::upgrade::on(req).await {
                Ok(upgraded) => {
                    if let Err(err) = Self::tunnel(upgraded, stream).await {
                        warn!(error = %err.chain(), "Tunnel failed");
                    }
                }
                Err(err) => warn!(error = %err.chain(), "Client upgrade failed"),
            }
        });
    }

    fn strip_hop_headers(headers: &mut http::HeaderMap) {
        let nominated: Vec<_> = headers
            .get_all(http::header::CONNECTION)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .filter_map(|name| http::HeaderName::from_bytes(name.trim().as_bytes()).ok())
            .collect();
        for name in nominated {
            headers.remove(name);
        }
        for name in [
            "connection",
            "proxy-connection",
            "keep-alive",
            "te",
            "trailer",
            "transfer-encoding",
            "upgrade",
            "proxy-authorization",
        ] {
            headers.remove(name);
        }
    }

    async fn connect_routes(
        routes: Vec<ResolvedDestination>,
        destination_host: &str,
        destination_port: u16,
        listeners: &[SocketAddr],
    ) -> Result<(ResolvedDestination, TcpStream), http::StatusCode> {
        let count = routes.len();
        let mut last_status = http::StatusCode::BAD_GATEWAY;
        for (index, route) in routes.into_iter().enumerate() {
            let (host, port, kind) = match &route {
                ResolvedDestination::Direct => (destination_host, destination_port, "direct"),
                ResolvedDestination::HttpProxy { host, port } => {
                    (host.trim_start_matches('[').trim_end_matches(']'), *port, "http_proxy")
                }
            };
            let attempt = index + 1;
            debug!(attempt, count, route = kind, port, "Trying route candidate");
            match Self::connect_destination((host, port), listeners).await {
                Ok(stream) => {
                    debug!(attempt, route = kind, peer = ?stream.peer_addr().ok(), "Route connected");
                    return Ok((route, stream));
                }
                Err(http::StatusCode::FORBIDDEN) => return Err(http::StatusCode::FORBIDDEN),
                Err(status) => last_status = status,
            }
            debug!(attempt, count, status = %last_status, "Route candidate failed");
        }
        warn!(count, status = %last_status, "No route connected");
        Err(last_status)
    }

    async fn connect_destination(
        address: impl ToSocketAddrs,
        listeners: &[SocketAddr],
    ) -> Result<TcpStream, http::StatusCode> {
        let addresses: Vec<_> = lookup_host(address)
            .await
            .map_err(Self::connection_error_status)?
            .collect();
        // Check all candidates before connecting. Reuse these IPs to avoid a
        // second DNS lookup returning an unchecked listener address.
        if addresses
            .iter()
            .any(|address| listeners.iter().any(|listener| Self::is_listener(*address, *listener)))
        {
            warn!("Blocked a destination pointing back to the proxy listener");
            return Err(http::StatusCode::FORBIDDEN);
        }
        TcpStream::connect(addresses.as_slice())
            .await
            .inspect(|stream| {
                stream.set_nodelay(true).unwrap_or_else(
                    |err| error!(error = %err.chain(), "Couldn't activate nodelay on outgoing proxy server stream"),
                );
            })
            .map_err(Self::connection_error_status)
    }

    fn is_listener(address: SocketAddr, listener: SocketAddr) -> bool {
        if address.port() != listener.port() {
            return false;
        }
        let destination = address.ip().to_canonical();
        let local = listener.ip().to_canonical();
        if destination == local || destination.is_unspecified() {
            return true;
        }
        // A wildcard listener also accepts connections on local interface IPs.
        // Binding an ephemeral UDP socket checks local ownership without traffic.
        local.is_unspecified()
            && (destination.is_loopback() || std::net::UdpSocket::bind(SocketAddr::new(destination, 0)).is_ok())
    }

    fn connection_error_status(err: std::io::Error) -> http::StatusCode {
        warn!(error = %err.chain(), "Destination resolution or connection failed");
        if err.kind() == std::io::ErrorKind::TimedOut {
            http::StatusCode::GATEWAY_TIMEOUT
        } else {
            http::StatusCode::BAD_GATEWAY
        }
    }

    fn upstream_error_response(err: hyper::Error) -> Response<BoxBody<Bytes, hyper::Error>> {
        warn!(error = %err.chain(), "Destination HTTP exchange failed");
        Self::error_response(if err.is_timeout() {
            http::StatusCode::GATEWAY_TIMEOUT
        } else {
            http::StatusCode::BAD_GATEWAY
        })
    }

    fn error_response(status: http::StatusCode) -> Response<BoxBody<Bytes, hyper::Error>> {
        debug!(%status, "Returning proxy error response");
        let message = match status {
            http::StatusCode::BAD_REQUEST => "Invalid proxy request",
            http::StatusCode::FORBIDDEN => "Destination is the local proxy listener",
            http::StatusCode::GATEWAY_TIMEOUT => "Destination timed out",
            _ => "Destination unavailable",
        };
        let mut response = Response::new(
            Full::new(Bytes::from_static(message.as_bytes()))
                .map_err(|never| match never {})
                .boxed(),
        );
        *response.status_mut() = status;
        // An upload may still have unread bytes when its destination fails.
        response
            .headers_mut()
            .insert(http::header::CONNECTION, http::HeaderValue::from_static("close"));
        response
    }

    // Forward traffic through the destination connection established before the 200.
    async fn tunnel<T: io::AsyncRead + io::AsyncWrite + Unpin>(
        upgraded: Upgraded,
        mut server: T,
    ) -> std::io::Result<()> {
        let mut upgraded = TokioIo::new(upgraded);

        debug!("CONNECT tunnel established");
        let (from_client, from_server) = tokio::io::copy_bidirectional(&mut upgraded, &mut server).await?;
        debug!(from_client, from_server, "CONNECT tunnel closed");

        Ok(())
    }
}

#[cfg(test)]
#[path = "server.test.rs"]
mod tests;
