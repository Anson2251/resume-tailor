use crate::ipc::IpcClient;
use crate::stdio::McpBridgeHandler;
use axum::Router;
use rmcp::transport::streamable_http_server::{
    session::{local::LocalSessionManager, never::NeverSessionManager},
    StreamableHttpServerConfig, StreamableHttpService,
};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// Default bind address for the Streamable HTTP MCP server.
pub const DEFAULT_HTTP_BIND: SocketAddr =
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 8787);

/// Default HTTP endpoint path for the Streamable HTTP MCP server.
pub const DEFAULT_HTTP_PATH: &str = "/mcp";

/// Configuration for the Streamable HTTP MCP server.
#[derive(Debug, Clone)]
pub struct HttpServerConfig {
    /// Socket address to bind to (default: `127.0.0.1:8787`).
    pub bind: SocketAddr,
    /// HTTP path at which the MCP endpoint is mounted (default: `"/mcp"`).
    pub path: String,
    /// When true, disables legacy session tracking (`NeverSessionManager`) and prefers JSON responses.
    pub stateless: bool,
    /// When true (and in stateless mode), prefers `application/json` responses for simple calls.
    pub json_response: bool,
}

impl Default for HttpServerConfig {
    fn default() -> Self {
        Self {
            bind: DEFAULT_HTTP_BIND,
            path: DEFAULT_HTTP_PATH.to_string(),
            stateless: false,
            json_response: false,
        }
    }
}

impl HttpServerConfig {
    pub fn normalized_path(&self) -> String {
        normalize_path(&self.path)
    }
}

fn normalize_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    let with_leading = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    with_leading.trim_end_matches('/').to_string()
}

fn make_rmcp_config(
    config: &HttpServerConfig,
    ct: CancellationToken,
) -> StreamableHttpServerConfig {
    let mut rmcp_cfg = StreamableHttpServerConfig::default()
        .with_cancellation_token(ct)
        .with_legacy_session_mode(!config.stateless)
        .with_json_response(config.json_response || config.stateless);

    let ip = config.bind.ip();
    if ip.is_unspecified() {
        rmcp_cfg = rmcp_cfg.disable_allowed_hosts();
    } else if !ip.is_loopback() {
        let mut hosts = rmcp_cfg.allowed_hosts.clone();
        hosts.push(ip.to_string());
        rmcp_cfg = rmcp_cfg.with_allowed_hosts(hosts);
    }

    rmcp_cfg
}

/// Build an `axum::Router` serving the MCP Streamable HTTP endpoint.
pub fn build_router(
    client: IpcClient,
    config: &HttpServerConfig,
    ct: CancellationToken,
) -> Router {
    let path = config.normalized_path();
    let rmcp_cfg = make_rmcp_config(config, ct);

    if config.stateless {
        let service = StreamableHttpService::new(
            move || Ok(McpBridgeHandler::new(client.clone())),
            Arc::new(NeverSessionManager::default()),
            rmcp_cfg,
        );
        if path == "/" {
            Router::new().fallback_service(service)
        } else {
            Router::new().nest_service(&path, service)
        }
    } else {
        let service = StreamableHttpService::new(
            move || Ok(McpBridgeHandler::new(client.clone())),
            Arc::new(LocalSessionManager::default()),
            rmcp_cfg,
        );
        if path == "/" {
            Router::new().fallback_service(service)
        } else {
            Router::new().nest_service(&path, service)
        }
    }
}

/// Run the MCP Streamable HTTP server until interrupted (Ctrl-C).
pub async fn serve_http(
    client: IpcClient,
    config: HttpServerConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(config.bind).await?;
    let local_addr = listener.local_addr()?;
    let path = config.normalized_path();
    let ct = CancellationToken::new();
    let router = build_router(client, &config, ct.child_token());

    eprintln!("resume-tailor mcp (http) listening on http://{local_addr}{path}");

    let shutdown_ct = ct.clone();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            shutdown_ct.cancel();
        })
        .await?;

    Ok(())
}

/// Embedded Streamable HTTP MCP server hosted inside the running GUI main process (or tests).
///
/// Binds synchronously in [`HttpMcpServer::start`] so port conflicts are reported immediately
/// and [`HttpMcpServer::addr`] / [`HttpMcpServer::url`] reflect the real bound address (including
/// ephemeral port `0`). Stops cleanly when dropped.
pub struct HttpMcpServer {
    addr: SocketAddr,
    path: String,
    ct: CancellationToken,
    handle: Option<JoinHandle<()>>,
}

impl HttpMcpServer {
    pub fn start(client: IpcClient, mut config: HttpServerConfig) -> std::io::Result<Self> {
        let std_listener = StdTcpListener::bind(config.bind)?;
        std_listener.set_nonblocking(true)?;
        let addr = std_listener.local_addr()?;
        config.bind = addr;
        let path = config.normalized_path();

        let ct = CancellationToken::new();
        let thread_ct = ct.clone();

        let handle = thread::Builder::new()
            .name("resume-tailor-mcp-http".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async move {
                    let Ok(listener) = TcpListener::from_std(std_listener) else {
                        return;
                    };
                    let router = build_router(client, &config, thread_ct.child_token());
                    let _ = axum::serve(listener, router)
                        .with_graceful_shutdown(thread_ct.cancelled_owned())
                        .await;
                });
            })?;

        Ok(Self {
            addr,
            path,
            ct,
            handle: Some(handle),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn url(&self) -> String {
        format!("http://{}{}", self.addr, self.path)
    }
}

impl Drop for HttpMcpServer {
    fn drop(&mut self) {
        self.ct.cancel();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
