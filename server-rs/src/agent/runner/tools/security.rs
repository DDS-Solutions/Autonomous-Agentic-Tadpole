//! @docs ARCHITECTURE:Registry
//! 
//! ### AI Assist Note
//! **Core technical resource for the Tadpole OS Sovereign infrastructure.**
//! This module implements high-fidelity logic for the Sovereign Reality layer.
//! 
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, state desynchronization, or resource exhaustion.
//! - **Telemetry Link**: Search `[security]` in tracing logs.

use crate::agent::runner::RunContext;
use crate::agent::types::ToolCall;
use crate::agent::runner::AgentRunner;
// use crate::agent::constants::{AGENT_CEO, AGENT_COO, AGENT_ALPHA};
use super::error::ToolExecutionError;

#[derive(Debug)]
pub struct ValidationResult {
    pub oversight_required: bool,
    pub oversight_reason: String,
    pub dual_control_required: bool,
    pub aletheia_verdict: Option<String>,
}

#[async_trait::async_trait]
pub trait SecurityManager: Send + Sync {
    async fn pre_validate(&self, runner: &AgentRunner, ctx: &RunContext, fc: &ToolCall) -> Result<ValidationResult, ToolExecutionError>;
}

pub struct DefaultSecurityManager;

#[async_trait::async_trait]
impl SecurityManager for DefaultSecurityManager {
    async fn pre_validate(&self, runner: &AgentRunner, ctx: &RunContext, fc: &ToolCall) -> Result<ValidationResult, ToolExecutionError> {
        let mut trigger_oversight = false;
        let mut oversight_reason = String::new();
        let mut dual_control_required = false;
        let normalized_name = super::normalize_tool_name(&fc.name);

        // 🛡️ [Parameter-Smuggling Defense] Reject ambiguous multi-alias path payloads fail-closed
        if let Some((first_path, conflicting_path)) = super::has_conflicting_path_aliases(&fc.args) {
            tracing::warn!(
                "🛡️ [Security] Conflicting path aliases in tool '{}' by agent '{}': '{}' vs '{}'",
                fc.name,
                ctx.agent_id,
                first_path,
                conflicting_path
            );
            return Err(ToolExecutionError::SecurityBlocked(format!(
                "Conflicting path parameter aliases detected in '{}' ('{}' vs '{}'). Supply a single canonical path.",
                fc.name, first_path, conflicting_path
            )));
        }

        // 🛡️ [FR-11 Permission Firewall] Plane 2: SMB-Digital-Twin Boundary Enforcement
        if ctx.execution_plane == crate::agent::types::ExecutionPlane::SmbDigitalTwin {
            // 1. Prohibit host shell execution
            if matches!(fc.name.as_str(), "execute_shell" | "run_command" | "exec_command" | "terminal" | "shell")
                || matches!(normalized_name.as_str(), "execute_shell" | "run_command" | "exec_command" | "terminal" | "shell") {
                tracing::warn!("🛡️ [FR-11] Agent '{}' in Plane 2 (SMB-Digital-Twin) attempted host shell tool '{}'", ctx.agent_id, fc.name);
                return Err(ToolExecutionError::SecurityBlocked(
                    "FR-11 Permission Firewall: Plane 2 (SMB-Digital-Twin) agents are prohibited from executing host shells".to_string()
                ));
            }

            // 2. Prohibit mutating engine codebase (normalized components block ./server-rs & traversal)
            if matches!(fc.name.as_str(), "write_file" | "write_to_file" | "patch_file" | "replace_file_content" | "edit_file" | "create_file" | "delete_file") {
                let raw_path = extract_path_arg(&fc.args).unwrap_or("");
                let is_engine_codebase = match normalize_relative_components(raw_path) {
                    None => !raw_path.is_empty(), // fail closed on absolute paths or `..` traversal
                    Some(parts) => parts.first().is_some_and(|first| {
                        let seg = first.to_ascii_lowercase();
                        matches!(
                            seg.as_str(),
                            "server-rs" | "src" | "src-tauri" | "crates" | "execution" | "directives" | ".agent"
                        )
                    }),
                };

                if is_engine_codebase {
                    tracing::warn!("🛡️ [FR-11] Agent '{}' in Plane 2 (SMB-Digital-Twin) attempted mutating engine codebase path '{}'", ctx.agent_id, raw_path);
                    return Err(ToolExecutionError::SecurityBlocked(
                        format!("FR-11 Permission Firewall: Plane 2 (SMB-Digital-Twin) agents are prohibited from modifying engine codebase at '{}'", raw_path)
                    ));
                }
            }
        }

        // 🛡️ [Mandate Envelope] Allowed tools & Path boundary enforcement
        if let Some(ref allowed) = ctx.mandate.allowed_tools {
            if !allowed.is_empty()
                && !matches!(fc.name.as_str(), "complete_mission" | "issue_alpha_directive" | "set_confidence")
                && !allowed.iter().any(|t| t == &fc.name || t == &normalized_name)
            {
                tracing::warn!("🛡️ [Mandate] Agent '{}' attempted tool '{}' outside Mandate allowed_tools", ctx.agent_id, fc.name);
                return Err(ToolExecutionError::SecurityBlocked(format!(
                    "Mandate violation: tool '{}' is not permitted in the active Mandate envelope",
                    fc.name
                )));
            }
        }

        if let Some(ref boundary) = ctx.mandate.path_boundary {
            let trimmed_boundary = boundary.trim();
            if !trimmed_boundary.is_empty() {
                if let Some(path_arg) = extract_path_arg(&fc.args) {
                    if !is_within_path_boundary(path_arg, trimmed_boundary) {
                        tracing::warn!(
                            "🛡️ [Mandate] Agent '{}' attempted path '{}' outside Mandate path_boundary '{}'",
                            ctx.agent_id,
                            path_arg,
                            trimmed_boundary
                        );
                        return Err(ToolExecutionError::SecurityBlocked(format!(
                            "Mandate violation: path '{}' escapes boundary '{}'",
                            path_arg, trimmed_boundary
                        )));
                    }
                }
            }
        }

        // 1. [CBS] Skill-Based Security Allowlist
        if let Some(agent) = runner.state.registry.agents.get(&ctx.agent_id) {
            let allowed_skills = &agent.value().capabilities.skills;
            let is_orchestrator = ctx.agent_id == crate::agent::constants::AGENT_CEO || ctx.agent_id == crate::agent::constants::AGENT_COO;
            let is_safe = is_safe_skill(&fc.name, &normalized_name, runner);

            let is_allowed = allowed_skills.is_empty()
                || allowed_skills.contains(&fc.name)
                || allowed_skills.contains(&normalized_name)
                || (normalized_name == "patch_file"
                    && allowed_skills.iter().any(|s| s == "write_file" || s == "filesystem"))
                || (normalized_name == "execute_shell"
                    && allowed_skills.iter().any(|s| s == "shell" || s == "terminal"))
                || allowed_skills.iter().any(|s| s == "all" || s == "execution" || s == "*");

            if !is_orchestrator && !is_safe && !is_allowed {
                tracing::warn!("🛡️ [CBS] Agent {} attempted unauthorized skill: {} (normalized: {})", ctx.agent_id, fc.name, normalized_name);
                runner.broadcast_sys(
                    &format!("🛡️ CBS: {} attempted unauthorized skill: {}", ctx.name, fc.name),
                    "error",
                    Some(ctx.mission_id.clone()),
                );
                return Err(ToolExecutionError::SecurityBlocked(format!("Skill '{}' not in agent allowlist", fc.name)));
            }

            // 2. [Hierarchy Guard] Enforce strategic delegation for CEO/COO
            if matches!(fc.name.as_str(), "spawn_subagent" | "recruit_specialist") || matches!(normalized_name.as_str(), "spawn_subagent" | "recruit_specialist") {
                if ctx.agent_id == crate::agent::constants::AGENT_CEO {
                    tracing::warn!("🛡️ [Hierarchy Guard] CEO (ID: {}) blocked from spawning specialists directly.", crate::agent::constants::AGENT_CEO);
                    runner.broadcast_sys("🛡️ Hierarchy Guard: CEO blocked from direct worker recruitment. Use 'issue_alpha_directive' instead.", "warning", Some(ctx.mission_id.clone()));
                    return Err(ToolExecutionError::HierarchyBlocked("As CEO, you are prohibited from direct worker recruitment. You MUST use 'issue_alpha_directive' to delegate complex missions to the COO.".to_string()));
                }
                if ctx.agent_id == crate::agent::constants::AGENT_COO {
                    let mut targets: Vec<&str> = Vec::new();
                    if let Some(single) = fc.args.get("agent_id").and_then(|v| v.as_str()) {
                        targets.push(single);
                    }
                    if let Some(arr) = fc.args.get("agent_ids").and_then(|v| v.as_array()) {
                        targets.extend(arr.iter().filter_map(|v| v.as_str()));
                    }
                    if let Some(tasks) = fc.args.get("tasks").and_then(|v| v.as_array()) {
                        for task in tasks {
                            if let Some(aid) = task.get("agent_id").and_then(|v| v.as_str()) {
                                targets.push(aid);
                            }
                        }
                    }
                    let has_non_alpha = targets.is_empty()
                        || targets.iter().any(|t| *t != crate::agent::constants::AGENT_ALPHA);
                    if has_non_alpha {
                        let rejected = targets.first().copied().unwrap_or("");
                        tracing::warn!("🛡️ [Hierarchy Guard] COO (ID: {}) blocked from spawning specialist '{}' directly.", crate::agent::constants::AGENT_COO, rejected);
                        runner.broadcast_sys("🛡️ Hierarchy Guard: COO blocked from direct worker recruitment. Use Alpha Node commander instead.", "warning", Some(ctx.mission_id.clone()));
                        return Err(ToolExecutionError::HierarchyBlocked("As COO, you are prohibited from direct worker recruitment. You MUST recruit an Alpha Node (ID: alpha) to serve as Swarm Mission Commander.".to_string()));
                    }
                }
            }
        }

        // 3. [Dynamic Policy] Evaluate declarative Policy-as-Code rules + legacy permission_policies
        let target_path_opt = extract_path_arg(&fc.args).map(|p| p.replace('\\', "/"));
        let privacy_mode = runner
            .state
            .governance
            .privacy_mode
            .load(std::sync::atomic::Ordering::Acquire);
        let eval_ctx = crate::security::permissions::PolicyEvalContext {
            tool_name: normalized_name.clone(),
            path: target_path_opt,
            agent_id: Some(ctx.agent_id.clone()),
            estimated_cost_usd: Some(ctx.budget_usd),
            privacy_mode,
        };
        let policy_eval = runner.state.security.permission_policy.evaluate(&eval_ctx).await;

        if policy_eval.matched_rule_id.is_some() {
            match policy_eval.effective_action.as_str() {
                "deny" => {
                    return Err(ToolExecutionError::SecurityBlocked(policy_eval.reason));
                }
                "dual_control" => {
                    trigger_oversight = true;
                    dual_control_required = true;
                    oversight_reason = policy_eval.reason;
                }
                "prompt" => {
                    trigger_oversight = true;
                    if policy_eval.require_admin {
                        dual_control_required = true;
                    }
                    oversight_reason = policy_eval.reason;
                }
                "allow" => {
                    if policy_eval.require_admin {
                        trigger_oversight = true;
                        dual_control_required = true;
                        oversight_reason = policy_eval.reason;
                    }
                }
                _ => {
                    trigger_oversight = true;
                    oversight_reason = policy_eval.reason;
                }
            }
        } else {
            let mut policy_mode = {
                let mode = runner.state.security.permission_policy.get_mode(&fc.name, &ctx.agent_id).await;
                if mode == crate::security::permissions::PermissionMode::Prompt && normalized_name != fc.name {
                    let norm_mode = runner.state.security.permission_policy.get_mode(&normalized_name, &ctx.agent_id).await;
                    if norm_mode != crate::security::permissions::PermissionMode::Prompt {
                        norm_mode
                    } else {
                        mode
                    }
                } else {
                    mode
                }
            };

            // If the mode defaulted to Prompt (no explicit rule in permission_policies)
            // and Auto-Approve Safe Skills is enabled, allow safe read-only skills to pass through.
            let has_explicit = runner.state.security.permission_policy.has_explicit_policy(&fc.name, &ctx.agent_id)
                || runner.state.security.permission_policy.has_explicit_policy(&normalized_name, &ctx.agent_id);

            if policy_mode == crate::security::permissions::PermissionMode::Prompt && !has_explicit {
                let is_safe = is_safe_skill(&fc.name, &normalized_name, runner);
                let auto_approve = runner.state.governance.auto_approve_safe_skills.load(std::sync::atomic::Ordering::Relaxed);
                if is_safe && auto_approve {
                    tracing::info!("⚡ [Security] Auto-confirming safe skill pass-through for '{}'", fc.name);
                    policy_mode = crate::security::permissions::PermissionMode::Allow;
                }
            }

            match policy_mode {
                crate::security::permissions::PermissionMode::Deny => {
                    return Err(ToolExecutionError::SecurityBlocked(format!("Policy for '{}' is set to DENY", fc.name)));
                }
                crate::security::permissions::PermissionMode::Prompt => {
                    trigger_oversight = true;
                    oversight_reason = format!("Sovereign Policy requires 'Prompt' for tool: {}", fc.name);
                }
                crate::security::permissions::PermissionMode::Allow => {}
            }
        }

        if !trigger_oversight {
            // 4. [Security Gate] Skill Manifest Validation
            let is_safe = is_safe_skill(&fc.name, &normalized_name, runner);
            let auto_approve = runner.state.governance.auto_approve_safe_skills.load(std::sync::atomic::Ordering::Relaxed);

            if !(is_safe && auto_approve) {
                let mut manifest_requires = false;

                if let Some(manifest) = runner.state.registry.skill_registry.get(&fc.name).or_else(|| runner.state.registry.skill_registry.get(&normalized_name)) {
                    if manifest.requires_oversight {
                        manifest_requires = true;
                    }
                }
                if !manifest_requires {
                    let requires_oversight = {
                        let snapshot = runner.state.registry.skills.snapshot();
                        snapshot.skills.get(&fc.name).or_else(|| snapshot.skills.get(&normalized_name)).map(|s| s.oversight_required).unwrap_or(false)
                    };
                    if requires_oversight {
                        manifest_requires = true;
                    }
                }

                if manifest_requires {
                    trigger_oversight = true;
                    oversight_reason = format!("Security Gate triggered by manifest for: {}", fc.name);
                }
            }
        }

        // 5. [Agent-Level Oversight]
        if let Some(agent) = runner.state.registry.agents.get(&ctx.agent_id) {
            if agent.value().requires_oversight {
                trigger_oversight = true;
                oversight_reason = format!("Mandatory oversight enabled for agent: {}", ctx.name);
            }
        }

        Ok(ValidationResult {
            oversight_required: trigger_oversight,
            oversight_reason,
            dual_control_required,
            aletheia_verdict: None,
        })
    }
}

