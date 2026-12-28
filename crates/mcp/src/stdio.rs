use crate::dispatch::tool_definitions;
use crate::ipc::IpcClient;
use crate::manuals::{get_manual_by_skill_uri, manual_index, manuals};
use crate::prompts::{get_prompt, prompt_definitions};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, GetSkillRequestParams, GetSkillResult, ImageContent,
    Implementation, ListPromptsResult, ListResourcesResult, ListSkillsResult, ListToolsResult,
    PaginatedRequestParams, Prompt, PromptMessage, ReadResourceRequestParams, ReadResourceResponse,
    ReadResourceResult, ResourceContents, Role, ServerCapabilities, ServerConfig, TextContent,
    Tool, SKILLS_EXTENSION_ID,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData as McpError, ServerHandler, ServiceExt};
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Legacy tool names superseded when SEP-2640 Skills (`io.modelcontextprotocol/skills`) are advertised.
const MANUAL_TOOL_NAMES: &[&str] = &["list_manuals", "read_manual"];

/// Thin MCP handler (`resume-tailor mcp` and embedded HTTP) backed by `rmcp`.
///
/// Every tool call is forwarded over local IPC to the running Resume Tailor GUI main process.
/// Headless mode is intentionally unsupported so the user always sees what the agent is doing.
#[derive(Clone)]
pub struct McpBridgeHandler {
    client: IpcClient,
    next_id: Arc<AtomicU64>,
    skills_advertised: bool,
}

impl McpBridgeHandler {
    pub fn new(client: IpcClient) -> Self {
        let capabilities = Self::build_capabilities();
        let skills_advertised = capabilities
            .extensions
            .as_ref()
            .is_some_and(|ext| ext.contains_key(SKILLS_EXTENSION_ID));
        Self {
            client,
            next_id: Arc::new(AtomicU64::new(1)),
            skills_advertised,
        }
    }

    fn build_capabilities() -> ServerCapabilities {
        ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .enable_skills()
            .build()
    }

    /// True only when both this server and the connected client advertise SEP-2640 Skills.
    fn should_disable_manual_tools(&self, context: &RequestContext<RoleServer>) -> bool {
        self.skills_advertised
            && context.peer.peer_info().is_some_and(|info| {
                info.capabilities
                    .extensions
                    .as_ref()
                    .is_some_and(|ext| ext.contains_key(SKILLS_EXTENSION_ID))
            })
    }
}

impl ServerHandler for McpBridgeHandler {
    fn get_info(&self) -> ServerConfig {
        let mut cfg = ServerConfig::default();
        cfg.server_info = Implementation::new("resume-tailor", env!("CARGO_PKG_VERSION"));
        cfg.capabilities = Self::build_capabilities();
        let skills_section = if self.skills_advertised {
            format!(
                "Bundled skills (use SEP-2640 `skills/list`, `skills/get`, and `resources/read` at `skill://<name>/SKILL.md` if your client supports `io.modelcontextprotocol/skills`; otherwise call `read_manual(name)` or `list_manuals`):\n{}",
                manual_index()
            )
        } else {
            format!(
                "Bundled manuals (call `read_manual(name)` when a trigger matches, or `list_manuals` to browse):\n{}",
                manual_index()
            )
        };
        cfg.instructions = Some(format!(
            "Resume Tailor MCP bridge. Requires the Resume Tailor GUI to be open. \
             Rich fields (summary, bullets, details, skills items, letter body) use standard Markdown \
             (**bold**, *italic*, [label](url), - bullets); characters like ~, $, #, @, < render literally. \
             Use `set_resume_header` to edit resume title/summary, `set_contact` for the Master contact header, and `before:<id>` / `after:<id>` for relative moves.\n\n{skills_section}"
        ));
        cfg
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let hide_manuals = self.should_disable_manual_tools(&context);
        let tools: Vec<Tool> = tool_definitions()
            .into_iter()
            .filter_map(|v| serde_json::from_value::<Tool>(v).ok())
            .filter(|t| !hide_manuals || !MANUAL_TOOL_NAMES.contains(&t.name.as_ref()))
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let tool_name = request.name.to_string();
        if self.should_disable_manual_tools(&context)
            && MANUAL_TOOL_NAMES.contains(&tool_name.as_str())
        {
            return Ok(CallToolResult::error(vec![ContentBlock::Text(TextContent::new(
                "Manual tools are disabled because both server and client advertise SEP-2640 Skills (`io.modelcontextprotocol/skills`). Use `skills/list`, `skills/get`, and `resources/read` with `skill://<name>/SKILL.md`.",
            ))])
            .into());
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let args = Value::Object(request.arguments.unwrap_or_else(Map::new));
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

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let resources = manuals().iter().map(|m| m.to_resource()).collect();
        Ok(ListResourcesResult::with_all_items(resources))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let Some(manual) = get_manual_by_skill_uri(&request.uri) else {
            return Err(McpError::invalid_params(
                format!("unknown resource URI: {}", request.uri),
                None,
            ));
        };
        let contents = ResourceContents::text(manual.raw.clone(), manual.skill_uri())
            .with_mime_type("text/markdown");
        Ok(ReadResourceResult::new(vec![contents]).into())
    }

    async fn list_skills(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListSkillsResult, McpError> {
        let skills = manuals().iter().map(|m| m.to_skill()).collect();
        Ok(ListSkillsResult::with_all_items(skills))
    }

    async fn get_skill(
        &self,
        request: GetSkillRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetSkillResult, McpError> {
        let Some(manual) = get_manual_by_skill_uri(&request.uri) else {
            return Err(McpError::invalid_params(
                format!("unknown skill URI: {}", request.uri),
                None,
            ));
        };
        Ok(GetSkillResult::new(manual.to_skill()))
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
