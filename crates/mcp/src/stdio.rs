use crate::dispatch::tool_definitions;
use crate::ipc::IpcClient;
use crate::manuals::manual_index;
use crate::prompts::{get_prompt, prompt_definitions};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, ImageContent, Implementation, ListPromptsResult,
    ListToolsResult, PaginatedRequestParams, Prompt, PromptMessage, Role, ServerCapabilities,
    ServerConfig, TextContent, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData as McpError, ServerHandler, ServiceExt};
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Thin MCP stdio handler (`resume-tailor mcp`) backed by `rmcp`.
///
/// Every tool call is forwarded over local IPC to the running Resume Tailor GUI main process.
/// Headless mode is intentionally unsupported so the user always sees what the agent is doing.
#[derive(Clone)]
pub struct McpBridgeHandler {
    client: IpcClient,
    next_id: Arc<AtomicU64>,
}

impl McpBridgeHandler {
    pub fn new(client: IpcClient) -> Self {
        Self {
            client,
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }
}

impl ServerHandler for McpBridgeHandler {
    fn get_info(&self) -> ServerConfig {
        let mut cfg = ServerConfig::default();
        cfg.server_info = Implementation::new("resume-tailor", env!("CARGO_PKG_VERSION"));
        cfg.capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .build();
        cfg.instructions = Some(format!(
            "Resume Tailor MCP bridge. Requires the Resume Tailor GUI to be open. \
             Rich fields (summary, bullets, details, skills items, letter body) use standard Markdown \
             (**bold**, *italic*, [label](url), - bullets); characters like ~, $, #, @, < render literally. \
             Use `set_resume_header` to edit resume title/summary, `set_contact` for the Master contact header, and `before:<id>` / `after:<id>` for relative moves.\n\n\
             Bundled manuals (call `read_manual(name)` when a trigger matches, or `list_manuals` to browse):\n{}",
            manual_index()
        ));
        cfg
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let tools: Vec<Tool> = tool_definitions()
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let args = Value::Object(request.arguments.unwrap_or_else(Map::new));
        let tool_name = request.name.to_string();
        let client = self.client.clone();

        // Forward over local IPC socket on a blocking thread so we don't stall tokio.
        let ipc_res = tokio::task::spawn_blocking(move || client.call(id, &tool_name, args))
            .await
            .map_err(|e| McpError::internal_error(format!("IPC task failed: {e}"), None))?;

        let result = match ipc_res {
            Ok(resp) if resp.ok => {
                let mut val = resp.result.unwrap_or(Value::Null);
                let mut blocks: Vec<ContentBlock> = Vec::new();
                let mut images: Vec<ContentBlock> = Vec::new();

                if let Some(obj) = val.as_object_mut() {
                    if let Some(Value::Array(raw_imgs)) = obj.remove("_mcp_images") {
                        for img in raw_imgs {
                            if let (Some(data), Some(mime)) = (
                                img.get("data").and_then(Value::as_str),
                                img.get("mime_type").and_then(Value::as_str),
                            ) {
                                images.push(ContentBlock::Image(ImageContent::new(data, mime)));
                            }
                        }
                    }
                }

                let text = serde_json::to_string_pretty(&val).unwrap_or_default();
                blocks.push(ContentBlock::Text(TextContent::new(text)));
                blocks.extend(images);
                CallToolResult::success(blocks)
            }
            Ok(resp) => {
                let msg = resp.error.unwrap_or_else(|| "tool execution failed".into());
                CallToolResult::error(vec![ContentBlock::Text(TextContent::new(msg))])
            }
            Err(err) => {
                CallToolResult::error(vec![ContentBlock::Text(TextContent::new(err.to_string()))])
            }
        };
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, McpError> {
        let prompts: Vec<Prompt> = prompt_definitions()
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        Ok(ListPromptsResult::with_all_items(prompts))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, McpError> {
        let val = get_prompt(&request.name)
            .map_err(|msg| McpError::invalid_params(msg, None))?;
        let text = val["messages"][0]["content"]["text"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let mut res = GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)]);
        res.description = Some(request.name);
        Ok(res.into())
    }
}

/// Run the MCP stdio server until the client disconnects.
pub async fn serve_stdio(client: IpcClient) -> Result<(), Box<dyn std::error::Error>> {
    let handler = McpBridgeHandler::new(client);
    let service = handler.serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}