/// Determines whether a skill or tool call represents a safe, read-only inspection operation.
fn is_safe_skill(name: &str, normalized_name: &str, runner: &AgentRunner) -> bool {
    let is_builtin_safe = matches!(
        name,
        "read_file"
            | "read_codebase_file"
            | "list_files"
            | "list_dir"
            | "grep_search"
            | "get_current_time"
            | "calculate"
            | "share_finding"
            | "update_working_memory"
            | "blackboard_write"
            | "blackboard_read"
            | "get_file_contents"
            | "get_project_status"
            | "get_agent_metrics"
            | "get_current_mission_status"
            | "search_global_vault"
            | "list_skill_metadata"
            | "complete_mission"
            | "pin_mission"
            | "search_mission_knowledge"
            | "issue_alpha_directive"
            | "security_scan"
            | "parity_guard"
            | "verify_ai_context"
            | "verify_telemetry"
            | "debrief_mission"
            | "mission_diagnose"
            | "db_health_check"
            | "parse_errors"
            | "resource_check"
            | "system_telemetry"
            | "get_symbol_context"
            | "get_impacted_tests"
            | "list_file_symbols"
            | "get_symbol_body"
            | "fetch_url"
    ) || matches!(
        normalized_name,
        "read_file"
            | "read_codebase_file"
            | "list_files"
            | "list_dir"
            | "grep_search"
            | "get_current_time"
            | "calculate"
            | "share_finding"
            | "update_working_memory"
            | "blackboard_write"
            | "blackboard_read"
            | "get_file_contents"
            | "get_project_status"
            | "get_agent_metrics"
            | "get_current_mission_status"
            | "search_global_vault"
            | "list_skill_metadata"
            | "complete_mission"
            | "pin_mission"
            | "search_mission_knowledge"
            | "issue_alpha_directive"
            | "security_scan"
            | "parity_guard"
            | "verify_ai_context"
            | "verify_telemetry"
            | "debrief_mission"
            | "mission_diagnose"
            | "db_health_check"
            | "parse_errors"
            | "resource_check"
            | "system_telemetry"
            | "get_symbol_context"
            | "get_impacted_tests"
            | "list_file_symbols"
            | "get_symbol_body"
            | "fetch_url"
    );

    if is_builtin_safe {
        return true;
    }

    if let Some(manifest) = runner.state.registry.skill_registry.get(name).or_else(|| runner.state.registry.skill_registry.get(normalized_name)) {
        if !manifest.requires_oversight && manifest.danger_level == crate::agent::skill_manifest::DangerLevel::Low {
            return true;
        }
    }

    let snapshot = runner.state.registry.skills.snapshot();
    if let Some(skill) = snapshot.skills.get(name).or_else(|| snapshot.skills.get(normalized_name)) {
        if !skill.oversight_required {
            return true;
        }
    }

    false
}

