//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Mission Tool Codebase & Symbol Inspection**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `mission_tools_codebase`.
//! - **Telemetry Link**: Search `[mission_tools_codebase]` in tracing logs.

use super::super::{AgentRunner, RunContext};
use crate::agent::runner::tools::error::ToolExecutionError;

impl AgentRunner {
    /// Handles `search_mission_knowledge`: vector search across LanceDB memory scope.
    /// 
    /// ### 🧩 RAG Fallback
    /// If no semantic findings are found, this function provides "Hints" to the 
    /// agent to try physical filesystem tools (`list_files`, `grep_search`).
    pub(crate) async fn handle_search_mission_knowledge(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let query = fc.args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        tracing::info!(
            "🧠 [Memory] Agent {} searching knowledge for: {}",
            ctx.agent_id,
            query
        );

        #[allow(unused_mut)]
        let mut results_text = String::new();

        #[cfg(feature = "vector-memory")]
        {
            let cluster_name = ctx
                .workspace_root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let mission_scope_dir = format!(
                "data/workspaces/{}/missions/{}/scope.lance",
                cluster_name, ctx.mission_id
            );
            let api_key = ctx.model_config.api_key.clone().unwrap_or_default();
            let http_client = self.state.resources.http_client.clone();

            if let Ok(vec) =
                crate::agent::memory::get_gemini_embedding(&http_client, &api_key, query).await
            {
                if let Ok(mission_mem) =
                    crate::agent::memory::VectorMemory::connect(&mission_scope_dir, "scope").await
                {
                    if let Ok(results) = mission_mem.search_knowledge(vec, 5).await {
                        for (i, text) in results.into_iter().enumerate() {
                            results_text.push_str(&format!("[Result {}]: {}\n", i + 1, text));
                        }
                    }
                }
            }
        }

        if results_text.is_empty() {
            let lower_query = query.to_lowercase();
            let is_financial = lower_query.contains("budget")
                || lower_query.contains("cost")
                || lower_query.contains("limit")
                || lower_query.contains("usd");

            let hint = if is_financial {
                "HINT: This query appears to relate to live financial metrics. Vector RAG only contains static shared findings. Use 'get_agent_metrics' to see your own current budget/costs, or 'query_financial_logs' to review overall mission history."
            } else {
                "This query might be reference a physical file or keyword in the workspace. Since you have technical tools, you should now use 'list_files' or 'grep_search' to locate the target and then 'read_file' or 'read_codebase_file' to inspect it directly."
            };

            Ok(format!(
                "(RESOURCE NOT FOUND: No relevant shared findings found for '{}'. {})",
                query, hint
            ))
        } else {
            Ok(format!(
                "(SEARCH RESULTS FOR '{}'):\n{}",
                query, results_text
            ))
        }
    }

