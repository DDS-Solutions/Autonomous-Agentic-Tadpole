//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Run Context**: The source of truth for an active mission. Resolves agent
//! identities, model configs, tool registries, and workspace sandboxes.
//! Implements **Hybrid RAG (Vector + Keyword)** injection and
//! **Context Summarization** (4k token threshold) to optimize prompt windows.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[context]` in tracing logs.
//! - **Failure Path**: Agent/Model/Provider lookup failure, invalid workspace ID,
//!   summarization error, or RAG connection timeout.
//! - **Trace Scope**: `server-rs::agent::runner::context`
//!

use crate::agent::context_manager::ContextManager;
use crate::agent::types::{EngineAgent, ModelConfig, ModelEntry, TaskPayload};
use crate::error::AppError;
use uuid::Uuid;

use super::{AgentRunner, RunContext};

impl AgentRunner {
    // ─────────────────────────────────────────────────────────
    //  CONTEXT RESOLUTION
    // ─────────────────────────────────────────────────────────

    /// Resolves the full agent context from registries, applying payload overrides.
    pub(crate) async fn resolve_agent_context(
        &self,
        agent_id: &str,
        payload: &TaskPayload,
        mission_id: &str,
        depth: u32,
        lineage: &[String],
    ) -> Result<RunContext, AppError> {
        // Never retain a DashMap shard lock across database awaits: another
        // mission can own a connection while waiting to publish to this shard.
        let agent = self.state.registry.agents.get(agent_id)
            .ok_or_else(|| AppError::NotFound(format!("Agent {} not found", agent_id)))?.clone();
        let a = &agent;

        // 1. Resolve Target Model ID
        let target_model_id = payload.model_id.as_ref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| match a.models.active_model_slot {
                Some(2) => a.models.model_2.as_ref().filter(|s| !s.trim().is_empty()),
                Some(3) => a.models.model_3.as_ref().filter(|s| !s.trim().is_empty()),
                _ => a.models.model_id.as_ref().filter(|s| !s.trim().is_empty()),
            })
            .or_else(|| Some(&a.models.model.model_id).filter(|s| !s.trim().is_empty()))
            .cloned()
            .unwrap_or_else(|| "gemma4:e4b".to_string());

        // 2. Resolve Base Configuration
        let slot_cfg = match a.models.active_model_slot {
            Some(2) => a.models.model_config2.as_ref().unwrap_or(&a.models.model),
            Some(3) => a.models.model_config3.as_ref().unwrap_or(&a.models.model),
            _ => &a.models.model,
        };
        let mut resolved_config = self.resolve_base_config(a, &target_model_id, slot_cfg)?;

        // 3. Apply Payload Overrides
        self.merge_payload_overrides(&mut resolved_config, payload);

        // 3b. Opt-in CascadeRouter Turn Selection (Decision 1: respects PRIVACY_MODE & explicit model_id pins)
        let is_privacy = self.state.governance.privacy_mode.load(std::sync::atomic::Ordering::Relaxed);
        let has_explicit_model_pin = payload
            .model_id
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let cascade_routing_enabled =
            payload.cascade_routing.unwrap_or(a.runner_policy.cascade_routing)
                && !is_privacy
                && !has_explicit_model_pin;

        if cascade_routing_enabled {
            let mut policy = crate::agent::cascade_router::CascadePolicy {
                tier1_provider: resolved_config.provider.to_string().to_lowercase(),
                tier1_model: resolved_config.model_id.clone(),
                ..Default::default()
            };
            if let Some(m2) = a.models.model_2.as_ref().filter(|s| !s.trim().is_empty()) {
                policy.tier2_model = m2.clone();
                if let Some(ref cfg2) = a.models.model_config2 {
                    policy.tier2_provider = cfg2.provider.to_string().to_lowercase();
                } else {
                    policy.tier2_provider = policy.tier1_provider.clone();
                }
            }
            let router = crate::agent::cascade_router::CascadeRouter::new(policy);
            let token_est = crate::agent::runner::synthesis::budget::count_tokens_fast(&payload.message);
            let decision = router.route_turn_semantic(&payload.message, token_est, false, false, None);
            if let Ok(re_routed) = self.resolve_base_config(a, &decision.model, slot_cfg) {
                resolved_config = re_routed;
                self.merge_payload_overrides(&mut resolved_config, payload);
            } else {
                resolved_config.model_id = decision.model;
            }
        }

