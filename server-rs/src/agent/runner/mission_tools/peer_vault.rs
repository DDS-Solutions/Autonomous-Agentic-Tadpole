//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Mission Tool Peer Audit & Global Vault**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `mission_tools_peer_vault`.
//! - **Telemetry Link**: Search `[mission_tools_peer_vault]` in tracing logs.

use super::super::{AgentRunner, RunContext};
use crate::agent::runner::tools::error::ToolExecutionError;
use crate::error::AppError;

impl AgentRunner {
    /// Handles `request_peer_audit`: submits content for review.
    pub(crate) async fn handle_request_peer_audit(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let reviewer_id = fc
            .args
            .get("reviewer_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::BadRequest("Missing reviewer_id".to_string()))?;
        let content = fc
            .args
            .get("content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::BadRequest("Missing content".to_string()))?;
        let criteria = fc.args.get("criteria").and_then(|v| v.as_str());

        tracing::info!(
            "⚖️ [Swarm] Agent {} requested audit from {}.",
            ctx.agent_id,
            reviewer_id
        );
        
        self.broadcast_agent(
            ctx,
            &format!("⚖️ Requesting audit from {}...", reviewer_id),
            "info",
        );

        let id = super::super::swarm_persistence::save_review_request(
            &self.state.resources.pool,
            ctx,
            reviewer_id,
            content,
            criteria,
        )
        .await?;

        Ok(format!("Audit request [{}] sent to {}. Check back later for feedback.", id, reviewer_id))
    }

    /// Handles `submit_peer_review`: provides feedback on a request.
    pub(crate) async fn handle_submit_peer_review(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let request_id = fc
            .args
            .get("request_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::BadRequest("Missing request_id".to_string()))?;
        let feedback = fc
            .args
            .get("feedback")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::BadRequest("Missing feedback".to_string()))?;
        let status = fc
            .args
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("approved");

        tracing::info!(
            "✅ [Swarm] Agent {} submitting peer review for {}.",
            ctx.agent_id,
            request_id
        );
        
        self.broadcast_agent(
            ctx,
            &format!("✅ Submitting peer review for {}...", request_id),
            "success",
        );

        super::super::swarm_persistence::submit_review(
            &self.state.resources.pool,
            request_id,
            feedback,
            status,
        )
        .await?;

        Ok(format!("Peer review for [{}] submitted. Feedback: {}", request_id, feedback))
    }

    /// Handles `archive_to_global_vault`: persists a mission nugget to the global swarm vault.
    pub(crate) async fn handle_archive_to_global_vault(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let topic = fc.args.get("topic").and_then(|v| v.as_str()).unwrap_or("General");
        tracing::info!("🏛️ [Global Vault] Agent {} archiving nugget on {}.", ctx.agent_id, topic);
        #[cfg(feature = "vector-memory")]
        {
            let content = fc.args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let api_key = ctx.model_config.api_key.clone().unwrap_or_else(|| {
                self.state.registry.providers.get(&ctx.model_config.provider.to_string())
                    .and_then(|p| p.api_key.clone())
                    .unwrap_or_default()
            });
            let http_client = self.state.resources.http_client.clone();
            let global_vault_path = self.state.base_dir.join("data/intelligence/global_vault.lance");

            if let Ok(vec) = crate::agent::memory::get_gemini_embedding(&http_client, &api_key, content).await {
                if let Ok(vault) = crate::agent::memory::VectorMemory::connect(&global_vault_path.to_string_lossy(), "global").await {
                    let nugget_id = uuid::Uuid::new_v4().to_string();
                    let nugget_text = format!("[Topic: {}] {}", topic, content);
                    if let Ok(_) = vault.add_memory(&nugget_id, &nugget_text, &ctx.mission_id, vec).await {
                        self.broadcast_agent(ctx, &format!("🏛️ Global Vault: nugget archived on {}", topic), "success");
                        return Ok(format!("(GLOBAL ARCHIVE SUCCESS): Nugget on '{}' added to the swarm intelligence vault.", topic));
                    }
                }
            }
        }

        Ok("(GLOBAL ARCHIVE FAILED): Ensure vector-memory is enabled and API keys are valid.".to_string())
    }

    /// Handles `search_global_vault`: performs a semantic search across all mission histories.
    pub(crate) async fn handle_search_global_vault(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let query = fc.args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        tracing::info!("🏛️ [Global Vault] Agent {} searching global vault for: {}", ctx.agent_id, query);

        #[cfg(feature = "vector-memory")]
        {
            let api_key = ctx.model_config.api_key.clone().unwrap_or_else(|| {
                self.state.registry.providers.get(&ctx.model_config.provider.to_string())
                    .and_then(|p| p.api_key.clone())
                    .unwrap_or_default()
            });
            let http_client = self.state.resources.http_client.clone();
            let global_vault_path = self.state.base_dir.join("data/intelligence/global_vault.lance");

            if let Ok(vec) = crate::agent::memory::get_gemini_embedding(&http_client, &api_key, query).await {
                if let Ok(vault) = crate::agent::memory::VectorMemory::connect(&global_vault_path.to_string_lossy(), "global").await {
                    if let Ok(results) = vault.search_knowledge(vec, 5).await {
                        if results.is_empty() {
                            return Ok(format!("(GLOBAL SEARCH): No relevant intelligence found for '{}'.", query));
                        } else {
                            return Ok(format!("(GLOBAL INTELLIGENCE RETRIEVED for '{}'):\n\n{}", query, results.join("\n\n----- \n\n")));
                        }
                    }
                }
            }
        }

        Ok("(GLOBAL SEARCH FAILED): Ensure vector-memory is enabled and API keys are valid.".to_string())
    }
}

// Metadata: [mission_tools_peer_vault]
