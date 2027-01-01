//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Synthesis Tool Manifest**: Dynamic discovery and manifestation of core tools,
//! ACL authorization, safe-mode capability filtering, and MCP host tool registration.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Tool authorization rejection, safe-mode capability violation, or schema serialization error.
//! - **Telemetry Link**: Search `[synthesis_tools]` in tracing logs.
//! - **Trace Scope**: `server-rs::agent::runner::synthesis::tools`

use super::super::{AgentRunner, RunContext};
use crate::agent::types::{FunctionDeclaration, ToolDefinition};

/// Fail-closed allow-list of read-only tools permitted in Safe / Plan / Observe Mode.
pub const SAFE_MODE_ALLOWED_TOOLS: &[&str] = &[
    "read_file",
    "read_codebase_file",
    "list_files",
    "grep_search",
    "list_file_symbols",
    "get_symbol_body",
    "get_symbol_context",
    "get_impacted_tests",
    "search_mission_knowledge",
    "search_global_vault",
    "get_current_time",
    "get_agent_metrics",
    "query_financial_logs",
    "set_confidence",
    "blackboard_read",
    "complete_mission",
];

impl AgentRunner {
    /// Evaluates whether a registered tool is authorized and eligible for the given `RunContext`.
    /// Shared between `format_tool_directory_display` and `build_tools` to guarantee 1:1 parity.
    pub(crate) fn is_registered_tool_eligible(&self, ctx: &RunContext, tool_name: &str) -> bool {
        if !ctx.execution_mode.allows_tools() {
            return false;
        }
        if !self.state.resources.acl.is_tool_allowed(
            &ctx.agent_id,
            &ctx.role,
            ctx.authority_level,
            tool_name,
        ) {
            return false;
        }

        // Strict Membership Filter: Only include the tool if it's in the agent's context skills or is a system core/coordination tool.
        let is_core_tool = tool_name == "complete_mission"
            || tool_name == "issue_alpha_directive"
            || tool_name == "set_confidence";
        let is_coordination_tool = matches!(tool_name, "blackboard_read" | "blackboard_write");
        let has_shell_skill = tool_name == "execute_shell"
            && ctx
                .skills
                .iter()
                .any(|s| s == "execute_shell" || s == "shell" || s == "terminal");
        let has_patch_via_write = tool_name == "patch_file"
            && ctx
                .skills
                .iter()
                .any(|s| s == "patch_file" || s == "write_file" || s == "filesystem");
        let has_codebase_read_via_fs = matches!(
            tool_name,
            "read_codebase_file"
                | "list_file_symbols"
                | "get_symbol_body"
                | "search_mission_knowledge"
        ) && ctx
            .skills
            .iter()
            .any(|s| s == "read_file" || s == "get_symbol_context" || s == "filesystem");
        let has_recruit_via_spawn = tool_name == "recruit_specialist"
            && ctx
                .skills
                .iter()
                .any(|s| s == "spawn_subagent" || s == "recruit");
        if !is_core_tool
            && !is_coordination_tool
            && !has_shell_skill
            && !has_patch_via_write
            && !has_codebase_read_via_fs
            && !has_recruit_via_spawn
            && !ctx.skills.iter().any(|s| s == tool_name)
        {
            return false;
        }

        // Safe / Observe Mode Restrictions (Fail-Closed Deny-by-Default Capability Allow-List)
        if ctx.is_read_only() && !SAFE_MODE_ALLOWED_TOOLS.contains(&tool_name) {
            return false;
        }

        // Mandate Allowed-Tools Envelope Restriction
        if let Some(ref allowed) = ctx.mandate.allowed_tools {
            if !allowed.is_empty() && !is_core_tool && !allowed.iter().any(|t| t == tool_name) {
                return false;
            }
        }

        // Filesystem Capability Check
        if matches!(
            tool_name,
            "read_file" | "write_file" | "patch_file" | "list_files" | "delete_file"
        ) && !self.has_file_system_capability(ctx)
        {
            return false;
        }

        true
    }