fn extract_path_arg(args: &serde_json::Value) -> Option<&str> {
    super::extract_target_path(args).or_else(|| {
        args.get("dir")
            .or_else(|| args.get("directory"))
            .or_else(|| args.get("target"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })
}

fn normalize_relative_components(raw: &str) -> Option<Vec<String>> {
    use std::path::{Component, Path};
    let unified = raw.replace('\\', "/");
    let mut parts = Vec::new();
    for comp in Path::new(&unified).components() {
        match comp {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().to_string()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts)
}

fn is_within_path_boundary(path_arg: &str, boundary: &str) -> bool {
    let Some(path_parts) = normalize_relative_components(path_arg) else {
        return false;
    };
    let Some(boundary_parts) = normalize_relative_components(boundary) else {
        return false;
    };
    !boundary_parts.is_empty()
        && path_parts.len() >= boundary_parts.len()
        && path_parts[..boundary_parts.len()] == boundary_parts[..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::types::{AcceptMode, Mandate};

    #[tokio::test]
    async fn test_mandate_allowed_tools_and_path_boundary() {
        let state = std::sync::Arc::new(crate::state::AppState::new_minimal_mock().await);
        let runner = AgentRunner::new(state);
        let ctx = RunContext {
            agent_id: "specialist-mandate".to_string(),
            mandate: Mandate {
                allowed_tools: Some(vec!["read_file".to_string()]),
                path_boundary: Some("src/components".to_string()),
                accept_mode: AcceptMode::Observe,
                ..Default::default()
            },
            accept_mode: AcceptMode::Observe,
            ..Default::default()
        };

        // Allowed tool within path_boundary passes security pre_validate
        let ok_call = ToolCall {
            name: "read_file".to_string(),
            args: serde_json::json!({"path": "src/components/App.tsx"}),
        };
        assert!(DefaultSecurityManager.pre_validate(&runner, &ctx, &ok_call).await.is_ok());

        // Path traversal escaping boundary is blocked
        let bad_path_call = ToolCall {
            name: "read_file".to_string(),
            args: serde_json::json!({"path": "src/components/../../.env"}),
        };
        assert!(DefaultSecurityManager.pre_validate(&runner, &ctx, &bad_path_call).await.is_err());

        // Out-of-boundary path is blocked
        let outside_path_call = ToolCall {
            name: "read_file".to_string(),
            args: serde_json::json!({"path": "server-rs/src/main.rs"}),
        };
        assert!(DefaultSecurityManager.pre_validate(&runner, &ctx, &outside_path_call).await.is_err());

        // Disallowed tool outside Mandate.allowed_tools is blocked
        let bad_tool_call = ToolCall {
            name: "list_files".to_string(),
            args: serde_json::json!({"directory": "src/components"}),
        };
        assert!(DefaultSecurityManager.pre_validate(&runner, &ctx, &bad_tool_call).await.is_err());
    }
}

// Metadata: [security]

