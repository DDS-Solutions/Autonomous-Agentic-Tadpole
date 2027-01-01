//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Filesystem Tools**: Secure workspace operations for reading, writing, and
//! deleting files. Implements **Breadcrumb Resolution** (resolving ambiguous
//! paths via recent access history) and **Path Canonicalization** (SEC-03)
//! to prevent sandbox escapes. Requires **Sapphire Gate Oversight** for
//! deletions and vault archiving.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[fs_tools]` in tracing logs.
//! - **Failure Path**: File not found (try `list_files` first), permission
//!   denied, oversight rejection, or invalid relative path navigation.
//! - **Trace Scope**: `server-rs::agent::runner::fs_tools`
//use super::{AgentRunner, RunContext};
use super::{AgentRunner, RunContext};
use crate::agent::runner::tools::error::ToolExecutionError;

/// Parses an optional 1-indexed line number argument from JSON (accepts integer or numeric string).
pub(crate) fn parse_line_arg(args: &serde_json::Value, key: &str) -> Option<usize> {
    let val = args.get(key)?;
    val.as_u64()
        .map(|n| n as usize)
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<usize>().ok()))
        .filter(|&n| n > 0)
}

/// Formats file content with optional 1-indexed inclusive line pagination (`start_line..=end_line`)
/// and UTF-8-safe bounded truncation, returning a clear pagination header so agents can inspect
/// arbitrarily large source files or `.tmp/tool_overflow/` artifacts without blind truncation.
pub(crate) fn paginate_file_content(
    content: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
    max_chars: usize,
) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let total_lines = lines.len();
    if total_lines == 0 {
        return "(Empty file — 0 lines)".to_string();
    }

    if start_line.is_some() || end_line.is_some() {
        let start = start_line.unwrap_or(1).clamp(1, total_lines);
        let default_end = (start + 199).min(total_lines);
        let end = end_line.unwrap_or(default_end).clamp(start, total_lines);
        let mut out = format!("[Lines {}-{} of {}]\n", start, end, total_lines);
        let mut last_shown = start.saturating_sub(1);
        for (offset, line) in lines[start - 1..end].iter().enumerate() {
            let line_no = start + offset;
            let formatted = format!("L{}: {}\n", line_no, line);
            if out.len() + formatted.len() > max_chars && last_shown >= start {
                out.push_str(&format!(
                    "\n... [Range truncated at {} bytes; continue with start_line={}]\n",
                    max_chars,
                    line_no
                ));
                return out;
            }
            out.push_str(&formatted);
            last_shown = line_no;
        }
        if end < total_lines {
            out.push_str(&format!(
                "\n... [{} more lines remaining; pass start_line={}, end_line={} to continue]",
                total_lines - end,
                end + 1,
                (end + 200).min(total_lines)
            ));
        }
        return out;
    }

    if content.len() <= max_chars {
        return format!("[Lines 1-{} of {}]\n{}", total_lines, total_lines, content);
    }

    // Truncate cleanly on a line boundary and tell the agent the exact next `start_line`.
    let mut out = String::new();
    let mut shown_lines = 0usize;
    for (idx, line) in lines.iter().enumerate() {
        let next_len = out.len() + line.len() + 1;
        if next_len > max_chars && shown_lines > 0 {
            return format!(
                "[Lines 1-{} of {} (truncated at {} bytes; pass start_line={}, end_line={} to read more)]\n{}",
                shown_lines,
                total_lines,
                max_chars,
                idx + 1,
                (idx + 200).min(total_lines),
                out
            );
        }
        out.push_str(line);
        out.push('\n');
        shown_lines = idx + 1;
    }
    format!("[Lines 1-{} of {}]\n{}", total_lines, total_lines, out)
}

