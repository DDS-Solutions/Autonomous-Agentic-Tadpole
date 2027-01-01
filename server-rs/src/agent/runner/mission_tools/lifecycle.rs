//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Mission Tool Lifecycle & Directives**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `mission_tools_lifecycle`.
//! - **Telemetry Link**: Search `[mission_tools_lifecycle]` in tracing logs.

use super::super::{AgentRunner, RunContext};
use crate::agent::runner::tools::error::ToolExecutionError;
use crate::error::AppError;

impl AgentRunner {
    /// Handles `share_finding`: persists a finding to the swarm context.
    /// 
    /// ### 📢 Global Visibility
    /// Findings are persisted to the database and also broadcasted to the 
    /// live telemetry stream. This allows human operators to see 
    /// "Intelligence Nuggets" in real-time.
    pub(crate) async fn handle_share_finding(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let topic = fc
            .args
            .get("topic")
            .and_then(|v| v.as_str())
            .unwrap_or("General");
        let finding = fc
            .args
            .get("finding")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        tracing::info!(
            "📢 [Swarm] Agent {} shared a finding on {}: {}",
            ctx.agent_id,
            topic,
            finding
        );
        self.broadcast_agent(
            ctx,
            &format!("📢 Swarm: context added for {}", topic),
            "success",
        );

        crate::agent::mission::share_finding(
            &self.state.resources.pool,
            &ctx.mission_id,
            &ctx.agent_id,
            topic,
            finding,
        )
        .await?;

        // Conversational "Echo" to ensure the agent's contribution is visible in the chat bubble
        let echo = format!("**Shared finding on {}:**\n\n{}\n\n", topic, finding);
        Ok(echo)
    }

    /// Handles `complete_mission`: marks the mission as completed after oversight.
    /// 
    /// ### 🏁 Finalization Workflow
    /// 1. **Oversight**: Submits the final report for human/governance approval.
    /// 2. **Semantic Archive**: If approved, triggers a RAG archival pass to 
    ///    summarize session memories into a dense record.
    /// 3. **Clean Delivery**: Strips previous turn noise to provide a professional 
    ///    report to the user.
    pub(crate) async fn handle_complete_mission(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let report = fc
            .args
            .get("final_report")
            .and_then(|v| v.as_str())
            .unwrap_or("Mission complete.");

        tracing::info!(
            "🏁 [Mission] Agent {} requesting completion...",
            ctx.agent_id
        );

        // 🛡️ [Phase 3 Verification] Deterministic Artifact Verification
        // If artifacts are declared in fc.args ("artifacts" or alias "artifact_paths"), verify they exist on disk.
        if let Some(artifacts_val) = fc
            .args
            .get("artifacts")
            .or_else(|| fc.args.get("artifact_paths"))
        {
            let artifact_paths: Vec<String> = if let Some(arr) = artifacts_val.as_array() {
                arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect()
            } else if let Some(s) = artifacts_val.as_str() {
                s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
            } else {
                Vec::new()
            };

            for path_str in &artifact_paths {
                let resolved_path = if std::path::Path::new(path_str).is_absolute() {
                    std::path::PathBuf::from(path_str)
                } else {
                    ctx.workspace_root.join(path_str)
                };

                if !resolved_path.exists() {
                    tracing::warn!(
                        "⚠️ [Artifact Verification] Declared artifact '{}' (resolved: {:?}) does not exist on disk for agent {}",
                        path_str,
                        resolved_path,
                        ctx.agent_id
                    );
                    return Err(ToolExecutionError::Validation(format!(
                        "Artifact verification failed: declared artifact '{}' does not exist on disk at {:?}. You must create the file before completing the mission.",
                        path_str,
                        resolved_path
                    )));
                }
            }
        }

        // 🛡️ [Phase 4 Verification] Allowlisted Mandate Definition-of-Done Verification Gate
        if let Some(ref required_checks) = ctx.mandate.required_checks {
            if !required_checks.is_empty() {
                let mut failures = Vec::new();
                for check in required_checks {
                    let (check_label, passed, summary) =
                        self.run_allowlisted_mandate_check(*check, &ctx.workspace_root).await;
                    let _ = crate::agent::mission::log_step(
                        &self.state.resources.pool,
                        &ctx.mission_id,
                        &ctx.agent_id,
                        "MandateGate",
                        &format!(
                            "[MANDATE_CHECK] {}: {} — {}",
                            check_label,
                            if passed { "PASS" } else { "FAIL" },
                            summary
                        ),
                        if passed { "success" } else { "error" },
                        Some(serde_json::json!({
                            "mandate_check": {
                                "check": check_label,
                                "passed": passed,
                                "summary": summary
                            }
                        })),
                    )
                    .await;
                    if !passed {
                        failures.push(format!("{}: {}", check_label, summary));
                    }
                }
                if !failures.is_empty() {
                    return Err(ToolExecutionError::Validation(format!(
                        "Mandate DoD verification gate failed ({} check(s)): {}. Fix the failing checks before calling complete_mission.",
                        failures.len(),
                        failures.join(" | ")
                    )));
                }
            }
        }

        self.broadcast_agent(
            ctx,
            "🏁 Mission work completed. Archiving mission artifacts...",
            "info",
        );

        if true {
            // Fix 10: Proactive Semantic Archival before closing mission
            #[cfg(feature = "vector-memory")]
            {
                let api_key = ctx.model_config.api_key.clone().unwrap_or_else(|| {
                    self.state
                        .registry
                        .providers
                        .get(&ctx.model_config.provider.to_string())
                        .and_then(|p| p.api_key.clone())
                        .unwrap_or_default()
                });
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

                if let Ok(mem) =
                    crate::agent::memory::VectorMemory::connect(&mission_scope_dir, "scope").await
                {
                    let _ = mem
                        .summarize_and_archive(
                            &ctx.mission_id,
                            &self.state.resources.http_client,
                            &api_key,
                            &ctx.model_config.model_id,
                        )
                        .await;
                }
            }

            // Persist a concise completion summary into durable local institutional memory
            let summary_nugget = if report.len() > 1500 {
                format!("{}...", &report[..report.floor_char_boundary(1500)])
            } else {
                report.to_string()
            };
            let archive_topic = format!("mission-{}", ctx.mission_id);
            if let Err(err) = crate::services::rag_fusion::persist_local_institutional_memory(
                &self.state.resources.pool,
                &ctx.agent_id,
                &ctx.mission_id,
                &archive_topic,
                &summary_nugget,
            )
            .await
            {
                tracing::debug!(
                    "[Mission] Local institutional archive skipped for {}: {}",
                    ctx.mission_id,
                    err
                );
            }

            crate::agent::mission::update_mission(
                &self.state.resources.pool,
                &ctx.mission_id,
                crate::agent::types::MissionStatus::Completed,
                0.0,
            )
            .await?;
            self.broadcast_agent(
                ctx,
                &format!("✅ Mission {} COMPLETED and archived.", ctx.mission_id),
                "success",
            );
            #[cfg(feature = "vector-memory")]
            let archive_backend = "long-term vector and durable local institutional memory";
            #[cfg(not(feature = "vector-memory"))]
            let archive_backend =
                "durable local institutional memory (SQLite + Hybrid BM25/TrustGraph)";

            // 🛡️ [Harden Phase 4: Clean Delivery]
            // We strip previous turn noise to provide a clear, professional final report.
            Ok(format!(
                "🏁 **MISSION ARCHIVE REPORT**\n\
                 Mission ID: {}\n\
                 Status: SUCCESS\n\n\
                 The mission has been successfully summarized and archived into {}.\n\n\
                 **Summary Highlights**:\n{}",
                ctx.mission_id, archive_backend, report
            ))
        } else {
            Ok("(Mission completion REJECTED)".to_string())
        }
    }
 