    /// Handles `read_codebase_file`: allows reading files from the project root.
    /// 
    /// ### 🛡️ Security Filter (Sovereign)
    /// - **Oversight**: Requires manual approval to access files outside the 
    ///   mission sandbox.
    /// - **Credential Filter**: Blocks any files containing "key", "token", or
    ///   ".env" to prevent data leakage.
    /// - **Breadcrumb Resolution**: If a relative path is ambiguous, uses 
    ///   the `RunContext` history to resolve the absolute path.
    pub(crate) async fn handle_read_codebase_file(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let path_str = fc
            .args
            .get("path")
            .or_else(|| fc.args.get("filename"))
            .or_else(|| fc.args.get("file_name"))
            .or_else(|| fc.args.get("file"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        tracing::info!(
            "🔍 [Sovereignty] Agent {} requesting codebase read: {}",
            ctx.agent_id,
            path_str
        );

        // Security Filter: Prohibit sensitive files
        let sensitive_patterns = [".env", "key", "token", "credential", "secret", "private"];
        if sensitive_patterns
            .iter()
            .any(|p| path_str.to_lowercase().contains(p))
        {
            return Ok(format!(
                "(SECURITY BLOCKED: Access to sensitive file '{}' is prohibited.)",
                path_str
            ));
        }

        if fc.name != "read_codebase_file" {
            self.broadcast_agent(
                ctx,
                &format!(
                    "🔍 Oversight: wants to read codebase file: {}. Review required.",
                    path_str
                ),
                "warning",
            );

            let approved = self
                .submit_oversight(
                    crate::agent::types::ToolCallAudit {
                        id: uuid::Uuid::new_v4().to_string(),
                        agent_id: ctx.agent_id.clone(),
                        mission_id: Some(ctx.mission_id.clone()),
                        skill: "read_codebase_file".to_string(),
                        params: fc.args.clone(),
                        department: ctx.department.clone(),
                        description: format!(
                            "Reading codebase file for architectural analysis: {}",
                            path_str
                        ),
                        timestamp: chrono::Utc::now().to_rfc3339(),
                    },
                    Some(ctx.mission_id.clone()),
                )
                .await?;

            if !approved {
                return Ok("(Codebase read REJECTED by Oversight)".to_string());
            }
        }

        // Resolve path relative to project root (CWD of the server)
        let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));

        // SEC: Centralized path validation with traversal protection
        let target_path = match crate::utils::security::validate_path(&root, path_str) {
            Ok(p) => p,
            Err(e) => {
                return Ok(format!("(SECURITY BLOCKED: {})", e));
            }
        };
        // 🧩 Breadcrumb Resolution: If the direct path fails, try to resolve from recent history.
        let mut final_path = target_path.clone();
        if tokio::fs::metadata(&final_path).await.is_err() {
            let breadcrumbs = ctx.last_accessed_files.lock();
            if let Some(resolved) = breadcrumbs.iter().find(|p| std::path::Path::new(p.as_str()).ends_with(path_str)) {
                tracing::info!(
                    "🧩 [Context] Resolved ambiguous codebase path '{}' to '{}' via breadcrumbs",
                    path_str,
                    resolved
                );
                if let Ok(safe_p) = crate::utils::security::validate_path(&root, resolved) {
                    final_path = safe_p;
                }
            }
        }

        // 🧩 Deep Resolution: If it's just a filename, try to find it in the src/ directory.
        if tokio::fs::metadata(&final_path).await.is_err()
            && !path_str.contains('/')
            && !path_str.contains('\\')
        {
            let common_dirs = ["src", "src/agent", "server-rs/src", "server-rs/src/agent"];
            for dir in common_dirs {
                let candidate_rel = format!("{}/{}", dir, path_str);
                if let Ok(safe_p) = crate::utils::security::validate_path(&root, &candidate_rel) {
                    if tokio::fs::metadata(&safe_p).await.is_ok() {
                        tracing::info!("🧩 [Context] Resolved ambiguous codebase path '{}' to '{:?}' via common-dirs", path_str, safe_p);
                        final_path = safe_p;
                        break;
                    }
                }
            }
        }

        match tokio::fs::read_to_string(&final_path).await {
            Ok(content) => {
                // 🥖 Drop a breadcrumb for future sub-agents
                let mut breadcrumbs = ctx.last_accessed_files.lock();
                let path_to_record = if final_path.is_absolute() {
                    final_path.to_string_lossy().to_string()
                } else {
                    path_str.to_string()
                };

                if !breadcrumbs.contains(&path_to_record) {
                    breadcrumbs.push(path_to_record);
                    if breadcrumbs.len() > 10 {
                        breadcrumbs.remove(0);
                    }
                }

                let truncated = self.safe_truncate(&content, 10000);
                Ok(format!("(FILE CONTENT OF {}):\n\n{}", path_str, truncated))
            }
            Err(e) => {
                Ok(format!("(CODEBASE READ FAILED for {}: {})", path_str, e))
            }
        }
    }

    /// Handles `list_file_symbols`: parses a file to list functions, classes, and variables.
    pub(crate) async fn handle_list_file_symbols(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let path_str = fc.args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        if path_str.is_empty() {
            return Ok("(LIST SYMBOLS FAILED: 'path' argument is missing)".to_string());
        }

        let adapter = &ctx.fs_adapter;
        let _permit = self.state.resources.arbiter.acquire().await
            .map_err(|e| ToolExecutionError::ExecutionFailed(format!("Resource arbiter failure: {}", e)))?;
        match adapter.read_file(path_str).await {
            Ok(content) => {
                let symbols = self.extract_symbols(&content, path_str);
                if symbols.is_empty() {
                    Ok(format!("(No recognizable symbols found in {})", path_str))
                } else {
                    let symbol_list = symbols.join("\n");
                    Ok(format!("(SYMBOLS IN {}):\n\n{}", path_str, symbol_list))
                }
            }
            Err(e) => {
                Ok(format!("(LIST SYMBOLS FAILED for {}: {})", path_str, e))
            }
        }
    }