impl AgentRunner {
    /// Handles `read_file`: reads content from the mission workspace (with optional `start_line`/`end_line` pagination).
    /// 
    /// ### 🧩 Breadcrumb Resolution
    /// If an agent provides a filename that doesn't exist, this tool 
    /// scans the mission's recent access history (breadcrumbs) to find a full 
    /// path match. This compensates for model path hallucinations.
    pub(crate) async fn handle_read_file(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        _usage: &mut Option<crate::agent::types::TokenUsage>,
    ) -> Result<String, ToolExecutionError> {
        let filename = fc
            .args
            .get("filename")
            .or_else(|| fc.args.get("file_name"))
            .or_else(|| fc.args.get("file"))
            .or_else(|| fc.args.get("path"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let start_line = parse_line_arg(&fc.args, "start_line");
        let end_line = parse_line_arg(&fc.args, "end_line");

        if filename.is_empty() {
            return Ok("(READ FAILED: The 'filename' parameter was missing or empty. You MUST specify a valid filename.)".to_string());
        }
        tracing::info!(
            "📖 [Workspace] Agent {} reading file: {} (lines: {:?}..{:?})",
            ctx.agent_id,
            filename,
            start_line,
            end_line
        );

        let adapter = &ctx.fs_adapter;

        // 🧩 Breadcrumb Resolution: If the direct path fails, try to resolve from recent history.
        let mut final_filename = filename.to_string();
        if !final_filename.is_empty() && adapter.read_file(&final_filename).await.is_err() {
            let breadcrumbs = ctx.last_accessed_files.lock();
            if let Some(resolved) = breadcrumbs.iter().find(|p| std::path::Path::new(p.as_str()).ends_with(filename)) {
                tracing::info!(
                    "🧩 [Context] Resolved ambiguous path '{}' to '{}' via breadcrumbs",
                    filename,
                    resolved
                );
                final_filename = resolved.clone();
            }
        }

        match adapter.read_file(&final_filename).await {
            Ok(content) => {
                // 🥖 Drop a breadcrumb for future sub-agents
                let mut breadcrumbs = ctx.last_accessed_files.lock();
                if !breadcrumbs.contains(&final_filename) {
                    breadcrumbs.push(final_filename.clone());
                    if breadcrumbs.len() > 10 {
                        breadcrumbs.remove(0);
                    }
                }

                let max_bytes = if start_line.is_some() || end_line.is_some() { 16_000 } else { 12_000 };
                let formatted = paginate_file_content(&content, start_line, end_line, max_bytes);
                Ok(format!("(FILE CONTENT OF {}):\n\n{}", final_filename, formatted))
            }
            Err(e) => {
                // 🌉 Codebase & Overflow Fallback Bridge: Check if candidate exists in project repository root
                // (including `.tmp/tool_overflow/*.txt` offloaded tool outputs).
                let root = &self.state.base_dir;
                let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
                let is_in_repo = root.join(&final_filename).is_file()
                    || root.join(format!("server-rs/{}", final_filename)).is_file()
                    || cwd.join(&final_filename).is_file()
                    || cwd.join(format!("server-rs/{}", final_filename)).is_file();

                if is_in_repo {
                    tracing::info!(
                        "🌉 [Bridge] Agent {} requested codebase/overflow file '{}' via read_file — auto-delegating to read_codebase_file",
                        ctx.agent_id,
                        final_filename
                    );
                    let mut codebase_fc = fc.clone();
                    codebase_fc.name = "read_codebase_file".to_string();
                    if let Some(obj) = codebase_fc.args.as_object_mut() {
                        obj.insert("path".to_string(), serde_json::Value::String(final_filename.clone()));
                    } else {
                        codebase_fc.args = serde_json::json!({
                            "path": final_filename.clone(),
                            "start_line": start_line,
                            "end_line": end_line,
                        });
                    }
                    return self.handle_read_codebase_file(ctx, &codebase_fc).await;
                }

                Ok(format!(
                    "(READ FAILED in workspace sandbox: {}. Note: If this is a project repository file, invoke 'read_codebase_file' with path '{}'.)",
                    e, final_filename
                ))
            }
        }
    }

    /// Handles `patch_file`: performs a surgical exact-match replacement inside an existing file
    /// without risking full-file truncation. Enforces write leases, CAS pre-mutation snapshots,
    /// and unique-match validation (unless `replace_all: true`).
    pub(crate) async fn handle_patch_file(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let filename = fc
            .args
            .get("filename")
            .or_else(|| fc.args.get("file_name"))
            .or_else(|| fc.args.get("file"))
            .or_else(|| fc.args.get("path"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let target = fc.args.get("target").and_then(|v| v.as_str()).unwrap_or("");
        let replacement = fc
            .args
            .get("replacement")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                ToolExecutionError::Validation(
                    "patch_file requires a 'replacement' string parameter (use empty string \"\" to delete target).".to_string(),
                )
            })?;
        let replace_all = fc
            .args
            .get("replace_all")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if filename.is_empty() {
            return Err(ToolExecutionError::Validation(
                "patch_file requires a non-empty 'filename' (or 'path') parameter.".to_string(),
            ));
        }
        if target.is_empty() {
            return Err(ToolExecutionError::Validation(
                "patch_file requires a non-empty 'target' snippet to replace.".to_string(),
            ));
        }

        tracing::info!(
            "🩹 [Workspace] Agent {} patching file: {} (replace_all={})",
            ctx.agent_id,
            filename,
            replace_all
        );

        let path_buf = std::path::PathBuf::from(filename);
        if let Err(e) = self
            .state
            .security
            .conflict
            .acquire_lease(path_buf.clone(), ctx.agent_id.clone())
        {
            let _ = self
                .emit_structured_escalation(
                    ctx,
                    "file_lease_conflict",
                    &format!(
                        "Agent '{}' encountered a concurrent patch lease conflict on '{}': {}",
                        ctx.agent_id, filename, e
                    ),
                    Some("Coordinate file ownership or switch to an isolated Git worktree."),
                )
                .await;
            return Ok(format!("(PATCH FAILED: Concurrent file conflict - {})", e));
        }

        let adapter = &ctx.fs_adapter;
        let existing = match adapter.read_file(filename).await {
            Ok(c) => c,
            Err(e) => {
                self.state.security.conflict.release_lease(&path_buf);
                return Err(ToolExecutionError::Validation(format!(
                    "Cannot patch '{}': {}. Read or create the file first.",
                    filename, e
                )));
            }
        };

        let match_offsets: Vec<usize> = existing.match_indices(target).map(|(idx, _)| idx).collect();
        if match_offsets.is_empty() {
            self.state.security.conflict.release_lease(&path_buf);
            return Err(ToolExecutionError::Validation(format!(
                "Target snippet not found in '{}'. Call read_file(filename='{}', start_line=..., end_line=...) and copy the exact lines including indentation.",
                filename, filename
            )));
        }
        if match_offsets.len() > 1 && !replace_all {
            let line_nums: Vec<String> = match_offsets
                .iter()
                .take(8)
                .map(|&off| (existing[..off].bytes().filter(|&b| b == b'\n').count() + 1).to_string())
                .collect();
            self.state.security.conflict.release_lease(&path_buf);
            return Err(ToolExecutionError::Validation(format!(
                "Target snippet matched {} times in '{}' (starting at lines {}). Include more surrounding lines to make target unique, or pass replace_all=true.",
                match_offsets.len(),
                filename,
                line_nums.join(", ")
            )));
        }

        if let Ok(safe_target) = adapter.get_safe_path(filename).await {
            if let Err(e) = crate::services::cas::capture_pre_mutation(
                &self.state.resources.pool,
                &adapter.root_path,
                &safe_target,
                Some(&ctx.mission_id),
                Some(&ctx.agent_id),
            )
            .await
            {
                tracing::warn!("⚠️ [CAS] Pre-patch capture failed for '{}': {}", filename, e);
            }
        }

        let old_lines = existing.lines().count();
        let updated = if replace_all {
            existing.replace(target, replacement)
        } else {
            existing.replacen(target, replacement, 1)
        };
        let new_lines = updated.lines().count();
        let replaced_count = if replace_all { match_offsets.len() } else { 1 };

        let write_res = adapter.write_file(filename, &updated).await;
        self.state.security.conflict.release_lease(&path_buf);

        match write_res {
            Ok(_) => {
                ctx.metrics.record_file_modified();
                let mut breadcrumbs = ctx.last_accessed_files.lock();
                let f_str = filename.to_string();
                if !breadcrumbs.contains(&f_str) {
                    breadcrumbs.push(f_str);
                    if breadcrumbs.len() > 10 {
                        breadcrumbs.remove(0);
                    }
                }
                self.broadcast_sys(
                    &format!("🩹 Workspace: {} patched {} ({} replacement(s))", ctx.name, filename, replaced_count),
                    "success",
                    Some(ctx.mission_id.clone()),
                );
                Ok(format!(
                    "(Successfully patched {}: replaced {} occurrence(s), lines {} -> {})",
                    filename, replaced_count, old_lines, new_lines
                ))
            }
            Err(e) => Ok(format!("(PATCH FAILED: {})", e)),
        }
    }

    /// Handles `write_file`: writes content to the mission workspace.
    /// 
    /// ### ✍️ Audit Pulse
    /// Every write operation is broadcasted to the system telemetry and 
    /// recorded in the `RunContext` breadcrumb history.
    pub(crate) async fn handle_write_file(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let filename = fc
            .args
            .get("filename")
            .or_else(|| fc.args.get("file_name"))
            .or_else(|| fc.args.get("file"))
            .or_else(|| fc.args.get("path"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        if filename.is_empty() {
            return Ok("(WRITE FAILED: The 'filename' parameter was missing or empty. You MUST specify a valid filename.)".to_string());
        }
        let content = fc
            .args
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        tracing::info!(
            "✍️ [Workspace] Agent {} writing to file: {}",
            ctx.agent_id,
            filename
        );

        let path_buf = std::path::PathBuf::from(filename);
        if let Err(e) = self.state.security.conflict.acquire_lease(path_buf.clone(), ctx.agent_id.clone()) {
            let _ = self
                .emit_structured_escalation(
                    ctx,
                    "file_lease_conflict",
                    &format!(
                        "Agent '{}' encountered a concurrent write lease conflict on '{}': {}",
                        ctx.agent_id, filename, e
                    ),
                    Some("Coordinate file ownership or switch to an isolated Git worktree."),
                )
                .await;
            return Ok(format!("(WRITE FAILED: Concurrent file conflict - {})", e));
        }

        let adapter = &ctx.fs_adapter;
        if let Ok(safe_target) = adapter.get_safe_path(filename).await {
            if let Err(e) = crate::services::cas::capture_pre_mutation(
                &self.state.resources.pool,
                &adapter.root_path,
                &safe_target,
                Some(&ctx.mission_id),
                Some(&ctx.agent_id),
            )
            .await
            {
                tracing::warn!(
                    "⚠️ [CAS] Pre-mutation capture failed for '{}': {}",
                    filename,
                    e
                );
            }
        }
        let write_res = adapter.write_file(filename, content).await;
        self.state.security.conflict.release_lease(&path_buf);

        match write_res {
            Ok(_) => {
                ctx.metrics.record_file_modified();
                // 🥖 Drop a breadcrumb
                let mut breadcrumbs = ctx.last_accessed_files.lock();
                let f_str = filename.to_string();
                if !breadcrumbs.contains(&f_str) {
                    breadcrumbs.push(f_str);
                    if breadcrumbs.len() > 10 {
                        breadcrumbs.remove(0);
                    }
                }

                self.broadcast_sys(
                    &format!("✍️ Workspace: {} wrote to {}", ctx.name, filename),
                    "success",
                    Some(ctx.mission_id.clone()),
                );
                Ok(format!("(Successfully wrote to {})", filename))
            }
            Err(e) => Ok(format!("(WRITE FAILED: {})", e)),
        }
    }

    /// Handles `list_files`: lists directory contents in the workspace.
    pub(crate) async fn handle_list_files(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        _usage: &mut Option<crate::agent::types::TokenUsage>,
    ) -> Result<String, ToolExecutionError> {
        let dir = fc.args.get("dir").and_then(|v| v.as_str()).unwrap_or(".");
        tracing::info!(
            "📂 [Workspace] Agent {} listing directory: {}",
            ctx.agent_id,
            dir
        );

        let adapter = &ctx.fs_adapter;
        match adapter.list_files(dir).await {
            Ok(files) => {
                let list = if files.is_empty() {
                    "Empty directory.".to_string()
                } else {
                    files.join(", ")
                };
                Ok(format!("(FILES IN {}): {}", dir, list))
            }
            Err(e) => Ok(format!("(LIST FAILED: {})", e)),
        }
    }

    /// Handles `delete_file`: removes a file or directory after oversight.
    /// 
    /// ### 🛡️ Sapphire Gate
    /// Deletions are considered high-risk. This tool requires explicit 
    /// manual approval via the oversight system before the `FilesystemAdapter` 
    /// is allowed to unlink the path.
    pub(crate) async fn handle_delete_file(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let filename = fc
            .args
            .get("filename")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        tracing::info!(
            "🗑️ [Workspace] Agent {} requesting deletion of: {}",
            ctx.agent_id,
            filename
        );
        self.broadcast_sys(
            &format!(
                "🗑️ Oversight: {} wants to DELETE {}. Extreme caution required.",
                ctx.name, filename
            ),
            "warning",
            Some(ctx.mission_id.clone()),
        );

        let approved = self
            .submit_oversight(
                crate::agent::types::ToolCallAudit {
                    id: uuid::Uuid::new_v4().to_string(),
                    agent_id: ctx.agent_id.clone(),
                    mission_id: Some(ctx.mission_id.clone()),
                    skill: "delete_file".to_string(),
                    params: fc.args.clone(),
                    department: ctx.department.clone(),
                    description: format!("Deleting {} from the workspace.", filename),
                    timestamp: chrono::Utc::now().to_rfc3339(),
                },
                Some(ctx.mission_id.clone()),
            )
            .await.map_err(ToolExecutionError::AppError)?;

        if approved {
            let adapter = &ctx.fs_adapter;
            if let Ok(safe_target) = adapter.get_safe_path(filename).await {
                if let Err(e) = crate::services::cas::capture_pre_mutation(
                    &self.state.resources.pool,
                    &adapter.root_path,
                    &safe_target,
                    Some(&ctx.mission_id),
                    Some(&ctx.agent_id),
                )
                .await
                {
                    tracing::warn!(
                        "⚠️ [CAS] Pre-delete capture failed for '{}': {}",
                        filename,
                        e
                    );
                }
            }
            match adapter.delete_file(filename).await {
                Ok(_) => {
                    self.broadcast_sys(
                        &format!("🗑️ Workspace: {} deleted {}", ctx.name, filename),
                        "success",
                        Some(ctx.mission_id.clone()),
                    );
                    Ok(format!("(Successfully deleted {})", filename))
                }
                Err(e) => Ok(format!("(DELETE FAILED: {})", e)),
            }
        } else {
            Ok("(Delete REJECTED by Oversight)".to_string())
        }
    }

    /// Handles `archive_to_vault`: writes data to the local Markdown vault.
    /// 
    /// ### 🗃️ Knowledge Persistence
    /// Unlike workspace files (which are ephemeral per mission), the Vault is 
    /// a persistent Markdown-based knowledge base. Archiving here makes 
    /// research findings available to future agents in different clusters.
    pub(crate) async fn handle_archive_to_vault(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let filename = fc
            .args
            .get("filename")
            .and_then(|v| v.as_str())
            .unwrap_or("unnamed.md");
        let content = fc
            .args
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        tracing::info!(
            "📁 [Surface] Agent {} archiving to vault (Waiting for Oversight)...",
            ctx.agent_id
        );
        self.broadcast_sys(
            &format!(
                "📁 Oversight: {} wants to archive to vault. Review required.",
                ctx.name
            ),
            "warning",
            Some(ctx.mission_id.clone()),
        );

        let approved = self
            .submit_oversight(
                crate::agent::types::ToolCallAudit {
                    id: uuid::Uuid::new_v4().to_string(),
                    agent_id: ctx.agent_id.clone(),
                    mission_id: Some(ctx.mission_id.clone()),
                    skill: "archive_to_vault".to_string(),
                    params: fc.args.clone(),
                    department: ctx.department.clone(),
                    description: "Archiving data to the central vault for persistence.".to_string(),
                    timestamp: chrono::Utc::now().to_rfc3339(),
                },
                Some(ctx.mission_id.clone()),
            )
            .await.map_err(ToolExecutionError::AppError)?;

        if approved {
            let adapter =
                crate::adapter::vault::VaultAdapter::new(std::path::PathBuf::from("vault"));
            adapter.append_to_file(filename, content).await.map_err(|e| ToolExecutionError::AppError(crate::error::AppError::Anyhow(e)))?;

            Ok(format!("**Archived to Vault ({}):**\n\n{}\n\n", filename, content))
        } else {
            Ok("(Archive REJECTED by Oversight)".to_string())
        }
    }
    /// Handles `grep_search`: recursive regex/literal search across the mission workspace or codebase directory.
    /// Accepts both `query`/`pattern` and `path`/`dir` to remain 100% compatible with schema and legacy callers.
    pub(crate) async fn handle_grep_search(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        _usage: &mut Option<crate::agent::types::TokenUsage>,
    ) -> Result<String, ToolExecutionError> {
        let query = fc
            .args
            .get("query")
            .or_else(|| fc.args.get("pattern"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let dir = fc
            .args
            .get("path")
            .or_else(|| fc.args.get("dir"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(".");
        let use_regex = fc
            .args
            .get("regex")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        if query.is_empty() {
            return Err(ToolExecutionError::Validation(
                "grep_search requires a non-empty 'query' (or 'pattern') argument.".to_string(),
            ));
        }

        let matcher = if use_regex {
            regex::Regex::new(query).map_err(|e| {
                ToolExecutionError::Validation(format!(
                    "Invalid regex '{}': {}. Pass regex=false for a literal substring search.",
                    query, e
                ))
            })?
        } else {
            regex::Regex::new(&regex::escape(query))
                .expect("escaped literal regex is always valid")
        };

        tracing::info!(
            "🔍 [Workspace] Agent {} grepping for '{}' in '{}' (regex={})",
            ctx.agent_id,
            query,
            dir,
            use_regex
        );

        // Resolve search root safely inside the workspace sandbox first, falling back to
        // validated repository paths under `base_dir` for codebase searches.
        let (search_root, display_base) = match ctx.fs_adapter.get_safe_path(dir).await {
            Ok(p) if p.exists() => (p, ctx.fs_adapter.root_path.clone()),
            _ => match crate::utils::security::validate_path(&self.state.base_dir, dir) {
                Ok(p) if p.exists() => (p.to_path_buf(), self.state.base_dir.clone()),
                Ok(_) => {
                    return Ok(format!("(No matches found: path '{}' does not exist)", dir));
                }
                Err(e) => {
                    return Err(ToolExecutionError::SecurityBlocked(format!(
                        "grep_search path '{}' blocked: {}",
                        dir, e
                    )));
                }
            },
        };

        const SKIP_DIRS: &[&str] = &[
            ".git",
            "node_modules",
            "target",
            "dist",
            ".tmp",
            "__pycache__",
            "coverage",
            "backups",
        ];
        const TEXT_EXTS: &[&str] = &[
            "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "md", "txt", "json", "toml",
            "yaml", "yml", "sql", "css", "scss", "html", "sh", "ps1", "bat", "xml", "ini",
        ];
        const MAX_FILES_REPORTED: usize = 40;
        const MAX_TOTAL_MATCHES: usize = 100;
        const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
        const MAX_OUTPUT_BYTES: usize = 16_000;

        let mut results: Vec<String> = Vec::new();
        let mut total_matches = 0usize;
        let mut total_bytes = 0usize;
        let mut truncated = false;

        let walker = walkdir::WalkDir::new(&search_root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_dir() {
                    let name = entry.file_name().to_string_lossy();
                    return !SKIP_DIRS.iter().any(|s| *s == name.as_ref());
                }
                true
            });

        for entry in walker.flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let rel_display = path
                .strip_prefix(&display_base)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");

            if crate::agent::runner::mission_tools::is_prohibited_secret_path(&rel_display) {
                continue;
            }

            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| TEXT_EXTS.contains(&e.to_lowercase().as_str()))
                .unwrap_or(false);
            if !ext_ok {
                continue;
            }

            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > MAX_FILE_BYTES {
                continue;
            }

            let Ok(content) = tokio::fs::read_to_string(path).await else {
                continue;
            };

            let mut file_hits = Vec::new();
            for (idx, line) in content.lines().enumerate() {
                if matcher.is_match(line) {
                    let trimmed = line.trim();
                    let snippet = if trimmed.len() > 220 {
                        format!("{}...", &trimmed[..trimmed.floor_char_boundary(220)])
                    } else {
                        trimmed.to_string()
                    };
                    file_hits.push(format!("{}: {}", idx + 1, snippet));
                    total_matches += 1;
                    if total_matches >= MAX_TOTAL_MATCHES {
                        truncated = true;
                        break;
                    }
                }
            }

            if !file_hits.is_empty() {
                let block = format!("--- {} ---\n{}", rel_display, file_hits.join("\n"));
                total_bytes += block.len();
                results.push(block);
                if results.len() >= MAX_FILES_REPORTED || total_bytes >= MAX_OUTPUT_BYTES || truncated {
                    truncated = true;
                    break;
                }
            }
        }

        if results.is_empty() {
            Ok(format!("(No matches found for '{}' in {})", query, dir))
        } else {
            let suffix = if truncated {
                format!(
                    "\n\n... [Truncated at {} match(es) across {} file(s); narrow 'path' or 'query' for remaining matches]",
                    total_matches,
                    results.len()
                )
            } else {
                String::new()
            };
            Ok(format!(
                "(GREP RESULTS FOR '{}' IN {} — {} match(es) in {} file(s)):\n\n{}{}",
                query,
                dir,
                total_matches,
                results.len(),
                results.join("\n\n"),
                suffix
            ))
        }
    }
}





// Metadata: [fs_tools]
