mod icons;
mod menu;
mod panels;
mod previewer;
mod state;
mod workbench;

use crate::icons::AppAssets;
use crate::state::AppState;
use crate::workbench::WorkbenchView;
use gpui_kit::*;
use resume_tailor_mcp::{
    default_socket_path, serve_http, serve_stdio, HttpMcpServer, HttpServerConfig, IpcClient,
    IpcServer, DEFAULT_HTTP_BIND,
};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // `resume-tailor mcp [--http] [--bind <addr>] [--host <ip>] [--port <n>] [--path </mcp>]
    //                    [--stateless] [--json-response] [--socket <path>]`
    if args.get(1).is_some_and(|a| a == "mcp") {
        let mcp_args = &args[2..];
        let socket_path = flag_value(mcp_args, "--socket")
            .map(PathBuf::from)
            .unwrap_or_else(default_socket_path);

        let use_http = has_flag(mcp_args, "--http")
            || matches!(
                flag_value(mcp_args, "--transport").as_deref(),
                Some("http" | "streamable-http")
            );

        let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
        let result = if use_http {
            let http_cfg = match parse_http_config(mcp_args) {
                Ok(cfg) => cfg,
                Err(e) => {
                    eprintln!("resume-tailor mcp error: {e}");
                    std::process::exit(2);
                }
            };
            rt.block_on(serve_http(IpcClient::new(socket_path), http_cfg))
        } else {
            rt.block_on(serve_stdio(IpcClient::new(socket_path)))
        };

        if let Err(e) = result {
            eprintln!("resume-tailor mcp error: {e}");
            std::process::exit(1);
        }
        return;
    }

    // Default: launch the GPUI desktop workbench with embedded IPC + Streamable HTTP MCP servers.
    let gui_args = &args[1..];
    let workspace_dir = first_positional_arg(gui_args, &["--mcp-http", "--mcp-http-path"])
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("resume-workspace")
        });

    let templates_dir = dirs_templates_path();
    let app_state = Arc::new(Mutex::new(
        AppState::open_or_init(workspace_dir.clone(), templates_dir)
            .expect("failed to initialize workspace"),
    ));

    let sock_path = default_socket_path();
    let sock_display = sock_path.display().to_string();
    let state_ipc = app_state.clone();
    let ipc_server = match IpcServer::start(&sock_path, move |req| {
        let mut guard = state_ipc.lock().unwrap();
        guard.handle_ipc(req)
    }) {
        Ok(srv) => Some(srv),
        Err(e) => {
            eprintln!("warning: could not start local IPC server: {e}");
            None
        }
    };

    let http_server = if has_flag(gui_args, "--no-mcp-http") {
        None
    } else {
        let mut cfg = HttpServerConfig::default();
        if let Some(bind_str) = flag_value(gui_args, "--mcp-http") {
            match bind_str.parse::<SocketAddr>() {
                Ok(addr) => cfg.bind = addr,
                Err(e) => eprintln!("warning: invalid --mcp-http address '{bind_str}': {e}"),
            }
        }
        if let Some(path) = flag_value(gui_args, "--mcp-http-path") {
            cfg.path = path;
        }
        match HttpMcpServer::start(IpcClient::new(sock_path.clone()), cfg) {
            Ok(srv) => Some(srv),
            Err(e) => {
                eprintln!("warning: could not start Streamable HTTP MCP server: {e}");
                None
            }
        }
    };
    let http_display = http_server.as_ref().map(|s| s.url());

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            menu::init_os_menu(cx);
            cx.activate(true);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.0), px(820.0)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Resume Tailor".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let st = app_state.clone();
            let ws_dir = workspace_dir.clone();
            let sock_disp = sock_display.clone();
            let http_disp = http_display.clone();
            let mut ipc = ipc_server;
            let mut http = http_server;
            gpui_kit::open_window(options, cx, move |window, cx| {
                gpui_kit::component::Theme::sync_system_appearance(Some(window), cx);
                window
                    .observe_window_appearance(|window, cx| {
                        gpui_kit::component::Theme::sync_system_appearance(Some(window), cx);
                    })
                    .detach();
                let server = ipc.take();
                let http_srv = http.take();
                cx.new(|cx| {
                    WorkbenchView::new(st, ws_dir, server, sock_disp, http_srv, http_disp, window, cx)
                })
            })
            .detach();
        });
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn first_positional_arg(args: &[String], value_flags: &[&str]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if value_flags.iter().any(|f| *f == a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with("--") {
            i += 1;
            continue;
        }
        return Some(a.clone());
    }
    None
}

fn parse_http_config(args: &[String]) -> Result<HttpServerConfig, String> {
    let mut cfg = HttpServerConfig::default();

    if let Some(bind_str) = flag_value(args, "--bind") {
        cfg.bind = bind_str
            .parse::<SocketAddr>()
            .map_err(|e| format!("invalid --bind '{bind_str}': {e}"))?;
    } else {
        let ip = match flag_value(args, "--host") {
            Some(h) => h
                .parse::<IpAddr>()
                .map_err(|e| format!("invalid --host '{h}': {e}"))?,
            None => DEFAULT_HTTP_BIND.ip(),
        };
        let port = match flag_value(args, "--port") {
            Some(p) => p
                .parse::<u16>()
                .map_err(|e| format!("invalid --port '{p}': {e}"))?,
            None => DEFAULT_HTTP_BIND.port(),
        };
        cfg.bind = SocketAddr::new(ip, port);
    }

    if let Some(path) = flag_value(args, "--path") {
        cfg.path = path;
    }
    cfg.stateless = has_flag(args, "--stateless");
    cfg.json_response = has_flag(args, "--json-response");
    Ok(cfg)
}

fn dirs_templates_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".config")
        .join("resume-tailor")
        .join("templates")
}