    /// Manifests ALL authorized tool definitions for prompt directory rendering (`{{tool_directory}}`),
    /// independent of whether the provider supports wire-level native tool calling.
    /// This guarantees local models (`gemma4:e4b`, `phi3`, etc.) using XML `<invoke_tool>` syntax
    /// always see their full authorized tool schemas instead of an empty directory.
    pub(crate) async fn build_prompt_tools(&self, ctx: &RunContext) -> ToolDefinition {
        if !ctx.execution_mode.allows_tools() {
            return ToolDefinition {
                function_declarations: vec![],
            };
        }

        let mut function_declarations = Vec::new();

        // 1. Inject Registered Tools (Core, Filesystem, Advanced)
        let tool_list = self.state.registry.tool_registry.list_tools();
        for tool in tool_list {
            if self.is_registered_tool_eligible(ctx, &tool.name) {
                function_declarations.push(FunctionDeclaration {
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    parameters: tool.parameters.clone(),
                });
            }
        }

        // 2. Dynamic Skills / Execution Scripts
        let snapshot = self.state.registry.skills.snapshot();
        for entry in snapshot.skills.iter() {
            let skill = entry.value();
            if self.state.resources.acl.is_tool_allowed(
                &ctx.agent_id,
                &ctx.role,
                ctx.authority_level,
                &skill.name,
            ) {
                let has_skill = ctx.skills.is_empty()
                    || ctx.skills.contains(&skill.name)
                    || ctx
                        .skills
                        .iter()
                        .any(|s| s == "all" || s == "execution" || s == "operations");
                if has_skill && !function_declarations.iter().any(|t| t.name == skill.name) {
                    let allowed_by_mandate = ctx
                        .mandate
                        .allowed_tools
                        .as_ref()
                        .is_none_or(|a| a.is_empty() || a.contains(&skill.name));
                    if allowed_by_mandate && (!ctx.is_read_only() || SAFE_MODE_ALLOWED_TOOLS.contains(&skill.name.as_str())) {
                        function_declarations.push(FunctionDeclaration {
                            name: skill.name.clone(),
                            description: skill.description.clone(),
                            parameters: skill.schema.clone(),
                        });
                    }
                }
            }
        }

        // 3. Special Utility: Confidence Halting (Guarded to avoid duplicate declaration)
        if !function_declarations
            .iter()
            .any(|f| f.name == "set_confidence")
        {
            function_declarations.push(FunctionDeclaration {
                name: "set_confidence".to_string(),
                description: "Signals your current confidence in the answer. If score >= act_threshold, reasoning halts early.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "score": { "type": "number", "description": "Confidence score between 0.0 and 1.0." }
                    },
                    "required": ["score"]
                }),
            });
        }

        // 4. Dynamic MCP Tools (Strictly disabled in safe/observe mode; enforced by namespace & ACL)
        if !ctx.is_read_only() {
            let mcp_tools = self
                .state
                .registry
                .mcp_host
                .list_tools(&ctx.skills, &snapshot.skills)
                .await;
            for tool in mcp_tools {
                if self.state.resources.acl.is_tool_allowed(
                    &ctx.agent_id,
                    &ctx.role,
                    ctx.authority_level,
                    &tool.name,
                ) {
                    // Strict Membership Filter (MCP): Only explicit skill assignments or server:<name> prefix
                    let is_allowed = ctx.skills.contains(&tool.name)
                        || (tool.name.starts_with("server:")
                            && ctx
                                .skills
                                .iter()
                                .any(|s| s == "mcp" || s == "all" || s == &tool.name));

                    if is_allowed && !function_declarations.iter().any(|f| f.name == tool.name) {
                        function_declarations.push(FunctionDeclaration {
                            name: tool.name,
                            description: tool.description,
                            parameters: tool.input_schema,
                        });
                    }
                }
            }
        }

        ToolDefinition {
            function_declarations,
        }
    }

    /// Dynamically manifests wire-level tool definitions for LLM providers that support native tool calling.
    ///
    /// For models where `supports_native_tools() == false` (e.g. `gemma4`, `phi3`), returns empty
    /// wire declarations while `build_prompt_tools` still renders the full `{{tool_directory}}` prompt.
    pub(crate) async fn build_tools(&self, ctx: &RunContext) -> ToolDefinition {
        if !ctx.execution_mode.allows_tools() || !ctx.model_config.supports_native_tools() {
            return ToolDefinition {
                function_declarations: vec![],
            };
        }
        self.build_prompt_tools(ctx).await
    }

    /// Central check for filesystem interaction permissions.
    pub(crate) fn has_file_system_capability(&self, ctx: &RunContext) -> bool {
        ctx.skills.iter().any(|s| {
            s == "filesystem"
                || s == "read_file"
                || s == "write_file"
                || s == "patch_file"
                || s == "list_files"
                || s == "delete_file"
        })
    }

    /// Formats a list of function declarations into human-readable directory text.
    pub(crate) fn format_tool_directory_display(tools: &[FunctionDeclaration]) -> String {
        if tools.is_empty() {
            return "No tools are currently authorized or available for your security clearance/skills."
                .to_string();
        }

        let mut display = String::new();
        for tool in tools {
            display.push_str(&format!(
                "- Tool Name: {}\n  Description: {}\n  Parameters Schema: {}\n\n",
                tool.name,
                tool.description,
                serde_json::to_string(&tool.parameters).unwrap_or_else(|_| "{}".to_string())
            ));
        }
        display
    }

    /// Generates a human-readable text directory of all available and allowed tools
    /// with 1:1 parity with the dynamically synthesized prompt manifest.
    #[allow(dead_code)]
    pub(crate) async fn generate_tool_directory_display(&self, ctx: &RunContext) -> String {
        let tools = self.build_prompt_tools(ctx).await;
        Self::format_tool_directory_display(&tools.function_declarations)
    }
}

// Metadata: [synthesis_tools]