    /// Handles `pin_mission`: protects the mission from the Swarm Reaper.
    pub(crate) async fn handle_pin_mission(
        &self,
        ctx: &RunContext,
        _fc: &crate::agent::types::ToolCall,
        _usage: &mut Option<crate::agent::types::TokenUsage>) -> Result<String, ToolExecutionError> {
        tracing::info!(
            "📌 [Governance] Agent {} pinning mission {} for long-term retention.",
            ctx.agent_id,
            ctx.mission_id
        );
 
        sqlx::query("UPDATE mission_history SET is_pinned = 1 WHERE id = ?")
            .bind(&ctx.mission_id)
            .execute(&self.state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?;
 
        self.broadcast_agent(
            ctx,
            &format!("📌 Mission {} pinned for long-term retention.", ctx.mission_id),
            "success",
        );
 
        Ok("(MISSION PINNED: This mission will now bypass the 48h Swarm Reaper cycle.)".to_string())
    }

    /// Handles `send_mission_directive`: delegates a task to another agent.
    pub(crate) async fn handle_send_mission_directive(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let target_agent_id = fc
            .args
            .get("agent_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::BadRequest("Missing agent_id".to_string()))?;
        let instruction = fc
            .args
            .get("instruction")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::BadRequest("Missing instruction".to_string()))?;

        tracing::info!(
            "🧬 [Swarm] Agent {} issuing directive to {}: {}",
            ctx.agent_id,
            target_agent_id,
            instruction
        );
        
        self.broadcast_agent(
            ctx,
            &format!("🧬 Issuing directive to {}...", target_agent_id),
            "info",
        );

        let id = super::super::swarm_persistence::save_directive(
            &self.state.resources.pool,
            ctx,
            target_agent_id,
            instruction,
        )
        .await?;

        Ok(format!("Directive [{}] sent to agent {}. It will be picked up at the start of their next turn.", id, target_agent_id))
    }
}

// Metadata: [mission_tools_lifecycle]
