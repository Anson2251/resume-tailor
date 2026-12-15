pub mod dispatch;
pub mod http;
pub mod ipc;
pub mod manuals;
pub mod prompts;
pub mod readable_id;
pub mod stdio;

pub use dispatch::{dispatch_tool, tool_definitions, ActivityEvent};
pub use http::{
    build_router, serve_http, HttpMcpServer, HttpServerConfig, DEFAULT_HTTP_BIND,
    DEFAULT_HTTP_PATH,
};
pub use ipc::{default_socket_path, IpcClient, IpcError, IpcRequest, IpcResponse, IpcServer};
pub use manuals::{available_manual_names, get_manual, manual_index, manuals, Manual};
pub use prompts::{get_prompt, prompt_definitions};
pub use readable_id::{decode_id, decode_uuid, encode_id, encode_json_uuids, encode_uuid};
pub use stdio::{serve_stdio, McpBridgeHandler};