    /// Handles `get_symbol_body`: extracts the implementation of a specific symbol from a file.
    pub(crate) async fn handle_get_symbol_body(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let path_str = fc.args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let symbol_name = fc.args.get("symbol").and_then(|v| v.as_str()).unwrap_or("");

        if path_str.is_empty() || symbol_name.is_empty() {
            return Ok("(GET SYMBOL FAILED: 'path' and 'symbol' arguments are required)".to_string());
        }

        let adapter = &ctx.fs_adapter;
        let _permit = self.state.resources.arbiter.acquire().await
            .map_err(|e| ToolExecutionError::ExecutionFailed(format!("Resource arbiter failure: {}", e)))?;
        match adapter.read_file(path_str).await {
            Ok(content) => {
                if let Some(body) = self.extract_symbol_body(&content, symbol_name, path_str) {
                    Ok(format!("(BODY OF SYMBOL '{}' IN {}):\n\n{}", symbol_name, path_str, body))
                } else {
                    Ok(format!("(SYMBOL '{}' NOT FOUND in {})", symbol_name, path_str))
                }
            }
            Err(e) => {
                Ok(format!("(GET SYMBOL FAILED for {}: {})", path_str, e))
            }
        }
    }

    /// Handles `get_symbol_context`: resolves structural caller/callee AST graph within a token budget.
    pub(crate) async fn handle_get_symbol_context(
        &self,
        _ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let symbol_name = fc.args.get("symbol").and_then(|v| v.as_str()).unwrap_or("");
        let path_str = fc.args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let budget = fc.args.get("budget").and_then(|v| v.as_u64()).unwrap_or(2000) as usize;

        if symbol_name.is_empty() || path_str.is_empty() {
            return Ok("(GET SYMBOL CONTEXT FAILED: 'symbol' and 'path' arguments are required)".to_string());
        }

        let intel_service = crate::intelligence::service::IntelligenceService::new(self.state.clone());
        match intel_service.resolve_context(symbol_name, path_str, budget).await {
            Ok(res) => {
                if res.symbols.is_empty() {
                    Ok(format!("(No contextual symbols resolved for '{}' in {})", symbol_name, path_str))
                } else {
                    let mut out = format!(
                        "### Structural Symbol Context for `{}` ({})\nBudget: {} tokens | Accumulated: {} tokens (Estimate: {})\n\n",
                        symbol_name, path_str, res.budget, res.accumulated_tokens, res.truncation_estimate
                    );
                    for s in res.symbols {
                        out.push_str(&format!(
                            "- **{}** (`{}` in `{}`: lines {}-{} | {} tokens)\n  `{}`\n",
                            s.name, s.kind, s.path, s.start_line, s.end_line, s.tokens, s.signature
                        ));
                    }
                    Ok(out)
                }
            }
            Err(e) => Ok(format!("(GET SYMBOL CONTEXT FAILED: {})", e)),
        }
    }

    /// Handles `get_impacted_tests`: finds all test files in the blast radius of a symbol or file change.
    pub(crate) async fn handle_get_impacted_tests(
        &self,
        _ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let symbol_name = fc.args.get("symbol").and_then(|v| v.as_str()).unwrap_or("*");
        let path_str = fc.args.get("path").and_then(|v| v.as_str()).unwrap_or("");

        if path_str.is_empty() {
            return Ok("(GET IMPACTED TESTS FAILED: 'path' argument is required)".to_string());
        }

        let intel_service = crate::intelligence::service::IntelligenceService::new(self.state.clone());
        match intel_service.get_impacted_tests(symbol_name, path_str).await {
            Ok(tests) => {
                if tests.is_empty() {
                    Ok(format!("(No impacted tests found in blast radius of '{}' in {})", symbol_name, path_str))
                } else {
                    let mut out = format!(
                        "### Impacted Tests in Blast Radius for `{}` in `{}`\nFound {} test file(s):\n\n",
                        symbol_name, path_str, tests.len()
                    );
                    for t in tests {
                        out.push_str(&format!("- `{}`\n", t));
                    }
                    Ok(out)
                }
            }
            Err(e) => Ok(format!("(GET IMPACTED TESTS FAILED: {})", e)),
        }
    }

    /// Internal helper: Extracts a list of symbols using tree-sitter.
    fn extract_symbols(&self, content: &str, path: &str) -> Vec<String> {
        let symbols = self.state.resources.parser.list_symbols(path, content);
        symbols
            .into_iter()
            .map(|s| format!("[{}] {}", s.kind, s.name))
            .collect()
    }

    /// Internal helper: Extracts the body of a specific symbol using tree-sitter.
    fn extract_symbol_body(&self, content: &str, symbol: &str, path: &str) -> Option<String> {
        let symbols = self.state.resources.parser.list_symbols(path, content);
        symbols
            .into_iter()
            .find(|s| s.name == symbol)
            .map(|s| s.body)
    }
}

// Metadata: [mission_tools_codebase]