        // 4. Resolve Workspace Root (optionally isolated inside a Git Worktree Sandbox)
        let mut workspace_root = self.resolve_workspace_paths(payload.cluster_id.as_deref())?;
        let mut worktree_sandbox: Option<crate::adapter::worktree::WorktreeSandbox> = None;

        // 5. Capability Merging & Security Gates
        let mut skills = resolved_config.skills.clone().unwrap_or_else(|| a.capabilities.skills.clone());
        let mut workflows = resolved_config.workflows.clone().unwrap_or_else(|| a.capabilities.workflows.clone());

        // --- 🧠 Predictive Intelligence Filter (Double-Gated) ---
        if let Some(enabled) = &payload.enabled_skills {
            if !enabled.is_empty() {
                tracing::info!("🧠 [Context] Enforcing predictive tool filter: {:?}", enabled);
                skills.retain(|s| enabled.contains(s));
                workflows.retain(|w| enabled.contains(w));
                
                // Ensure critical tools are NEVER filtered out (Failsafe)
                let failsafe = ["complete_mission", "issue_alpha_directive"];
                for tool in failsafe {
                    if a.capabilities.skills.contains(&tool.to_string()) && !skills.contains(&tool.to_string()) {
                        skills.push(tool.to_string());
                    }
                }
            }
        }

        let mut mandate = payload.resolved_mandate();
        let execution_plane = if payload.mandate.is_some() || payload.execution_plane.is_some() {
            mandate.execution_plane
        } else if a.identity.department.eq_ignore_ascii_case("smb")
            || a.identity.department.eq_ignore_ascii_case("business")
            || a.identity.department.eq_ignore_ascii_case("digital-twin")
            || payload.department.as_deref().map(|d| d.eq_ignore_ascii_case("smb") || d.eq_ignore_ascii_case("business") || d.eq_ignore_ascii_case("digital-twin")).unwrap_or(false)
            || a.identity.role.contains("Twin")
        {
            crate::agent::types::ExecutionPlane::SmbDigitalTwin
        } else {
            crate::agent::types::ExecutionPlane::EngineMaintenance
        };
        mandate.execution_plane = execution_plane;
        let accept_mode = mandate.accept_mode;

        if let Some(ref allowed) = mandate.allowed_tools {
            if !allowed.is_empty() {
                skills.retain(|s| {
                    allowed.contains(s)
                        || matches!(s.as_str(), "complete_mission" | "issue_alpha_directive" | "set_confidence")
                });
            }
        }

        let execution_mode = payload.resolved_execution_mode();
        let safe_mode = execution_mode.is_safe_mode() || payload.safe_mode.unwrap_or(false);
        if !execution_mode.allows_tools() {
            skills.clear();
            workflows.clear();
        } else {
            self.apply_security_gates(
                safe_mode || accept_mode == crate::agent::types::AcceptMode::Observe,
                &mut skills,
                &mut workflows,
            );
        }

