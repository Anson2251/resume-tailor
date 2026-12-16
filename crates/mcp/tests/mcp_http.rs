use reqwest::header::{ACCEPT, CONTENT_TYPE};
use resume_tailor_mcp::{
    dispatch_tool, HttpMcpServer, HttpServerConfig, IpcClient, IpcResponse, IpcServer,
};
use resume_tailor_render::RenderEngine;
use resume_tailor_store::WorkspaceStore;
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

fn temp_dir() -> TempDir {
    #[cfg(unix)]
    {
        TempDir::new_in("/tmp").unwrap()
    }
    #[cfg(not(unix))]
    {
        TempDir::new().unwrap()
    }
}

const ACCEPT_STREAMABLE: &str = "application/json, text/event-stream";

/// Parse either a plain JSON response or an SSE (`text/event-stream`) response containing a
/// `data: {...}` JSON-RPC payload.
fn parse_mcp_body(content_type: &str, body: &str) -> Value {
    if content_type.contains("application/json") {
        return serde_json::from_str(body)
            .unwrap_or_else(|e| panic!("failed to parse JSON body: {e}\n{body}"));
    }
    if content_type.contains("text/event-stream") {
        for line in body.lines() {
            if let Some(rest) = line.strip_prefix("data:") {
                let data = rest.trim();
                if !data.is_empty() {
                    return serde_json::from_str(data)
                        .unwrap_or_else(|e| panic!("failed to parse SSE data: {e}\n{data}"));
                }
            }
        }
        panic!("no non-empty `data:` event found in SSE response:\n{body}");
    }
    panic!("unexpected content-type '{content_type}' with body:\n{body}");
}

fn start_test_ipc(dir: &TempDir) -> (IpcServer, std::path::PathBuf) {
    let ws_dir = dir.path().join("workspace");
    let sock = dir.path().join("gui.sock");

    let store = WorkspaceStore::new(&ws_dir);
    let (_, mut ws) = store.init().unwrap();
    ws.master.contact.full_name = "Jane Doe".into();
    ws.master.default_title = "Software Engineer".into();
    store.save_master(&ws.master).unwrap();

    let state = Arc::new(Mutex::new(ws));
    let state_srv = state.clone();
    let store_srv = store.clone();

    let server = IpcServer::start(&sock, move |req| {
        let mut guard = state_srv.lock().unwrap();
        let engine = RenderEngine::new(None);
        match dispatch_tool(&mut guard, &store_srv, &engine, None, &req.tool, &req.arguments) {
            Ok(val) => IpcResponse {
                id: req.id,
                ok: true,
                result: Some(val),
                error: None,
            },
            Err(err) => IpcResponse {
                id: req.id,
                ok: false,
                result: None,
                error: Some(err),
            },
        }
    })
    .unwrap();

    (server, sock)
}

fn ephemeral_http_config(stateless: bool) -> HttpServerConfig {
    HttpServerConfig {
        bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        path: "/mcp".to_string(),
        stateless,
        json_response: stateless,
    }
}

