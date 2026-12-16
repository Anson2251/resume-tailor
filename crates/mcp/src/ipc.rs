use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(not(unix))]
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error(
        "Resume Tailor GUI is not running (could not connect to {path}). \
         Please open Resume Tailor first — headless MCP mode is intentionally unsupported \
         so you can see what the agent is doing."
    )]
    GuiNotRunning { path: PathBuf },

    #[error("IPC I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("IPC JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IPC connection closed unexpectedly")]
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequest {
    pub id: u64,
    pub tool: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Default per-user IPC endpoint path for the running Resume Tailor GUI
/// (Unix domain socket on Unix; loopback TCP endpoint file on Windows).
pub fn default_socket_path() -> PathBuf {
    let dir = std::env::temp_dir();
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".into());
    dir.join(format!("resume-tailor-{user}.sock"))
}

/// Thin client used by `resume-tailor mcp` to forward tool calls to the running GUI process.
#[derive(Debug, Clone)]
pub struct IpcClient {
    socket_path: PathBuf,
}

impl IpcClient {
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
        }
    }

    pub fn call(&self, id: u64, tool: &str, arguments: Value) -> Result<IpcResponse, IpcError> {
        #[cfg(unix)]
        let stream = UnixStream::connect(&self.socket_path).map_err(|_| {
            IpcError::GuiNotRunning {
                path: self.socket_path.clone(),
            }
        })?;

        #[cfg(not(unix))]
        let stream = {
            let addr = std::fs::read_to_string(&self.socket_path).map_err(|_| {
                IpcError::GuiNotRunning {
                    path: self.socket_path.clone(),
                }
            })?;
            TcpStream::connect(addr.trim()).map_err(|_| IpcError::GuiNotRunning {
                path: self.socket_path.clone(),
            })?
        };

        call_over_stream(stream, id, tool, arguments)
    }
}

fn call_over_stream<S: Read + Write>(
    mut stream: S,
    id: u64,
    tool: &str,
    arguments: Value,
) -> Result<IpcResponse, IpcError> {
    let req = IpcRequest {
        id,
        tool: tool.to_string(),
        arguments,
    };
    let mut line = serde_json::to_string(&req)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    let n = reader.read_line(&mut resp_line)?;
    if n == 0 {
        return Err(IpcError::Closed);
    }
    let resp: IpcResponse = serde_json::from_str(&resp_line)?;
    Ok(resp)
}

/// Local IPC server hosted inside the running GUI main process.
pub struct IpcServer {
    socket_path: PathBuf,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl IpcServer {
    /// Start listening on `socket_path` and dispatch each incoming `IpcRequest` to `handler`.
    pub fn start<F>(socket_path: impl Into<PathBuf>, handler: F) -> Result<Self, IpcError>
    where
        F: Fn(IpcRequest) -> IpcResponse + Send + Sync + 'static,
    {
        let socket_path = socket_path.into();
        if socket_path.exists() {
            let _ = std::fs::remove_file(&socket_path);
        }
        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();
        let handler = Arc::new(handler);

        #[cfg(unix)]
        let handle = {
            let listener = UnixListener::bind(&socket_path)?;
            listener.set_nonblocking(true)?;
            thread::spawn(move || {
                while running_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let h = handler.clone();
                            thread::spawn(move || {
                                if let Ok(cloned) = stream.try_clone() {
                                    handle_connection(BufReader::new(cloned), stream, h);
                                }
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(std::time::Duration::from_millis(15));
                        }
                        Err(_) => break,
                    }
                }
            })
        };

        #[cfg(not(unix))]
        let handle = {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let addr = listener.local_addr()?;
            std::fs::write(&socket_path, addr.to_string())?;
            listener.set_nonblocking(true)?;
            thread::spawn(move || {
                while running_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let h = handler.clone();
                            thread::spawn(move || {
                                if let Ok(cloned) = stream.try_clone() {
                                    handle_connection(BufReader::new(cloned), stream, h);
                                }
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(std::time::Duration::from_millis(15));
                        }
                        Err(_) => break,
                    }
                }
            })
        };

        Ok(Self {
            socket_path,
            running,
            handle: Some(handle),
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

fn handle_connection<R, W, F>(mut reader: BufReader<R>, mut writer: W, handler: Arc<F>)
where
    R: Read,
    W: Write,
    F: Fn(IpcRequest) -> IpcResponse + Send + Sync + 'static,
{
    let mut line = String::new();
    while let Ok(n) = reader.read_line(&mut line) {
        if n == 0 {
            break;
        }
        let resp = match serde_json::from_str::<IpcRequest>(&line) {
            Ok(req) => handler(req),
            Err(e) => IpcResponse {
                id: 0,
                ok: false,
                result: None,
                error: Some(format!("invalid IPC request: {e}")),
            },
        };
        if let Ok(mut out) = serde_json::to_string(&resp) {
            out.push('\n');
            if writer.write_all(out.as_bytes()).is_err() {
                break;
            }
            let _ = writer.flush();
        }
        line.clear();
    }
}