        // Phase 3: Isolated Git Worktree binding (FR-11 enforced)
        let mut in_isolated_worktree = false;
        if payload.isolated_worktree == Some(true) {
            if safe_mode
                || accept_mode == crate::agent::types::AcceptMode::Observe
                || execution_plane == crate::agent::types::ExecutionPlane::SmbDigitalTwin
            {
                return Err(AppError::Forbidden(
                    "Isolated Git worktrees are prohibited in safe/observe mode and SMB Digital Twin plane (FR-11)".to_string(),
                ));
            }
            let repo_root = self.state.base_dir.clone();
            let wt_task_id = mission_id.to_string();
            let git_bin = self.state.resources.git_path.clone();
            let sandbox = tokio::task::spawn_blocking(move || {
                crate::adapter::worktree::WorktreeSandbox::create_with_git(
                    &repo_root,
                    &wt_task_id,
                    git_bin,
                )
            })
            .await
            .map_err(|e| {
                AppError::InternalServerError(format!("Worktree setup worker panicked: {}", e))
            })??;
            workspace_root = sandbox.worktree_path.clone();
            worktree_sandbox = Some(sandbox);
            in_isolated_worktree = true;
        } else if depth > 0 {
            // Sub-agent inheritance: if spawned under an active parent mission that owns an
            // isolated Git worktree (or shared workspace root), bind the child's workspace_root
            // directly to the parent's path while leaving ownership of worktree commit/cleanup
            // with the parent (`worktree_sandbox` stays `None` on the child).
            if let Some(root_id) = payload.root_mission_id.as_deref() {
                if let Some(parent_ctx) = self.state.comms.mission_contexts.get(root_id) {
                    if parent_ctx.worktree_sandbox.is_some() || parent_ctx.workspace_root.exists() {
                        workspace_root = parent_ctx.workspace_root.clone();
                        in_isolated_worktree = parent_ctx.worktree_sandbox.is_some()
                            || parent_ctx.in_isolated_worktree;
                        tracing::info!(
                            "🌿 [Swarm] Sub-agent '{}' inheriting parent mission '{}' workspace root: {} (isolated_worktree={})",
                            agent_id,
                            root_id,
                            workspace_root.display(),
                            in_isolated_worktree
                        );
                    }
                }
            }
        }
        let fs_adapter = crate::adapter::filesystem::FilesystemAdapter::new(workspace_root.clone());

        // 6. Mission Financials
        let (budget_usd, current_cost_usd) = if execution_mode.creates_mission()
            && mission_id != "system-internal"
            && !mission_id.is_empty()
        {
            match crate::agent::mission::get_mission_by_id(&self.state.resources.pool, mission_id).await {
                Ok(Some(m)) => (m.budget_usd, m.cost_usd),
                _ => (payload.budget_usd.unwrap_or(0.0), 0.0),
            }
        } else {
            (payload.budget_usd.unwrap_or(0.0), 0.0)
        };

