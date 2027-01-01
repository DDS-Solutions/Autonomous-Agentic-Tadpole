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

    /// Handles `archive_to_global_vault`: persists a mission nugget to the durable local
    /// institutional memory store (and optional LanceDB vector vault when enabled).
    pub(crate) async fn handle_archive_to_global_vault(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let topic = fc
            .args
            .get("topic")
            .or_else(|| fc.args.get("summary"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("General");
        let content = fc
            .args
            .get("content")
            .or_else(|| fc.args.get("finding"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if content.trim().is_empty() {
            return Err(ToolExecutionError::Validation(
                "archive_to_global_vault requires non-empty 'content'".to_string(),
            ));
        }

        tracing::info!(
            "🏛️ [Global Vault] Agent {} archiving nugget on {}.",
            ctx.agent_id,
            topic
        );

        let record_id = crate::services::rag_fusion::persist_local_institutional_memory(
            &self.state.resources.pool,
            &ctx.agent_id,
            &ctx.mission_id,
            topic,
            content,
        )
        .await?;

        #[allow(unused_mut)]
        let mut vector_indexed = false;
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
            if !api_key.is_empty() {
                let http_client = self.state.resources.http_client.clone();
                let global_vault_path =
                    self.state.base_dir.join("data/intelligence/global_vault.lance");

                if let Ok(vec) =
                    crate::agent::memory::get_gemini_embedding(&http_client, &api_key, content)
                        .await
                {
                    if let Ok(vault) = crate::agent::memory::VectorMemory::connect(
                        &global_vault_path.to_string_lossy(),
                        "global",
                    )
                    .await
                    {
                        let nugget_text = format!("[Topic: {}] {}", topic, content);
                        if vault
                            .add_memory(&record_id, &nugget_text, &ctx.mission_id, vec)
                            .await
                            .is_ok()
                        {
                            vector_indexed = true;
                        }
                    }
                }
            }
        }

        self.broadcast_agent(
            ctx,
            &format!("🏛️ Global Vault: nugget archived on {}", topic),
            "success",
        );
        let backend = if vector_indexed {
            "durable local institutional memory + vector vault"
        } else {
            "durable local institutional memory (SQLite + Hybrid RAG)"
        };
        Ok(format!(
            "(GLOBAL ARCHIVE SUCCESS): Nugget on '{}' persisted to {} (id: {}).",
            topic, backend, record_id
        ))
    }

    /// Handles `search_global_vault`: performs hybrid retrieval across durable local
    /// institutional memory, BM25 docs/directives, TrustGraph, and optional LanceDB vectors.
    pub(crate) async fn handle_search_global_vault(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
    ) -> Result<String, ToolExecutionError> {
        let query = fc.args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        tracing::info!(
            "🏛️ [Global Vault] Agent {} searching global vault for: {}",
            ctx.agent_id,
            query
        );

        let mut entries: Vec<String> = Vec::new();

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
            if !api_key.is_empty() {
                let http_client = self.state.resources.http_client.clone();
                let global_vault_path =
                    self.state.base_dir.join("data/intelligence/global_vault.lance");

                if let Ok(vec) =
                    crate::agent::memory::get_gemini_embedding(&http_client, &api_key, query).await
                {
                    if let Ok(vault) = crate::agent::memory::VectorMemory::connect(
                        &global_vault_path.to_string_lossy(),
                        "global",
                    )
                    .await
                    {
                        if let Ok(results) = vault.search_knowledge(vec, 5).await {
                            for item in results {
                                entries.push(format!("[vector] {}", item));
                            }
                        }
                    }
                }
            }
        }

        let local_hits = crate::services::rag_fusion::query_hybrid_local_memory(
            &self.state.resources.pool,
            &self.state.base_dir,
            query,
            None,
            5,
        )
        .await;
        for hit in local_hits {
            if matches!(
                crate::agent::sanitizer::Sanitizer::scan(&hit.content),
                crate::agent::sanitizer::SanitizationResult::Alert(_)
            ) {
                continue;
            }
            let src = hit.sources.join("+");
            let loc = hit
                .relative_path
                .as_deref()
                .map(|p| format!(" ({})", p))
                .unwrap_or_default();
            entries.push(format!("[{}]{} {}: {}", src, loc, hit.title, hit.content));
        }

        if entries.is_empty() {
            Ok(format!(
                "(GLOBAL SEARCH): No relevant intelligence found for '{}'.",
                query
            ))
        } else {
            entries.truncate(8);
            Ok(format!(
                "(GLOBAL INTELLIGENCE RETRIEVED for '{}'):\n\n{}",
                query,
                entries.join("\n\n-----\n\n")
            ))
        }
    }
}

// Metadata: [mission_tools_peer_vault]