#[tokio::test]
async fn streamable_http_session_lifecycle_tools_and_prompts() {
    let dir = temp_dir();
    let (_ipc, sock) = start_test_ipc(&dir);
    let http_srv =
        HttpMcpServer::start(IpcClient::new(&sock), ephemeral_http_config(false)).unwrap();
    let url = http_srv.url();
    let client = reqwest::Client::new();

    // 1. Initialize session.
    let init_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "test-client", "version": "0.1.0" }
            }
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(init_resp.status(), 200);
    let session_id = init_resp
        .headers()
        .get("mcp-session-id")
        .expect("missing Mcp-Session-Id header")
        .to_str()
        .unwrap()
        .to_string();
    assert!(!session_id.is_empty());

    let ct = init_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let init_body = init_resp.text().await.unwrap();
    let init_json = parse_mcp_body(&ct, &init_body);
    assert_eq!(init_json["result"]["serverInfo"]["name"], "resume-tailor");
    assert!(init_json["result"]["capabilities"]["tools"].is_object());
    assert!(init_json["result"]["capabilities"]["prompts"].is_object());

    // 2. Send notifications/initialized.
    let notif_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .header("Mcp-Session-Id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(notif_resp.status(), 202);

    // 3. List tools.
    let tools_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .header("Mcp-Session-Id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(tools_resp.status(), 200);
    let ct = tools_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let tools_json = parse_mcp_body(&ct, &tools_resp.text().await.unwrap());
    let tools = tools_json["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "create_pulse"));
    assert!(tools.iter().any(|t| t["name"] == "list_pulses"));

    // 4. List & get prompts.
    let prompts_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .header("Mcp-Session-Id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "prompts/list",
            "params": {}
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(prompts_resp.status(), 200);
    let ct = prompts_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let prompts_json = parse_mcp_body(&ct, &prompts_resp.text().await.unwrap());
    let prompts = prompts_json["result"]["prompts"].as_array().unwrap();
    assert_eq!(prompts.len(), 3);
    let first_prompt_name = prompts[0]["name"].as_str().unwrap().to_string();

    let get_prompt_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .header("Mcp-Session-Id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "prompts/get",
            "params": { "name": first_prompt_name }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(get_prompt_resp.status(), 200);
    let ct = get_prompt_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let prompt_json = parse_mcp_body(&ct, &get_prompt_resp.text().await.unwrap());
    assert!(!prompt_json["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .is_empty());

    // 5. Call create_pulse and verify via list_pulses.
    let create_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .header("Mcp-Session-Id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "create_pulse",
                "arguments": { "name": "HTTP Cycle" }
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(create_resp.status(), 200);
    let ct = create_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let create_json = parse_mcp_body(&ct, &create_resp.text().await.unwrap());
    assert_ne!(create_json["result"]["isError"], json!(true));

    let list_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .header("Mcp-Session-Id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "list_pulses",
                "arguments": {}
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(list_resp.status(), 200);
    let ct = list_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let list_json = parse_mcp_body(&ct, &list_resp.text().await.unwrap());
    let text = list_json["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("HTTP Cycle"), "expected HTTP Cycle in: {text}");

    // 6. Terminate session via DELETE.
    let del_resp = client
        .delete(&url)
        .header("Mcp-Session-Id", &session_id)
        .send()
        .await
        .unwrap();
    assert!(
        del_resp.status().is_success(),
        "DELETE failed with {}",
        del_resp.status()
    );
}

#[tokio::test]
async fn streamable_http_stateless_json_mode() {
    let dir = temp_dir();
    let (_ipc, sock) = start_test_ipc(&dir);
    let http_srv =
        HttpMcpServer::start(IpcClient::new(&sock), ephemeral_http_config(true)).unwrap();
    let url = http_srv.url();
    let client = reqwest::Client::new();

    // Direct tools/list without prior initialize or session ID.
    let resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {}
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 200);
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        ct.contains("application/json"),
        "expected JSON response in stateless mode, got {ct}"
    );
    let body: Value = resp.json().await.unwrap();
    assert!(!body["result"]["tools"].as_array().unwrap().is_empty());

    // Direct tools/call without session ID.
    let call_resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "list_pulses",
                "arguments": {}
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(call_resp.status(), 200);
    let call_body: Value = call_resp.json().await.unwrap();
    assert_ne!(call_body["result"]["isError"], json!(true));
}

#[tokio::test]
async fn streamable_http_returns_clear_error_when_gui_not_running() {
    let dir = temp_dir();
    let missing_sock = dir.path().join("nonexistent.sock");
    let http_srv =
        HttpMcpServer::start(IpcClient::new(&missing_sock), ephemeral_http_config(true)).unwrap();
    let url = http_srv.url();
    let client = reqwest::Client::new();

    let resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "list_pulses",
                "arguments": {}
            }
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["result"]["isError"], json!(true));
    let msg = body["result"]["content"][0]["text"].as_str().unwrap();
    assert!(msg.contains("GUI is not running"), "got: {msg}");
}

#[tokio::test]
async fn streamable_http_render_preview_returns_metadata_and_png_image_blocks() {
    use base64::Engine as _;

    let dir = temp_dir();
    let (_ipc, sock) = start_test_ipc(&dir);
    let http_srv =
        HttpMcpServer::start(IpcClient::new(&sock), ephemeral_http_config(true)).unwrap();
    let url = http_srv.url();
    let client = reqwest::Client::new();

    // Render master resume preview at 96 DPI.
    let resp = client
        .post(&url)
        .header(ACCEPT, ACCEPT_STREAMABLE)
        .header(CONTENT_TYPE, "application/json")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": {
                    "kind": "resume",
                    "scope": { "kind": "master" },
                    "dpi": 96
                }
            }
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_ne!(body["result"]["isError"], json!(true), "body: {body}");

    let content = body["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 2, "expected [text, image] blocks: {content:?}");

    // Block 0: clean metadata text without `_mcp_images`.
    assert_eq!(content[0]["type"], "text");
    let meta: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(meta["kind"], "resume");
    assert_eq!(meta["page_count"], 1);
    assert!(meta.get("_mcp_images").is_none());

    // Block 1: native MCP image block with valid PNG bytes.
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/png");
    let b64 = content[1]["data"].as_str().unwrap();
    let png = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
    assert!(
        png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "expected PNG magic header, got {} bytes",
        png.len()
    );
}
