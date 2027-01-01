//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Oversight Gate**: The human-in-the-loop safety mechanism. Intercepts
//! sensitive tool calls and skill proposals, enriches them with unified diff
//! previews, Symbol Graph blast-radius telemetry, and mission budget context,
//! persists `decision_context` & `dual_control_required` in SQLite, and uses
//! `tokio::sync::oneshot` to pause agent execution until `OversightResolution` arrives.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[oversight]` in tracing logs.
//! - **Failure Path**: Oversight channel timeout, duplicate entry IDs,
//!   or telemetry broadcast failure during status updates.
//! - **Trace Scope**: `server-rs::agent::runner::oversight`

use super::AgentRunner;
use crate::agent::types::{OversightDecisionContext, ToolCallAudit};
use crate::state::hubs::comm::OversightResolution;
use sqlx::Row;

const MAX_DIFF_PREVIEW_BYTES: usize = 8 * 1024;

struct OversightDropGuard {
    entry_id: String,
    state: std::sync::Arc<crate::state::AppState>,
    completed: bool,
}

impl Drop for OversightDropGuard {
    fn drop(&mut self) {
        if !self.completed {
            let entry_id = self.entry_id.clone();
            let state = self.state.clone();
            state.comms.oversight_queue.remove(&entry_id);
            state.comms.oversight_resolvers.remove(&entry_id);
            state.comms.oversight_answers.remove(&entry_id);
            tokio::spawn(async move {
                let _ = sqlx::query(
                    "UPDATE oversight_log SET status = 'cancelled' WHERE id = ? AND status = 'pending'",
                )
                .bind(&entry_id)
                .execute(&state.resources.pool)
                .await;
            });
        }
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n... [truncated]", &s[..end])
}

/// Generates a compact redacted diff or command preview for Oversight decision cards.
pub(crate) fn build_redacted_action_preview(
    tool_name: &str,
    params: &serde_json::Value,
    workspace_root: &std::path::Path,
) -> (Option<String>, Vec<String>) {
    let normalized = super::tools::normalize_tool_name(tool_name);
    let target_path = params
        .get("path")
        .or_else(|| params.get("file_path"))
        .or_else(|| params.get("filename"))
        .or_else(|| params.get("file_name"))
        .or_else(|| params.get("file"))
        .or_else(|| params.get("target_path"))
        .and_then(|v| v.as_str())
        .map(|s| s.replace('\\', "/"));

    let mut target_paths = Vec::new();
    if let Some(ref p) = target_path {
        if !p.trim().is_empty() {
            target_paths.push(p.clone());
        }
    }

    if matches!(
        normalized.as_str(),
        "execute_shell" | "run_command" | "exec_command"
    ) {
        let cmd = params
            .get("command")
            .or_else(|| params.get("cmd"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if cmd.is_empty() {
            return (None, target_paths);
        }
        let preview = crate::utils::security::redact_secrets(&format!("$ {}", cmd));
        return (Some(truncate_utf8(&preview, MAX_DIFF_PREVIEW_BYTES)), target_paths);
    }

    if matches!(
        normalized.as_str(),
        "write_file"
            | "write_to_file"
            | "edit_file"
            | "patch_file"
            | "replace_file_content"
            | "delete_file"
    ) {
        let Some(ref rel) = target_path else {
            return (None, target_paths);
        };
        if normalized == "delete_file" {
            return (
                Some(format!("--- a/{rel}\n+++ /dev/null\n@@ DELETE FILE @@")),
                target_paths,
            );
        }
        if matches!(normalized.as_str(), "patch_file" | "edit_file" | "replace_file_content") {
            if let (Some(target), Some(replacement)) = (
                params.get("target").and_then(|v| v.as_str()),
                params.get("replacement").and_then(|v| v.as_str()),
            ) {
                let mut diff = format!("--- a/{rel}\n+++ b/{rel}\n@@ SURGICAL PATCH @@\n");
                for line in target.lines().take(40) {
                    diff.push_str(&format!("-{}\n", line));
                }
                for line in replacement.lines().take(40) {
                    diff.push_str(&format!("+{}\n", line));
                }
                let redacted = crate::utils::security::redact_secrets(&diff);
                return (Some(truncate_utf8(&redacted, MAX_DIFF_PREVIEW_BYTES)), target_paths);
            }
        }
        let proposed = params
            .get("content")
            .or_else(|| params.get("code"))
            .or_else(|| params.get("replacement"))
            .or_else(|| params.get("patch"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let existing = crate::utils::security::validate_path(workspace_root, rel)
            .ok()
            .and_then(|abs| std::fs::read_to_string(abs).ok());

        let mut diff = String::new();
        match existing {
            Some(old_text) => {
                diff.push_str(&format!("--- a/{rel}\n+++ b/{rel}\n"));
                let old_lines: Vec<&str> = old_text.lines().collect();
                let new_lines: Vec<&str> = proposed.lines().collect();
                let max_preview_lines = 80usize;
                let mut shown = 0usize;
                for (i, line) in old_lines.iter().enumerate() {
                    if new_lines.get(i) != Some(line) {
                        diff.push_str(&format!("-{}\n", line));
                        shown += 1;
                        if shown >= max_preview_lines / 2 {
                            break;
                        }
                    }
                }
                for (i, line) in new_lines.iter().enumerate() {
                    if old_lines.get(i) != Some(line) {
                        diff.push_str(&format!("+{}\n", line));
                        shown += 1;
                        if shown >= max_preview_lines {
                            break;
                        }
                    }
                }
            }
            None => {
                diff.push_str(&format!("--- /dev/null\n+++ b/{rel}\n"));
                for line in proposed.lines().take(60) {
                    diff.push_str(&format!("+{}\n", line));
                }
            }
        }
        let redacted = crate::utils::security::redact_secrets(&diff);
        return (Some(truncate_utf8(&redacted, MAX_DIFF_PREVIEW_BYTES)), target_paths);
    }

    (None, target_paths)
}

impl AgentRunner {
    // ─────────────────────────────────────────────────────────
    //  OVERSIGHT (HUMAN-IN-THE-LOOP)
    // ─────────────────────────────────────────────────────────

    /// Submits a tool call for manual user approval.
    /// Returns true if approved, false if rejected.
    pub async fn submit_oversight(
        &self,
        tool_call: ToolCallAudit,
        mission_id: Option<String>,
    ) -> Result<bool, crate::error::AppError> {
        let res = self
            .submit_oversight_with_context(tool_call, mission_id, None)
            .await?;
        Ok(res.approved)
    }

    /// Submits a tool call or circuit-breaker event for manual approval with optional operator guidance.
    /// Returns (approved: bool, guidance: Option<String>).
    pub async fn submit_oversight_with_guidance(
        &self,
        tool_call: ToolCallAudit,
        mission_id: Option<String>,
    ) -> Result<(bool, Option<String>), crate::error::AppError> {
        let res = self
            .submit_oversight_with_context(tool_call, mission_id, None)
            .await?;
        Ok((res.approved, res.guidance))
    }

    /// Submits a tool call with full `OversightDecisionContext` enrichment, persisting both
    /// `decision_context` and `dual_control_required` in `oversight_log` so security controls
    /// survive server restarts.
    pub async fn submit_oversight_with_context(
        &self,
        mut tool_call: ToolCallAudit,
        mission_id: Option<String>,
        precomputed_context: Option<OversightDecisionContext>,
    ) -> Result<OversightResolution, crate::error::AppError> {
        let entry_id = uuid::Uuid::new_v4().to_string();
        tool_call.mission_id = mission_id.clone();

        let payload_json = crate::utils::security::redact_secrets(
            &serde_json::to_string(&tool_call).unwrap_or_default(),
        );
        let params_json = crate::utils::security::redact_secrets(
            &serde_json::to_string(&tool_call.params).unwrap_or_default(),
        );

        let mut sanitized_tool_call = tool_call.clone();
        if let Ok(redacted_val) = serde_json::from_str::<serde_json::Value>(&params_json) {
            sanitized_tool_call.params = redacted_val;
        }

        // Enrich decision context (non-blocking, bounded, redacted)
        let mut ctx = precomputed_context.unwrap_or_default();
        if ctx.diff_preview.is_none() || ctx.target_paths.is_empty() {
            let (preview, paths) = build_redacted_action_preview(
                &tool_call.skill,
                &tool_call.params,
                &self.state.resources.base_dir,
            );
            if ctx.diff_preview.is_none() {
                ctx.diff_preview = preview;
            }
            if ctx.target_paths.is_empty() {
                ctx.target_paths = paths;
            }
        }

        // Attach mission budget/cost snapshot if available
        if let Some(ref mid) = mission_id {
            if ctx.mission_budget_usd.is_none() || ctx.mission_cost_usd.is_none() {
                if let Ok(Some(row)) = sqlx::query(
                    "SELECT budget_usd, cost_usd FROM mission_history WHERE id = ?",
                )
                .bind(mid)
                .fetch_optional(&self.state.resources.pool)
                .await
                {
                    ctx.mission_budget_usd = row.try_get::<f64, _>("budget_usd").ok();
                    ctx.mission_cost_usd = row.try_get::<f64, _>("cost_usd").ok();
                }
            }
        }

        let has_context = ctx.diff_preview.is_some()
            || !ctx.target_paths.is_empty()
            || ctx.blast_radius_count.is_some()
            || !ctx.impacted_tests.is_empty()
            || ctx.mission_budget_usd.is_some()
            || ctx.dual_control_required
            || ctx.aletheia_verdict.is_some();

        let decision_context_opt = if has_context { Some(ctx) } else { None };
        let dual_control_flag: i64 = if decision_context_opt
            .as_ref()
            .is_some_and(|c| c.dual_control_required)
        {
            1
        } else {
            0
        };
        let decision_context_json = decision_context_opt
            .as_ref()
            .and_then(|c| serde_json::to_string(c).ok())
            .map(|raw| crate::utils::security::redact_secrets(&raw));

        let entry = crate::agent::types::OversightEntry {
            id: entry_id.clone(),
            mission_id: mission_id.clone(),
            tool_call: Some(sanitized_tool_call),
            skill_proposal: None,
            status: "pending".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            decision_context: decision_context_opt,
        };

        // Verify foreign key integrity for mission_id to prevent failure in ad-hoc/test environments
        let valid_mission_id = if let Some(ref mid) = mission_id {
            match sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM mission_history WHERE id = ?)",
            )
            .bind(mid)
            .fetch_one(&self.state.resources.pool)
            .await
            {
                Ok(true) => Some(mid.clone()),
                Ok(false) => {
                    tracing::debug!(
                        "Mission ID {} does not exist in mission_history, omitting FK",
                        mid
                    );
                    None
                }
                Err(e) => {
                    tracing::warn!("Failed to query mission_history for mission {}: {}", mid, e);
                    None
                }
            }
        } else {
            None
        };

        // 1. [Persistence] Record action attempt + decision_context + dual_control_required in SQLite FIRST
        sqlx::query(
            "INSERT INTO oversight_log (id, mission_id, agent_id, entry_type, skill, params, status, payload, decision_context, dual_control_required) \
             VALUES (?, ?, ?, 'tool_call', ?, ?, 'pending', ?, ?, ?)",
        )
        .bind(&entry_id)
        .bind(&valid_mission_id)
        .bind(&tool_call.agent_id)
        .bind(&tool_call.skill)
        .bind(&params_json)
        .bind(&payload_json)
        .bind(&decision_context_json)
        .bind(dual_control_flag)
        .execute(&self.state.resources.pool)
        .await?;

        // 2. Create channel for structured OversightResolution and register AFTER DB write succeeds
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.state
            .comms
            .oversight_resolvers
            .insert(entry_id.clone(), tx);

        // 3. Register in the queue for UI discovery
        self.state
            .comms
            .oversight_queue
            .insert(entry_id.clone(), entry.clone());

        let mut drop_guard = OversightDropGuard {
            entry_id: entry_id.clone(),
            state: self.state.clone(),
            completed: false,
        };

        // 4. Notify the UI
        self.state.emit_event(serde_json::json!({
            "type": "oversight:new",
            "entry": entry
        }));

        // 5. Await the user's click in the dashboard with a bounded timeout
        let timeout_duration = if cfg!(test) {
            std::time::Duration::from_millis(250)
        } else {
            let secs = std::env::var("OVERSIGHT_TIMEOUT_SECS")
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(300);
            std::time::Duration::from_secs(secs)
        };

        let mut resolution = match tokio::time::timeout(timeout_duration, rx).await {
            Ok(Ok(res)) => {
                self.state.comms.oversight_queue.remove(&entry_id);
                self.state.comms.oversight_resolvers.remove(&entry_id);
                res
            }
            Ok(Err(_)) => {
                self.state.comms.oversight_queue.remove(&entry_id);
                self.state.comms.oversight_resolvers.remove(&entry_id);
                let _ = sqlx::query("UPDATE oversight_log SET status = 'rejected' WHERE id = ?")
                    .bind(&entry_id)
                    .execute(&self.state.resources.pool)
                    .await;
                OversightResolution::rejected()
            }
            Err(_) => {
                tracing::warn!("⏱️ Oversight request '{}' timed out", entry_id);
                self.state.comms.oversight_queue.remove(&entry_id);
                self.state.comms.oversight_resolvers.remove(&entry_id);
                let _ = sqlx::query("UPDATE oversight_log SET status = 'timeout' WHERE id = ?")
                    .bind(&entry_id)
                    .execute(&self.state.resources.pool)
                    .await;
                OversightResolution::rejected()
            }
        };

        drop_guard.completed = true;
        let fallback_guidance = self
            .state
            .comms
            .oversight_answers
            .remove(&entry_id)
            .map(|(_, a)| a);
        if resolution.guidance.is_none() {
            resolution.guidance = fallback_guidance;
        }
        Ok(resolution)
    }

    // ─────────────────────────────────────────────────────────
    //  TELEMETRY HELPERS
    // ─────────────────────────────────────────────────────────

    pub(crate) fn broadcast_agent_status(&self, agent_id: &str, mission_id: &str, status: &str) {
        let task = self
            .state
            .registry
            .agents
            .get(agent_id)
            .and_then(|a| a.state.current_task.clone());

        let _ = self.state.comms.telemetry_tx.send(serde_json::json!({
            "type": "agent:status",
            "agent_id": agent_id,
            "mission_id": mission_id,
            "status": status,
            "current_task": task
        }));
    }

    /// Centralized status and task update that syncs registry AND broadcasts telemetry.
    pub(crate) fn update_status(
        &self,
        agent_id: &str,
        mission_id: &str,
        status: &str,
        task: Option<&str>,
    ) {
        let Ok(_lifecycle) = self.state.registry.try_lock_agent(agent_id) else {
            return;
        };
        if let Some(mut agent) = self.state.registry.agents.get_mut(agent_id) {
            if agent.health.status == "suspended"
                || agent
                    .state
                    .active_mission
                    .as_ref()
                    .and_then(|mission| mission.get("id"))
                    .and_then(|id| id.as_str())
                    != Some(mission_id)
            {
                return;
            }
            agent.health.status = status.to_string();
            agent.state.current_task = task.map(|t| t.to_string());
        }
        self.broadcast_agent_status(agent_id, mission_id, status);
    }

    pub(crate) fn broadcast_agent_message(&self, agent_id: &str, mission_id: &str, text: &str) {
        let agent_name = self
            .state
            .registry
            .agents
            .get(agent_id)
            .map(|a| a.identity.name.clone())
            .unwrap_or_else(|| agent_id.to_string());
        let _ = self.state.comms.telemetry_tx.send(serde_json::json!({
            "type": "agent:message",
            "agent_id": agent_id,
            "agent_name": agent_name,
            "mission_id": mission_id,
            "text": text,
            "message_id": uuid::Uuid::new_v4().to_string()
        }));
    }

    /// Persists a structured inter-agent / runtime escalation brief (`file_lease_conflict`,
    /// `doom_loop`, `verifier_disagreement`, `budget_envelope`) and emits a live WS notification.
    pub(crate) async fn emit_structured_escalation(
        &self,
        ctx: &super::RunContext,
        reason: &str,
        summary: &str,
        recommended_action: Option<&str>,
    ) -> Result<String, crate::error::AppError> {
        let escalation_id = format!("esc-{}", uuid::Uuid::new_v4());
        let redacted_summary = self.state.security.secret_redactor.redact(summary);
        let agents_json = serde_json::json!([ctx.agent_id]).to_string();
        let evidence_json = serde_json::json!({
            "summary": redacted_summary,
            "recommended_action": recommended_action
        })
        .to_string();

        sqlx::query(
            "INSERT INTO oversight_escalations \
             (id, kind, mission_id, agent_id, agents_json, evidence_json, status) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'open')",
        )
        .bind(&escalation_id)
        .bind(reason)
        .bind(&ctx.mission_id)
        .bind(&ctx.agent_id)
        .bind(&agents_json)
        .bind(&evidence_json)
        .execute(&self.state.resources.pool)
        .await
        .map_err(crate::error::AppError::Sqlx)?;

        self.state.emit_event(serde_json::json!({
            "type": "oversight:escalation_created",
            "id": escalation_id,
            "mission_id": ctx.mission_id,
            "agent_id": ctx.agent_id,
            "reason": reason,
            "summary": redacted_summary,
            "recommended_action": recommended_action
        }));

        Ok(escalation_id)
    }

    /// Pauses a mission that reached 100% of its budget envelope, awaiting an Overlord
    /// `top_up_budget` (Admin) or `abort` resolution while keeping agent heartbeats alive
    /// every 15s and cleaning up cleanly via `EscalationDropGuard` on drop/cancel/timeout.
    pub(crate) async fn await_budget_envelope_escalation(
        &self,
        ctx: &super::RunContext,
        running_cost: f64,
        current_cap: f64,
    ) -> Result<Option<f64>, crate::error::AppError> {
        // Ephemeral chat/plan runs do not have durable mission_history FKs
        if !ctx.execution_mode.creates_mission() {
            return Ok(None);
        }

        let summary = format!(
            "Mission '{}' reached 100% of its budget envelope (${:.4} / ${:.2}). Approve an Admin top-up to resume or abort.",
            ctx.mission_id, running_cost, current_cap
        );
        let escalation_id = self
            .emit_structured_escalation(
                ctx,
                "budget_envelope",
                &summary,
                Some("Top up mission budget (Admin) to resume or abort cleanly."),
            )
            .await?;

        struct EscalationDropGuard {
            escalation_id: String,
            state: std::sync::Arc<crate::state::AppState>,
            completed: bool,
            drop_status: &'static str,
        }
        impl Drop for EscalationDropGuard {
            fn drop(&mut self) {
                if !self.completed {
                    let id = self.escalation_id.clone();
                    let state = self.state.clone();
                    let status = self.drop_status;
                    state.comms.escalation_resolvers.remove(&id);
                    tokio::spawn(async move {
                        let _ = sqlx::query(
                            "UPDATE oversight_escalations SET status = ?1 WHERE id = ?2 AND status = 'open'",
                        )
                        .bind(status)
                        .bind(&id)
                        .execute(&state.resources.pool)
                        .await;
                    });
                }
            }
        }

        let (tx, mut rx) = tokio::sync::oneshot::channel();
        self.state
            .comms
            .escalation_resolvers
            .insert(escalation_id.clone(), tx);

        let mut drop_guard = EscalationDropGuard {
            escalation_id: escalation_id.clone(),
            state: self.state.clone(),
            completed: false,
            drop_status: "cancelled",
        };

        self.update_status(
            &ctx.agent_id,
            &ctx.mission_id,
            "waiting_for_approval",
            Some("Paused at 100% budget cap — awaiting Overlord top-up"),
        );

        let timeout_secs = std::env::var("OVERSIGHT_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(300);
        let deadline = tokio::time::sleep(std::time::Duration::from_secs(timeout_secs));
        tokio::pin!(deadline);
        let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(15));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let outcome = loop {
            tokio::select! {
                res = &mut rx => {
                    drop_guard.completed = true;
                    self.state.comms.escalation_resolvers.remove(&escalation_id);
                    match res {
                        Ok(resolution) if resolution.action == "top_up_budget" => {
                            let new_cap = resolution
                                .new_budget_usd
                                .unwrap_or(current_cap);
                            if new_cap > running_cost {
                                ctx.budget_limit_micro_usd.store(
                                    (new_cap * 1_000_000.0).round() as u64,
                                    std::sync::atomic::Ordering::SeqCst,
                                );
                                break Ok(Some(new_cap));
                            }
                            break Ok(None);
                        }
                        _ => break Ok(None),
                    }
                }
                _ = ctx.cancel_handle.cancelled() => {
                    break Ok(None);
                }
                _ = &mut deadline => {
                    drop_guard.drop_status = "timeout";
                    tracing::warn!(
                        "⏱️ [BudgetEnvelope] Escalation '{}' timed out after {}s; halting mission '{}'",
                        escalation_id,
                        timeout_secs,
                        ctx.mission_id
                    );
                    break Ok(None);
                }
                _ = heartbeat.tick() => {
                    self.record_heartbeat(&ctx.agent_id).await;
                }
            }
        };

        outcome
    }
}

// Metadata: [oversight]