        Ok(RunContext {
            accounting: self.state.comms.mission_contexts.get(mission_id)
                .map(|ctx| ctx.accounting.clone()).unwrap_or_default(),
            agent_id: agent_id.to_string(),
            name: a.identity.name.clone(),
            role: a.identity.role.clone(),
            department: a.identity.department.clone(),
            description: a.identity.description.clone(),
            model_config: resolved_config.clone(),
            skills,
            workflows,
            mission_id: mission_id.to_string(),
            user_id: payload.user_id.clone(),
            depth,
            lineage: lineage.to_vec(),
            provider_name: resolved_config.provider.to_string().to_lowercase(),
            workspace_root,
            fs_adapter,
            safe_mode,
            execution_mode,
            analysis: payload.analysis.unwrap_or(false),
            traceparent: payload.traceparent.clone(),
            trace_id: payload.traceparent.clone().unwrap_or_else(|| Uuid::new_v4().to_string()),
            last_accessed_files: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            recent_findings: payload.recent_findings.clone(),
            working_memory: a.state.working_memory.clone(),
            summarized_history: None,
            structured_output: false,
            backlog: None,
            primary_goal: payload.primary_goal.clone().or_else(|| Some(payload.message.clone())),
            budget_usd,
            budget_limit_usd: 10.0,
            current_cost_usd,
            reasoning_depth: resolved_config.reasoning_depth.unwrap_or(1),
            act_threshold: resolved_config.act_threshold.unwrap_or(0.9),
            max_turns: resolved_config.max_turns.unwrap_or(20),
            authority_level: crate::agent::types::RoleAuthorityLevel::from_role(&a.identity.role),
            resource_weights: crate::utils::data_weighting::DataWeighting::default_weights(),
            security_policy: serde_json::json!({
                "allowed_imports": ["os", "sys", "json", "requests"],
                "network_access": !safe_mode,
                "fs_sandbox": true
            }),
            execution_plane,
            accept_mode,
            mandate,
            active_node_id: {
                let node_id = if mission_id != "system-internal" && !mission_id.is_empty() {
                    match crate::agent::mission::get_mission_by_id(&self.state.resources.pool, mission_id).await {
                        Ok(Some(m)) => m.active_node_id,
                        _ => None,
                    }
                } else {
                    None
                };
                std::sync::Arc::new(parking_lot::Mutex::new(node_id))
            },
            conflict: self.state.security.conflict.clone(),
            metrics: std::sync::Arc::new(crate::agent::runner::execution_metrics::ExecutionMetrics::new()),
            root_mission_id: payload
                .root_mission_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| mission_id.to_string()),
            cascade_routing: cascade_routing_enabled,
            cancel_handle: {
                let root_id = payload
                    .root_mission_id
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(mission_id);
                if let Some(parent_handle) = self.state.comms.mission_handles.get(root_id) {
                    parent_handle.child(mission_id)
                } else {
                    crate::agent::swarm_orchestrator::MissionHandle::new(mission_id)
                }
            },
            worktree_sandbox,
            in_isolated_worktree,
            budget_limit_micro_usd: {
                let initial_cap = if budget_usd > 0.0 { budget_usd } else { 10.0 };
                std::sync::Arc::new(std::sync::atomic::AtomicU64::new(
                    (initial_cap.max(0.0) * 1_000_000.0).round() as u64,
                ))
            },
            seed_history: None,
        })
    }

    /// Prepares the runtime context, including remote memory (RAG) synchronization.
    pub(crate) async fn prepare_run_context(
        &self,
        agent_id: &str,
        payload: &TaskPayload,
        mission_id: &str,
        depth: u32,
        lineage: &[String],
    ) -> Result<RunContext, AppError> {
        let mut ctx = self.resolve_agent_context(agent_id, payload, mission_id, depth, lineage).await?;
        if let Some(mut stored) = self.state.comms.mission_contexts.get_mut(mission_id) {
            *stored = ctx.clone();
        }

        ctx.structured_output = payload.structured_output.unwrap_or(false);
        ctx.backlog = None; // Reserved for global backlog injection

        // 1. Process Mission History & Summarization (4k Threshold — Swarm missions only)
        if ctx.execution_mode.creates_mission() {
            self.process_mission_summarization(&mut ctx, mission_id).await;
        }

        // 2. Synchronize Remote Memory (Hybrid RAG — skipped in lightweight Chat Mode)
        if ctx.execution_mode != crate::agent::types::ExecutionMode::Chat {
            self.synchronize_rag_memory(&ctx, &payload.message).await;
        }

        Ok(ctx)
    }
    // ─────────────────────────────────────────────────────────
    //  PRIVATE HELPERS
    // ─────────────────────────────────────────────────────────

    /// Resolves the base model configuration from registries or agent defaults.
    fn resolve_base_config(
        &self,
        a: &EngineAgent,
        target_model_id: &str,
        slot_cfg: &ModelConfig,
    ) -> Result<ModelConfig, AppError> {
        if let Some(model_entry) = self.state.registry.models.get(target_model_id) {
            self.construct_registry_config(a, &model_entry, slot_cfg)
        } else if let Some(found_entry) = self.state.registry.models.iter().find(|kv| {
            kv.value().name.to_lowercase() == target_model_id.to_lowercase()
        }) {
            self.construct_registry_config(a, found_entry.value(), slot_cfg)
        } else {
            // FALLBACK: Use agent's internal model config for the active slot
            let mut cfg = slot_cfg.clone();
            cfg.model_id = target_model_id.to_string();
            cfg.skills = Some(a.capabilities.skills.clone());
            cfg.workflows = Some(a.capabilities.workflows.clone());
            Ok(cfg)
        }
    }

    /// Helper to build a ModelConfig from registry entries.
    fn construct_registry_config(
        &self,
        a: &EngineAgent,
        m: &ModelEntry,
        slot_cfg: &ModelConfig,
    ) -> Result<ModelConfig, AppError> {
        let provider_config = self.state.registry.providers.get(&m.provider_id).ok_or_else(|| {
            AppError::NotFound(format!("Provider {} not found for model {}", m.provider_id, m.name))
        })?;

        let model_id = if provider_config.protocol == crate::agent::types::ModelProvider::Ollama {
            // For Ollama, we prefer names/tags over UUIDs if possible
            if Uuid::parse_str(&m.id).is_ok() { m.name.clone() } else { m.id.clone() }
        } else {
            m.id.clone()
        };

        let mut config = ModelConfig {
            provider: provider_config.protocol,
            model_id,
            api_key: provider_config.api_key.clone(),
            base_url: provider_config.base_url.clone(),
            system_prompt: if provider_config.supports_steering_vectors {
                Some("".to_string())
            } else {
                slot_cfg.system_prompt.clone()
            },
            temperature: slot_cfg.temperature,
            max_tokens: slot_cfg.max_tokens,
            external_id: provider_config.external_id.clone(),
            rpm: m.rpm,
            rpd: m.rpd,
            tpm: m.tpm,
            tpd: m.tpd,
            skills: Some(a.capabilities.skills.clone()),
            workflows: Some(a.capabilities.workflows.clone()),
            steering_vectors: if provider_config.supports_steering_vectors {
                Some(vec![format!("persona:{}", a.identity.role)])
            } else {
                None
            },
            reasoning_depth: slot_cfg.reasoning_depth,
            act_threshold: slot_cfg.act_threshold,
            max_turns: slot_cfg.max_turns,
            connector_configs: Some(a.connector_configs.clone()),
            extra_parameters: slot_cfg.extra_parameters.clone(),
            context_window: m.context_window,
            input_cost_per_m: m.input_cost_per_m,
            output_cost_per_m: m.output_cost_per_m,
            ..Default::default()
        };

        if let Some(default) = &provider_config.default_config {
            config = default.merge(&config);
        }

        Ok(config)
    }

    /// Merges task payload overrides into the resolved configuration.
    fn merge_payload_overrides(&self, config: &mut ModelConfig, payload: &TaskPayload) {
        if let Some(p) = payload.provider {
            // SEC-02: Resolve Provider ID to protocol if it exists in registry
            if let Some(provider_config) = self.state.registry.providers.get(&p.to_string()) {
                config.provider = provider_config.protocol;
                if payload.api_key.is_none() { config.api_key = provider_config.api_key.clone(); }
                if payload.base_url.is_none() { config.base_url = provider_config.base_url.clone(); }
                if payload.external_id.is_none() { config.external_id = provider_config.external_id.clone(); }
            } else {
                config.provider = p;
            }
        } else {
            // Fallback: Ensure secrets are pulled from backend registry if protocol matches
            let current_p = config.provider.to_string();
            if let Some(provider_config) = self.state.registry.providers.get(&current_p) {
                if config.api_key.is_none() { config.api_key = provider_config.api_key.clone(); }
                if config.base_url.is_none() { config.base_url = provider_config.base_url.clone(); }
                if config.external_id.is_none() { config.external_id = provider_config.external_id.clone(); }
            }
        }

        if let Some(key) = &payload.api_key {
            if !key.trim().is_empty() { config.api_key = Some(key.clone()); }
        }
        if let Some(url) = &payload.base_url {
            if !url.trim().is_empty() { config.base_url = Some(url.clone()); }
        }
        if let Some(eid) = &payload.external_id { config.external_id = Some(eid.clone()); }
        if let Some(m) = &payload.model_id {
            if !m.trim().is_empty() {
                config.model_id = m.clone();
            }
        }
        if config.model_id.trim().is_empty() {
            config.model_id = "gemma4:e4b".to_string();
        }

        if let Some(cw) = payload.context_window {
            config.context_window = Some(cw);
        }
        if let Some(ic) = payload.input_cost_per_m {
            config.input_cost_per_m = Some(ic);
        }
        if let Some(oc) = payload.output_cost_per_m {
            config.output_cost_per_m = Some(oc);
        }

        if let Some(entry) = self.state.registry.models.get(&config.model_id) {
            if config.context_window.is_none() {
                config.context_window = entry.context_window;
            }
            if config.input_cost_per_m.is_none() {
                config.input_cost_per_m = entry.input_cost_per_m;
            }
            if config.output_cost_per_m.is_none() {
                config.output_cost_per_m = entry.output_cost_per_m;
            }
        }
    }

    /// Resolves and sanitizes the workspace root path.
    fn resolve_workspace_paths(&self, cluster_id: Option<&str>) -> Result<std::path::PathBuf, AppError> {
        let workspace_id = cluster_id.unwrap_or("executive-core");
        let mut workspace_root = self.state.base_dir.join("data/workspaces");
        
        // SEC: Whitelist sanitization — adhere to typical filesystem limitations
        let sanitized_id: String = workspace_id
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .collect();

        if sanitized_id.is_empty() {
            return Err(AppError::BadRequest(format!("Invalid workspace ID: '{}'", workspace_id)));
        }
        workspace_root.push(sanitized_id);
        Ok(workspace_root)
    }

    /// Applies security restrictions to the tool list if safe_mode / Plan / Observe mode is active.
    /// Blocks all mutating, shell, network, and delegation skills while preserving read-only
    /// codebase inspection (`list_files`, `read_codebase_file`, `grep_search`, AST tools).
    fn apply_security_gates(&self, safe_mode: bool, skills: &mut Vec<String>, workflows: &mut Vec<String>) {
        if safe_mode {
            let blacklisted_skills = [
                "issue_alpha_directive",
                "spawn_subagent",
                "recruit_specialist",
                "recruit",
                "execute_bash",
                "execute_shell",
                "write_file",
                "patch_file",
                "delete_file",
                "append_file",
                "deploy",
                "fetch_url",
                "script_builder",
                "archive_to_vault",
                "archive_to_global_vault",
                "synthesize_micro_script",
                "refactor_synthesized_skill",
                "notify_discord",
            ];
            skills.retain(|s| !blacklisted_skills.contains(&s.as_str()));
            workflows.clear();
        }
    }

    /// Processes history summarization if the token count exceeds the threshold.
    async fn process_mission_summarization(&self, ctx: &mut RunContext, mission_id: &str) {
        const CONTEXT_LOG_LIMIT: i64 = 250;
        const TOKEN_SUMMARIZATION_THRESHOLD: usize = 4000;

        let logs = match crate::agent::mission::get_recent_mission_logs(&self.state.resources.pool, mission_id, CONTEXT_LOG_LIMIT).await {
            Ok(logs) => logs,
            Err(e) => {
                tracing::warn!("⚠️ [Runner] Failed to fetch mission logs for summarization: {}", e);
                return;
            }
        };

        let history_text: String = logs
            .iter()
            .filter(|l| l.severity != "debug")
            .map(|l| format!("[{}]: {}", l.source, l.text))
            .collect::<Vec<_>>()
            .join("\n");

        if ContextManager::calculate_tokens(&history_text) > TOKEN_SUMMARIZATION_THRESHOLD {
            tracing::info!("💡 [Runner] Mission history exceeds 4k tokens for {}. Summarizing...", mission_id);
            
            // SSCP Integration: Flash raw history to SSD Cold Tier before summarization
            let arbiter = self.state.resources.continuity_arbiter.clone();
            let agent_id = ctx.agent_id.clone();
            let mission_id_str = mission_id.to_string();
            let history_clone = history_text.clone();
            
            tokio::spawn(async move {
                let blocks = crate::agent::continuity::partition_context(&agent_id, &mission_id_str, &history_clone);
                for block in &blocks {
                    let _ = arbiter.ssd.flush_block(block).await;
                }
                tracing::debug!("❄️ [SSCP] Flushed {} context blocks to SSD for agent {}", blocks.len(), agent_id);
            });

            match ContextManager::summarize_history(self, ctx, &history_text).await {
                Ok(summary) => {
                    ctx.summarized_history = Some(summary);
                    ctx.metrics.record_summarization();
                    tracing::info!("✅ [Runner] Context summarized for {}.", mission_id);
                }
                Err(e) => {
                    // SEC-FAILSAFE: Summarization failure should not block the mission.
                    // We log a warning and continue, accepting potential token cutoff.
                    tracing::warn!("⚠️ [Runner] Context summarization failed (continuing with raw history): {}", e);
                    ctx.summarized_history = Some(history_text);
                }
            }
        } else {
            // INFRA-FIX: Always provide history even if not summarized to avoid "No history summarized yet" error in prompts.
            if !history_text.is_empty() {
                ctx.summarized_history = Some(history_text);
            }
        }
    }

    /// Synchronizes remote memory via hybrid search and reranking.
    #[allow(unused_variables)]
    async fn synchronize_rag_memory(&self, ctx: &RunContext, initial_prompt: &str) {
        #[cfg(feature = "vector-memory")]
        {
            let (_, agent_memory_dir, mission_scope_dir) = ctx.resolve_paths();
            let prompt_words: std::collections::HashSet<String> = initial_prompt
                .to_lowercase()
                .split_whitespace()
                .map(str::to_string)
                .collect();

            let agent_mem = match crate::agent::memory::VectorMemory::connect(&agent_memory_dir, "memories").await {
                Ok(m) => m,
                Err(_) => return,
            };
            let mission_mem = match crate::agent::memory::VectorMemory::connect(&mission_scope_dir, "scope").await {
                Ok(m) => m,
                Err(_) => return,
            };

            let client = (*self.state.resources.http_client).clone();
            let provider = self.resolve_provider(&ctx, client);

            if let Ok(vec) = provider.embed(&initial_prompt).await {
                let vec: Vec<f32> = vec;
                // Phase 1: Hybrid Search (Vector + Keywords)
                if let Ok(results) = agent_mem.search_knowledge_hybrid(&initial_prompt, vec.clone(), 10).await {
                    // Phase 2: Reranking Pass
                    // Heuristic: Weighted word intersection count to prioritize contextual relevance.
                    let mut scored_results: Vec<(f32, String)> = results
                        .into_iter()
                        .map(|text| {
                            let mut score = 0.0;
                            let text_lower = text.to_lowercase();
                            let text_words: std::collections::HashSet<&str> = text_lower.split_whitespace().collect();
                            let intersection = text_words.iter().filter(|word| prompt_words.contains(**word)).count();
                            score += intersection as f32 * 0.1;
                            (score, text)
                        })
                        .collect();

                    scored_results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

                    let count_tokens = |text: &str| -> usize {
                        tiktoken_rs::cl100k_base()
                            .map(|bpe| bpe.encode_with_special_tokens(text).len())
                            .unwrap_or_else(|_| text.len() / 4)
                    };

                    let mut top_results = Vec::new();
                    let mut accumulated_tokens = 0;
                    for (_, text) in scored_results {
                        let tokens = count_tokens(&text);
                        if accumulated_tokens + tokens <= 1500 {
                            top_results.push(text);
                            accumulated_tokens += tokens;
                        } else {
                            break;
                        }
                    }
                    let count = top_results.len();

                    for (i, text) in top_results.into_iter().enumerate() {
                        let _ = mission_mem.add_memory(&format!("mem-{}", i), &text, &ctx.mission_id, vec.clone()).await;
                    }
                    tracing::info!("🧠 [RAG] Hybrid Search + Rerank: Injected {} refined findings ({} tokens) into mission scope", count, accumulated_tokens);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use std::sync::Arc;

    async fn setup_mock_runner() -> AgentRunner {
        let state = Arc::new(AppState::new_minimal_mock().await);
        AgentRunner {
            state,
        }
    }

    #[tokio::test]
    async fn finding_regression_database_wait_does_not_retain_agent_shard_lock() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1)
            .connect("sqlite::memory:").await.unwrap();
        crate::db::migrations::run_migrations(&pool).await.unwrap();
        let state = Arc::new(AppState::with_pool(pool.clone()).await);
        let mut agent = EngineAgent::default();
        agent.identity.id = "context-lock-fixture".to_string();
        state.registry.agents.insert(agent.identity.id.clone(), agent);
        // Occupy the only connection so resolution pauses at its first SQL await.
        let connection = pool.acquire().await.unwrap();
        let runner = AgentRunner::new(state.clone());
        let resolution = tokio::spawn(async move {
            runner.resolve_agent_context("context-lock-fixture", &TaskPayload::default(), "pending-mission", 0, &[]).await
        });
        tokio::task::yield_now().await;
        assert!(!resolution.is_finished(), "fixture must be waiting for SQL");
        assert!(matches!(state.registry.agents.try_get_mut("context-lock-fixture"), dashmap::try_result::TryResult::Present(_)),
            "SQL wait retained the agent's registry shard lock");
        drop(connection);
        let ctx = tokio::time::timeout(std::time::Duration::from_secs(10), resolution).await.unwrap().unwrap().unwrap();
        assert_eq!(ctx.agent_id, "context-lock-fixture");
    }

    #[tokio::test]
    async fn test_workspace_path_sanitization() {
        let runner = setup_mock_runner().await;
        
        // 1. Valid ID
        let path = runner.resolve_workspace_paths(Some("cluster-123")).unwrap();
        assert!(path.to_string_lossy().contains("cluster-123"));

        // 2. Path Traversal Attempt
        let path = runner.resolve_workspace_paths(Some("../../../etc/passwd")).unwrap();
        let path_str = path.to_string_lossy();
        assert!(!path_str.contains(".."));
        assert!(path_str.contains("etcpasswd")); // Sanitized version
    }

    #[tokio::test]
    async fn test_security_gates_safe_mode() {
        let runner = setup_mock_runner().await;
        let mut skills = vec!["read_file".to_string(), "write_file".to_string(), "custom_skill".to_string()];
        let mut workflows = vec!["deploy_flow".to_string()];

        // 1. Safe Mode OFF
        runner.apply_security_gates(false, &mut skills, &mut workflows);
        assert_eq!(skills.len(), 3);
        assert_eq!(workflows.len(), 1);

        // 2. Safe Mode ON
        runner.apply_security_gates(true, &mut skills, &mut workflows);
        assert!(skills.contains(&"read_file".to_string()));
        assert!(!skills.contains(&"write_file".to_string()));
        assert!(skills.contains(&"custom_skill".to_string()));
        assert_eq!(workflows.len(), 0); // Workflows cleared in safe mode
    }

    #[tokio::test]
    async fn test_payload_overrides() {
        let runner = setup_mock_runner().await;
        let mut base_config = ModelConfig {
            model_id: "base-model".to_string(),
            api_key: Some("base-key".to_string()),
            ..Default::default()
        };
        let payload = TaskPayload {
            model_id: Some("override-model".to_string()),
            api_key: Some("override-key".to_string()),
            ..TaskPayload::default()
        };

        runner.merge_payload_overrides(&mut base_config, &payload);
        assert_eq!(base_config.model_id, "override-model");
        assert_eq!(base_config.api_key, Some("override-key".to_string()));
    }
}





// Metadata: [context]
