//! @docs ARCHITECTURE:Registry
//! 
//! ### AI Assist Note
//! **! @docs ARCHITECTURE:Runner**
//! This module implements high-fidelity logic for the Sovereign Reality layer.
//! 
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, state desynchronization, or resource exhaustion.
//! - **Telemetry Link**: Search `[manifest]` in tracing logs.
//! 
//! @docs ARCHITECTURE:Runner
//!
//! ### Tool Manifest
//! Centralized repository of all core tool definitions.
//! Synchronizes Discovery (Synthesis) and Execution (Dispatcher).

use super::trait_tool::ToolDefinitionData;

pub fn load_core_tool_manifest() -> Vec<ToolDefinitionData> {
    vec![
        // --- Core Operational Tools ---
        ToolDefinitionData {
            name: "get_current_time".to_string(),
            description: "Returns the authoritative local and UTC system date and time from the physical host machine clock.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDefinitionData {
            name: "spawn_subagent".to_string(),
            description: "Spawns one or more specialized sub-agents in parallel or as a dependency-aware DAG (`tasks` with `depends_on`).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string", "description": "The ID of the specialist agent to recruit." },
                    "agent_ids": { "type": "array", "items": { "type": "string" }, "description": "Optional: multiple specialist IDs." },
                    "message": { "type": "string", "description": "Instruction for the sub-agent(s)." },
                    "role": { "type": "string", "description": "Optional: override role." },
                    "tasks": {
                        "type": "array",
                        "description": "Optional dependency-aware task DAG executed wave-by-wave via TaskGraph.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string", "description": "Unique task identifier in this DAG." },
                                "agent_id": { "type": "string", "description": "Target sub-agent ID for this task." },
                                "message": { "type": "string", "description": "Task-specific instruction." },
                                "depends_on": {
                                    "type": "array",
                                    "items": { "type": "string" },
                                    "description": "Upstream task IDs that must complete before this task starts."
                                }
                            },
                            "required": ["id", "agent_id", "message"]
                        }
                    }
                },
                "required": []
            }),
        },
        ToolDefinitionData {
            name: "issue_alpha_directive".to_string(),
            description: "Delegates a complex mission to Tadpole Alpha (the COO).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "directive": { "type": "string", "description": "Strategic objective to delegate." }
                },
                "required": ["directive"]
            }),
        },
        ToolDefinitionData {
            name: "share_finding".to_string(),
            description: "Shares a key finding, insight, or data point with the rest of the swarm.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "topic": { "type": "string" },
                    "finding": { "type": "string" }
                },
                "required": ["topic", "finding"]
            }),
        },
        ToolDefinitionData {
            name: "send_mission_directive".to_string(),
            description: "Directly delegates a specific task or instruction to another agent.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string" },
                    "instruction": { "type": "string" }
                },
                "required": ["agent_id", "instruction"]
            }),
        },
        ToolDefinitionData {
            name: "archive_to_global_vault".to_string(),
            description: "Archives critical intelligence to durable institutional memory (and optional vector vault).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "Short topic label for indexing (alias: summary)." },
                    "content": { "type": "string", "description": "The reusable finding or lesson to archive." },
                    "summary": { "type": "string", "description": "Optional alias for topic." }
                },
                "required": ["topic", "content"]
            }),
        },
        ToolDefinitionData {
            name: "search_global_vault".to_string(),
            description: "Searches the swarm-wide global vault.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" }
                },
                "required": ["query"]
            }),
        },
        ToolDefinitionData {
            name: "synthesize_micro_script".to_string(),
            description: "Autonomously synthesizes a new micro-script (skill).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "skill_name": { "type": "string" },
                    "description": { "type": "string" },
                    "code": { "type": "string" }
                },
                "required": ["skill_name", "description", "code"]
            }),
        },
        ToolDefinitionData {
            name: "refactor_synthesized_skill".to_string(),
            description: "Autonomously refactors or updates an existing micro-script (skill).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "skill_name": { "type": "string" },
                    "new_description": { "type": "string" },
                    "new_code": { "type": "string" }
                },
                "required": ["skill_name", "new_code"]
            }),
        },
        ToolDefinitionData {
            name: "update_working_memory".to_string(),
            description: "Updates your persistent structured working memory (scratchpad).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "memory": { "type": "object" }
                },
                "required": ["memory"]
            }),
        },
        ToolDefinitionData {
            name: "complete_mission".to_string(),
            description: "Signals that the mission objective has been achieved.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "final_report": { "type": "string", "description": "The final executive summary and technical report" },
                    "artifacts": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of file paths that must exist on disk as mission artifacts before completing"
                    }
                },
                "required": ["final_report"]
            }),
        },
        // --- Filesystem Tools ---
        ToolDefinitionData {
            name: "read_file".to_string(),
            description: "Reads content from the local agent workspace sandbox (or offloaded .tmp/tool_overflow/ files) with optional 1-indexed start_line/end_line pagination. For central project codebase files, use read_codebase_file.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filename": { "type": "string", "description": "Relative path to file in workspace" },
                    "path": { "type": "string", "description": "Alias for filename" },
                    "start_line": { "type": "integer", "description": "Optional 1-indexed first line to read (inclusive)" },
                    "end_line": { "type": "integer", "description": "Optional 1-indexed last line to read (inclusive)" }
                },
                "required": ["filename"]
            }),
        },
        ToolDefinitionData {
            name: "patch_file".to_string(),
            description: "Performs a surgical exact-match replacement inside an existing file without rewriting the full file. Safer than write_file for modifying existing source files.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filename": { "type": "string", "description": "Relative path to file in workspace" },
                    "path": { "type": "string", "description": "Alias for filename" },
                    "target": { "type": "string", "description": "Exact existing snippet (including whitespace) to replace" },
                    "replacement": { "type": "string", "description": "Drop-in replacement text (empty string to delete)" },
                    "replace_all": { "type": "boolean", "description": "Optional: replace every occurrence instead of requiring a unique match (default false)" }
                },
                "required": ["filename", "target", "replacement"]
            }),
        },
        ToolDefinitionData {
            name: "write_file".to_string(),
            description: "Creates or overwrites a complete file in the workspace. Prefer patch_file for editing existing files.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filename": { "type": "string" },
                    "path": { "type": "string", "description": "Alias for filename" },
                    "content": { "type": "string" }
                },
                "required": ["filename", "content"]
            }),
        },
        ToolDefinitionData {
            name: "list_files".to_string(),
            description: "Lists directory contents.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "dir": { "type": "string" }
                }
            }),
        },
        ToolDefinitionData {
            name: "delete_file".to_string(),
            description: "Deletes a file from the workspace.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filename": { "type": "string" }
                },
                "required": ["filename"]
            }),
        },
        ToolDefinitionData {
            name: "archive_to_vault".to_string(),
            description: "Appends durable research or findings to the local Markdown vault (subject to oversight).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filename": { "type": "string", "description": "Target Markdown filename inside the vault" },
                    "content": { "type": "string", "description": "Markdown content to archive" }
                },
                "required": ["filename", "content"]
            }),
        },
        ToolDefinitionData {
            name: "read_codebase_file".to_string(),
            description: "Reads any non-secret source or configuration file from the central project codebase repository with optional 1-indexed start_line/end_line pagination.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative path to file in project repository" },
                    "filename": { "type": "string", "description": "Alias for path" },
                    "start_line": { "type": "integer", "description": "Optional 1-indexed first line to read (inclusive)" },
                    "end_line": { "type": "integer", "description": "Optional 1-indexed last line to read (inclusive)" }
                },
                "required": ["path"]
            }),
        },
        ToolDefinitionData {
            name: "grep_search".to_string(),
            description: "Performs a recursive regex or literal search across workspace or codebase text files.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Regex or literal search pattern" },
                    "pattern": { "type": "string", "description": "Alias for query" },
                    "path": { "type": "string", "description": "Optional relative directory or file to search (default '.')" },
                    "dir": { "type": "string", "description": "Alias for path" },
                    "regex": { "type": "boolean", "description": "Treat query as regex (default true; pass false for literal)" }
                },
                "required": ["query"]
            }),
        },
        ToolDefinitionData {
            name: "list_file_symbols".to_string(),
            description: "Extracts top-level functions, structs, classes, and interfaces from a source file via Tree-sitter.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative path to the source file" }
                },
                "required": ["path"]
            }),
        },
        ToolDefinitionData {
            name: "get_symbol_body".to_string(),
            description: "Extracts the exact implementation body of a named symbol from a source file via Tree-sitter.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative path to the source file" },
                    "symbol": { "type": "string", "description": "Exact symbol name to extract" }
                },
                "required": ["path", "symbol"]
            }),
        },
        ToolDefinitionData {
            name: "search_mission_knowledge".to_string(),
            description: "Searches durable institutional knowledge, mission findings, and BM25/TrustGraph hybrid memory.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query" }
                },
                "required": ["query"]
            }),
        },
        ToolDefinitionData {
            name: "pin_mission".to_string(),
            description: "Pins the current mission so it is retained past the 48h Swarm Reaper cleanup cycle.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDefinitionData {
            name: "propose_capability".to_string(),
            description: "Submits a new skill, workflow, or lifecycle hook proposal for operator review.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "type": { "type": "string", "enum": ["skill", "workflow", "hook"] },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "execution_command": { "type": "string" },
                    "schema": { "type": "object" },
                    "hook_type": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["type", "name", "description"]
            }),
        },
        ToolDefinitionData {
            name: "request_peer_audit".to_string(),
            description: "Submits an artifact or diff to another specialist agent for structured peer review.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "reviewer_id": { "type": "string" },
                    "content": { "type": "string" },
                    "criteria": { "type": "string" }
                },
                "required": ["reviewer_id", "content"]
            }),
        },
        ToolDefinitionData {
            name: "submit_peer_review".to_string(),
            description: "Submits structured peer review feedback and approval status for a review request.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "request_id": { "type": "string" },
                    "feedback": { "type": "string" },
                    "status": { "type": "string", "enum": ["approved", "changes_requested", "rejected"] }
                },
                "required": ["request_id", "feedback"]
            }),
        },
        ToolDefinitionData {
            name: "query_financial_logs".to_string(),
            description: "Queries recent mission spend and token cost history from SQLite.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Number of recent mission financial rows to return (1-100, default 10)" }
                }
            }),
        },
        ToolDefinitionData {
            name: "recruit_specialist".to_string(),
            description: "Alias for spawn_subagent: recruits a specialist agent for a delegated task.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string" },
                    "message": { "type": "string" },
                    "role": { "type": "string" }
                },
                "required": ["agent_id", "message"]
            }),
        },
        ToolDefinitionData {
            name: "notify_discord".to_string(),
            description: "Sends a status notification to the configured Discord webhook (subject to oversight).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "message": { "type": "string" }
                },
                "required": ["message"]
            }),
        },
        // --- Advanced Tools ---
        ToolDefinitionData {
            name: "execute_shell".to_string(),
            description: "Executes a terminal command in the mission workspace.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                },
                "required": ["command"]
            }),
        },
        ToolDefinitionData {
            name: "search_web".to_string(),
            description: "Performs a web search.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" }
                },
                "required": ["query"]
            }),
        },
        ToolDefinitionData {
            name: "fetch_url".to_string(),
            description: "Retrieves the text content of a public URL.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string" }
                },
                "required": ["url"]
            }),
        },
        ToolDefinitionData {
            name: "get_agent_metrics".to_string(),
            description: "Retrieves performance metrics for a specific agent.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string" }
                },
                "required": ["agent_id"]
            }),
        },
        ToolDefinitionData {
            name: "script_builder".to_string(),
            description: "Executes a batch of tool calls sequentially.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "tool": { "type": "string" },
                                "params": { "type": "object" }
                            },
                            "required": ["tool"]
                        }
                    }
                },
                "required": ["steps"]
            }),
        },
        ToolDefinitionData {
            name: "visual_inspect_ui".to_string(),
            description: "Triggers the Sovereign Browser Specialist to analyze the active dashboard UI state via local inference.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "description": "Specific question or instruction for the UI analysis." }
                },
                "required": ["prompt"]
            }),
        },
        ToolDefinitionData {
            name: "save_to_local_memory".to_string(),
            description: "Archives critical information to the browser's local vector memory (IndexedDB).".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "The information to archive." },
                    "metadata": { "type": "object", "description": "Optional metadata." }
                },
                "required": ["text"]
            }),
        },
        ToolDefinitionData {
            name: "search_local_memory".to_string(),
            description: "Performs a semantic search across information stored in the browser's local vector memory.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query." },
                    "limit": { "type": "integer", "description": "Number of results to return (default 5)." }
                },
                "required": ["query"]
            }),
        },
        ToolDefinitionData {
            name: "get_symbol_context".to_string(),
            description: "Resolves the structural caller and callee graph of a symbol within a strict token budget using Tree-sitter AST, providing optimal context without reading entire files.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "The symbol name to resolve context for (e.g. function or struct name)." },
                    "path": { "type": "string", "description": "Relative file path containing the symbol." },
                    "budget": { "type": "integer", "description": "Max token budget for returned symbols (default 2000)." }
                },
                "required": ["symbol", "path"]
            }),
        },
        ToolDefinitionData {
            name: "get_impacted_tests".to_string(),
            description: "Finds all test files in the blast radius of a symbol or file change using the AST dependency graph.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "The modified symbol name, or '*' for the entire file." },
                    "path": { "type": "string", "description": "Relative file path that was modified." }
                },
                "required": ["path"]
            }),
        },
        ToolDefinitionData {
            name: "blackboard_write".to_string(),
            description: "Writes a structured key (optionally with `base#facet` notation) to the SharedBlackboard for the current mission swarm.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "Blackboard key or 'base#facet' composite key." },
                    "value": { "description": "JSON value or string to store on the shared mission blackboard." },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Optional filter tags." }
                },
                "required": ["key", "value"]
            }),
        },
        ToolDefinitionData {
            name: "blackboard_read".to_string(),
            description: "Reads a specific key or lists tagged entries from the SharedBlackboard for the current mission swarm.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "Optional specific key or 'base#facet' to retrieve." },
                    "tag": { "type": "string", "description": "Optional tag filter when listing entries." }
                },
                "required": []
            }),
        },
    ]
}

// Metadata: [manifest]
