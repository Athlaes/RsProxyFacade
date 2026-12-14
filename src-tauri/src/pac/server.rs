use std::{convert::Infallible, sync::Arc};

use display_error_chain::ErrorChainExt;
use http::{
    Method, Request, Response, StatusCode,
    header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE},
};
use http_body_util::Full;
use hyper::{
    body::{Bytes, Incoming},
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use serde::Serialize;
use thiserror::Error;
use tokio::{
    io,
    net::TcpListener,
    task::{JoinError, JoinHandle},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{debug, error, info, trace, warn};

use crate::{
    ExecutionStatus,
    commands::PacServerCommand,
    pac_loader::{self, LoaderError},
    proxy::target_resolver,
};

#[derive(Error, Debug, Serialize)]
pub enum PacServerError {
    #[error(transparent)]
    PacLoading(#[from] LoaderError),
    #[error("Couldn't bind server to {host}:{port}")]
    Binding {
        host: String,
        port: u16,
        #[source]
        #[serde(skip_serializing)]
        source: io::Error,
    },
    #[error("Couldn't stop proxy pac server")]
    Stopping(
        #[from]
        #[serde(skip_serializing)]
        JoinError,
    ),
}

pub struct ProxyPacServer {
    pub address: std::net::SocketAddr,
    runtime: PacRuntime,
    join_handle: Option<JoinHandle<()>>,
}

#[derive(Clone)]
struct PacRuntime {
    cancel: CancellationToken,
    tasks: TaskTracker,
}

impl Drop for ProxyPacServer {
    fn drop(&mut self) {
        self.runtime.cancel.cancel();
    }
}

impl ProxyPacServer {
    pub async fn new(config: PacServerCommand) -> Result<ProxyPacServer, PacServerError> {
        let config = Arc::new(config);
        let pac_content = pac_loader::load_str(&config.pac_url).await?;
        debug!(bytes = pac_content.len(), "PAC script loaded");

        let pac_content_shared = Arc::new(pac_content);
        let localhost = config.host.eq_ignore_ascii_case("localhost");
        let host = if localhost {
            "127.0.0.1"
        } else {
            target_resolver::unbracket(&config.host)
        };
        let listener = TcpListener::bind((host, config.port))
            .await
            .map_err(|err| PacServerError::Binding {
                host: config.host.to_string(),
                port: config.port,
                source: err,
            })?;
        let address = listener.local_addr().map_err(|source| PacServerError::Binding {
            host: config.host.clone(),
            port: config.port,
            source,
        })?;
        let ipv6 = if localhost {
            let socket = TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, address.port()))
                .await
                .map_err(|source| PacServerError::Binding {
                    host: "::1".into(),
                    port: address.port(),
                    source,
                })?;
            Some(socket)
        } else {
            None
        };
        info!(%address, dual_loopback = localhost, "PAC server listening");
        let runtime = PacRuntime {
            cancel: CancellationToken::new(),
            tasks: TaskTracker::new(),
        };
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
                        error!(error = %err.chain(), "Cannot accept PAC connection");
                        runtime.cancel.cancel();
                        break;
                    }
                };
                stream.set_nodelay(true).unwrap_or_else(
                    |err| error!(error = %err.chain(), "Couldn't activate nodelay on listening pac server stream"),
                );
                trace!(%peer, "Accepted PAC client connection");
                let io = TokioIo::new(stream);
                let server_config = Arc::clone(&config);
                let pac_content = Arc::clone(&pac_content_shared);

                let cancel = runtime.cancel.clone();
                runtime.tasks.spawn(async move {
                    let connection = hyper::server::conn::http1::Builder::new()
                        .preserve_header_case(true)
                        .title_case_headers(true)
                        .serve_connection(
                            io,
                            service_fn(move |req| {
                                Self::serve_pac(req, Arc::clone(&server_config), Arc::clone(&pac_content))
                            }),
                        )
                        .with_upgrades();
                    tokio::select! {
                        biased;
                        _ = cancel.cancelled() => {},
                        result = connection => {
                            if let Err(err) = result {
                                warn!(error = %err.chain(), "PAC client connection failed");
                            }
                        },
                    }
                });
            }
            drop((listener, ipv6));
            runtime.tasks.close();
            runtime.tasks.wait().await;
            info!("PAC server stopped");
        });
        Ok(ProxyPacServer {
            address,
            runtime: server_runtime,
            join_handle: Some(handle),
        })
    }

    pub async fn shutdown(&mut self) -> Result<(), PacServerError> {
        self.runtime.cancel.cancel();
        if let Some(handle) = self.join_handle.take()
            && let Err(err) = handle.await
        {
            return Err(err.into());
        }
        Ok(())
    }

    pub fn proxy_status(&self) -> ExecutionStatus {
        if self.runtime.cancel.is_cancelled() || self.join_handle.as_ref().is_none_or(|handle| handle.is_finished()) {
            ExecutionStatus::Fail
        } else {
            ExecutionStatus::Success
        }
    }

    async fn serve_pac(
        request: Request<Incoming>,
        _: Arc<PacServerCommand>,
        pac_content: Arc<String>,
    ) -> Result<Response<Full<Bytes>>, Infallible> {
        let mut response = Response::new(Full::new(Bytes::new()));

        if request.uri().path() != "/proxy.pac" {
            *response.status_mut() = StatusCode::NOT_FOUND;
            debug!(method = %request.method(), status = %response.status(), "Unknown PAC endpoint");
            return Ok(response);
        }

        if request.method() != Method::GET && request.method() != Method::HEAD {
            *response.status_mut() = StatusCode::METHOD_NOT_ALLOWED;
            debug!(method = %request.method(), status = %response.status(), "Unsupported PAC request method");
            response.headers_mut().insert(ALLOW, "GET, HEAD".parse().unwrap());
            return Ok(response);
        }

        response
            .headers_mut()
            .insert(CONTENT_TYPE, "application/x-ns-proxy-autoconfig".parse().unwrap());
        response
            .headers_mut()
            .insert(CACHE_CONTROL, "no-store".parse().unwrap());

        if request.method() == Method::GET {
            *response.body_mut() = Full::new(Bytes::copy_from_slice(pac_content.as_bytes()));
        }

        trace!(method = %request.method(), status = %response.status(), "PAC response ready");
        Ok(response)
    }
}
