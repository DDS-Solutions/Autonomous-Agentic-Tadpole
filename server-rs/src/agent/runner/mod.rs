//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **The Heartbeat**: This is the core `run()` loop. Orchestrates the
//! full mission lifecycle: **Setup -> Initialization -> ContextResolution
//! -> IntelligenceLoop -> Finalization**. Manages the `RunContext`
//! (state bag) and hierarchical OTel tracing for real-time "God View"
//! visualization. Supports **Deterministic Workflows** and **Recursive Swarm**
//! recruitment.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[mod]` in tracing logs.
//! - **Failure Path**: Budget exhaustion, recursion depth limit (SEC-01),
//!   prompt injection detection, or API provider timeouts.
//! - **Trace Scope**: `server-rs::agent::runner` (Check for `AgentExecution` span)
//! - **Telemetry**: Emits `agent:status` and `agent:message` events to
//!   the global telemetry bus.

use crate::agent::types::TaskPayload;
use crate::error::AppError;
use crate::state::AppState;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

// ─────────────────────────────────────────────────────────
//  SUBMODULES
// ─────────────────────────────────────────────────────────
mod analysis;
pub mod accounting;
mod context;
mod evolution_tools;
mod external_tools;
mod finalize;
mod terminal;
mod fs_tools;
mod intelligence;
mod lifecycle;
mod metrics_tools;
mod mission_tools;
mod oversight;
pub(crate) mod parser;
pub(crate) mod prompt_renderer;
mod provider;
mod refinement;
pub(crate) mod service_traits;
mod swarm;
mod swarm_persistence;
pub mod synthesis;
mod visual_tools;
pub mod tools;
pub mod error;
pub(crate) mod execution_metrics;
pub(crate) mod turn_compactor;
pub(crate) mod loop_detector;
mod monologue;
mod workflow;
mod run_context;
pub use run_context::RunContext;

#[derive(Clone)]
pub struct AgentRunner {
    pub state: Arc<AppState>,
}

pub(crate) struct IntelligenceOutput {
    pub text: String,
    pub usage: Option<crate::agent::types::TokenUsage>,
}

struct ActiveAgentGuard<'a> {
    counter: &'a AtomicU32,
}

impl<'a> ActiveAgentGuard<'a> {
    fn acquire(counter: &'a AtomicU32) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self { counter }
    }
}

impl Drop for ActiveAgentGuard<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Guard to ensure mission cleanup on abrupt task cancellation (Drop).
struct MissionCleanupGuard {
    runner: AgentRunner,
    ctx: Option<RunContext>,
    usage: Option<crate::agent::types::TokenUsage>,
    completed: bool,
}

impl Drop for MissionCleanupGuard {
    fn drop(&mut self) {
        if let Some(ctx) = &self.ctx {
            ctx.accounting.finish();
            self.runner.state.comms.mission_leases.remove(&ctx.mission_id);
            self.runner.state.comms.steering_queues.remove(&ctx.agent_id);
            if !self.completed {
                ctx.cancel_handle.abort();
                // H-4: Clean up isolated Git worktree if mission failed/cancelled before finalize_run
                if let Some(sandbox) = ctx.worktree_sandbox.clone() {
                    if let Ok(handle) = tokio::runtime::Handle::try_current() {
                        handle.spawn_blocking(move || {
                            let _ = sandbox.cleanup();
                        });
                    }
                }
            }
            self.runner.state.comms.mission_handles.remove(&ctx.mission_id);
        }
        if !self.completed {
            if let Some(ref ctx) = self.ctx {
                let runner = self.runner.clone();
                let ctx = runner.state.comms.mission_contexts.get(&ctx.mission_id)
                    .map(|entry| entry.clone()).unwrap_or_else(|| ctx.clone());
                let usage = ctx.accounting.usage().or_else(|| self.usage.clone());
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        if let Err(error) = runner.persist_terminal_state(&ctx, &usage, true, "Mission aborted by kernel/user").await {
                            if !matches!(error, AppError::Conflict(_) | AppError::NotFound(_)) {
                                tracing::error!(%error, mission_id = %ctx.mission_id, "[Runner] Cancellation recovery failed");
                            }
                        }
                    });
                } else {
                    tracing::warn!(
                        "MissionCleanupGuard dropped outside active Tokio runtime; aborting async fail for mission {}",
                        ctx.mission_id
                    );
                }
            }
        }
    }
}

impl AgentRunner {
    pub fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    /// Emits a diagnostic event to the global system terminal.
    pub(crate) fn broadcast_sys(&self, msg: &str, level: &str, mission_id: Option<String>) {
        self.state.broadcast_sys(msg, level, mission_id);
    }

    /// Emits an agent-specific personality event to the dashboard.
    /// Broadcasts partial agent text for real-time UI rendering (Streamdown).
    pub(crate) fn broadcast_agent_stream(&self, ctx: &RunContext, text: &str, is_final: bool) {
        let payload = serde_json::json!({
            "type": "agent_stream",
            "agent_id": ctx.agent_id,
            "agent_name": ctx.name,
            "mission_id": ctx.mission_id,
            "trace_id": ctx.trace_id,
            "text": text,
            "is_final": is_final,
            "timestamp": chrono::Utc::now().to_rfc3339(),
        });
        let _ = self.state.comms.event_tx.send(payload);
    }

    /// Emits an agent-specific personality event to the dashboard.
    pub(crate) fn broadcast_agent(&self, ctx: &RunContext, msg: &str, level: &str) {
        self.state.broadcast_agent(
            msg,
            level,
            Some(ctx.mission_id.clone()),
            &ctx.agent_id,
            &ctx.name,
        );
    }

    /// Appends a node to the multiversal mission journal via the MemoryActor.
    pub(crate) async fn append_to_journal(
        &self,
        ctx: &RunContext,
        role: &str,
        content: &str,
        parent_id: Option<String>,
        metadata: Option<serde_json::Value>,
    ) -> Result<String, AppError> {
        if !ctx.execution_mode.creates_mission() {
            return Ok(String::new());
        }
        let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
        let msg = crate::system::actors::SystemMessage::MemoryAppend {
            mission_id: ctx.mission_id.clone(),
            parent_id,
            role: role.to_string(),
            content: content.to_string(),
            metadata,
            resp: resp_tx,
        };

        if let Some(actors) = self.state.actors.get() {
            crate::system::actors::dispatch(&actors.memory, msg, resp_rx).await
        } else {
            Err(AppError::InternalServerError("MemoryActor not initialized".to_string()))
        }
    }

    /// Updates the heartbeat timestamp in the registry and persistence layer.
    /// Used by the `reap_stale_agents` safety valve to detect hung missions.
    pub(crate) async fn record_heartbeat(&self, agent_id: &str) {
        let now = chrono::Utc::now();
        let should_persist = if let Some(mut entry) = self.state.registry.agents.get_mut(agent_id) {
            let last = entry.health.heartbeat_at;
            entry.value_mut().health.heartbeat_at = Some(now);
            last.map(|t| (now - t).num_seconds() >= 10).unwrap_or(true)
        } else {
            true
        };

        if should_persist {
            if let Err(e) = crate::agent::persistence::update_agent_heartbeat(&self.state.resources.pool, agent_id).await {
                tracing::warn!("⚠️ [Runner] Failed to persist heartbeat for agent {}: {}", agent_id, e);
            }
        }
    }

    /// ### 🔄 Processing Pipeline: The Intelligence Heartbeat
    /// Orchestrates the full autonomous mission lifecycle for an agent identity.
    ///
    /// ### 🧬 Mission Phases
    /// 1. **Setup**: Resolves the static `RunContext` (agent name, role, department) 
    ///    and validates the incoming `TaskPayload` for circular recursion.
    /// 2. **Initialization**: Creates a persistent record in the `mission_history` 
    ///    table and clears the agent's short-term working memory.
    /// 3. **ContextResolution**: Loads the workspace path, canonicalizes the 
    ///    filesystem adapter, and injects semantic history (if enabled). Checks 
    ///    for active **Deterministic Workflows** (SOPs).
    /// 4. **IntelligenceLoop**: The primary cognitive cycle. Alternates between 
    ///    LLM inference (Reasoning) and Tool Execution (Interaction) until 
    ///    the goal is met or the budget/recursion limit is hit.
    /// 5. **Finalization**: Records total mission cost, logs the final completion 
    ///    text, and releases the `ActiveAgentGuard`.
    #[tracing::instrument(
        name = "AgentExecution",
        skip(self, payload),
        fields(
            agent_id = %agent_id,
            mission_id = %payload.cluster_id.as_deref().unwrap_or("unknown"),
            status = "running",
            swarm_depth = payload.swarm_depth.unwrap_or(0),
            trace_id = tracing::field::Empty
        )
    )]
    pub async fn run(&self, agent_id: String, payload: TaskPayload) -> Result<String, AppError> {
        self.run_internal(agent_id, payload, None, None).await
    }

    /// Runs a mission seeded from a reconstructed CAS session history branch without
    /// re-calling the LLM for ancestor turns.
    pub async fn run_with_seed_history(
        &self,
        agent_id: String,
        payload: TaskPayload,
        seed_history: Vec<String>,
        parent_node_id: Option<String>,
    ) -> Result<String, AppError> {
        self.run_internal(agent_id, payload, Some(seed_history), parent_node_id)
            .await
    }

    async fn run_internal(
        &self,
        agent_id: String,
        mut payload: TaskPayload,
        seed_history: Option<Vec<String>>,
        parent_node_id: Option<String>,
    ) -> Result<String, AppError> {
        if payload.primary_goal.is_none() {
            payload.primary_goal = Some(payload.message.clone());
        }

        let _mission_id = payload
            .cluster_id
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        self.state.yield_phase_transition(&agent_id, "Setup").await;
        self.setup_and_validate(&agent_id, &payload)?;

        self.state
            .yield_phase_transition(&agent_id, "Initialization")
            .await;
        let _active_agent_guard = ActiveAgentGuard::acquire(&self.state.governance.active_agents);
        // Initialization owns its commit/publication boundary. If this caller
        // stops, the unclaimed result drops its mission guard and recovers it.
        let initializer = self.clone();
        let initializing_agent = agent_id.clone();
        let initializing_payload = payload.clone();
        let execution_id = tokio::task::try_id();
        let (mission, mut cleanup_guard) = tokio::spawn(async move {
            let mission = initializer.initialize_mission_state(
                &initializing_agent, &initializing_payload, execution_id,
            ).await?;
            let ctx = initializer.state.comms.mission_contexts.get(&mission.id)
                .map(|ctx| ctx.clone()).ok_or_else(|| AppError::Conflict("Initialized mission was removed before ownership transfer".to_string()))?;
            let guard = MissionCleanupGuard { runner: initializer, ctx: Some(ctx), usage: None, completed: false };
            Ok::<_, AppError>((mission, guard))
        }).await.map_err(|error| AppError::InternalServerError(format!("Mission initialization task failed: {error}")))??;
        let mission_id = mission.id.clone();

        let result = self
            .run_initialized_mission(
                &agent_id,
                payload,
                &mission_id,
                &mut cleanup_guard,
                seed_history,
                parent_node_id,
            )
            .await;
        if let Err(error) = &result {
            let ctx = cleanup_guard.ctx.as_ref().expect("Initialized mission owns a cleanup context");
            let usage = ctx.accounting.usage().or_else(|| cleanup_guard.usage.clone());
            match self.fail_mission(ctx, error, &usage).await {
                Ok(()) | Err(AppError::Conflict(_)) | Err(AppError::NotFound(_)) => cleanup_guard.completed = true,
                Err(persistence_error) => {
                    tracing::error!(%persistence_error, mission_id = %mission_id, "[Runner] Mission failure could not be persisted");
                    return Err(persistence_error);
                }
            }
        } else {
            cleanup_guard.completed = true;
        }
        result
    }

    async fn run_initialized_mission(
        &self,
        agent_id: &str,
        mut payload: TaskPayload,
        mission_id: &str,
        cleanup_guard: &mut MissionCleanupGuard,
        seed_history: Option<Vec<String>>,
        parent_node_id: Option<String>,
    ) -> Result<String, AppError> {
        // Every fallible step below is covered by the initialized mission guard.
        let execution_mode = payload.resolved_execution_mode();
        if self.state.actors.get().is_some() && execution_mode.creates_mission() {
            let ctx = cleanup_guard.ctx.as_ref().expect("Initialized cleanup context");
            self.append_to_journal(ctx, "user", &payload.message, None, None).await?;
        }

        self.state
            .yield_phase_transition(agent_id, "ContextResolution")
            .await;
        let agent_data = self
            .state
            .registry
            .agents
            .get(agent_id)
            .map(|a| a.value().clone())
            .ok_or_else(|| AppError::NotFound(format!("Agent {} not found", agent_id)))?;

        // Phase 2: Resume blocked first check (swapping payload message if a blocked task exists)
        if agent_data.runner_policy.resume_blocked_first && execution_mode.creates_mission() {
            use sqlx::Row;
            let blocked_row = sqlx::query(
                "SELECT id, title, description FROM agent_tasks WHERE agent_id = ?1 AND status = 'needs_input' ORDER BY updated_at ASC LIMIT 1"
            )
            .bind(agent_id)
            .fetch_optional(&self.state.resources.pool)
            .await
            .unwrap_or(None);

            if let Some(row) = blocked_row {
                let task_id: String = row.try_get("id").unwrap_or_default();
                let title: String = row.try_get("title").unwrap_or_default();
                let desc: String = row.try_get::<Option<String>, _>("description").unwrap_or(None).unwrap_or_default();

                tracing::info!("🔄 [Preflight] Resuming blocked task {} first: {}", task_id, title);
                payload.message = format!("Resuming task {}: {}\n{}", task_id, title, desc);
                payload.primary_goal = Some(title);
            }
        }

        let depth = payload.swarm_depth.unwrap_or(0);
        let lineage = payload.swarm_lineage.clone().unwrap_or_default();

        // ♻️ [SSCP] Rehydrate BEFORE context preparation to ensure prompt has state
        if let Some(restored) = self.state.resources.continuity_arbiter.rehydrate(agent_id).await {
            if let Some(mut agent) = self.state.registry.agents.get_mut(agent_id) {
                agent.state.working_memory = restored;
                tracing::info!("♻️ [SSCP] Rehydrated working memory for agent {} before context resolution", agent_id);
            }
        }

        let mut ctx = self
            .prepare_run_context(agent_id, &payload, mission_id, depth, &lineage)
            .await?;
        if let Some(seed) = seed_history {
            ctx.seed_history = Some(seed);
        }
        if let Some(parent_id) = parent_node_id {
            *ctx.active_node_id.lock() = Some(parent_id);
        }
        if let Some(mut stored) = self.state.comms.mission_contexts.get_mut(mission_id) {
            *stored = ctx.clone();
        }
        self.state
            .comms
            .mission_handles
            .insert(ctx.mission_id.clone(), ctx.cancel_handle.clone());
        let _blackboard_scope = (depth == 0)
            .then(|| self.state.comms.blackboard.scoped_mission(ctx.blackboard_scope()));
        cleanup_guard.ctx = Some(ctx.clone());

        // Phase 2: Preflight Checks validation
        self.execute_preflight_checks(agent_id, &agent_data).await?;

        if ctx.execution_mode.creates_mission() {
            if let Some(workflow_name) = agent_data.capabilities.workflows.first() {
                let msg_lower = payload.message.to_lowercase();
                let requested = msg_lower.contains(&workflow_name.to_lowercase().replace('_', " "))
                    || msg_lower.starts_with("/workflow") || msg_lower.starts_with("/sop");
                if requested || agent_data.runner_policy.sme_auto_workflow {
                    if let Ok(mut workflow) = crate::agent::workflows::load_workflow(self.state.base_dir.as_path(), workflow_name).await {
                        return self.run_deterministic_workflow(&ctx, payload, &mut workflow, &mut cleanup_guard.usage).await;
                    }
                }
            }
        }

        self.state
            .yield_phase_transition(agent_id, "IntelligenceLoop")
            .await;
        self.record_heartbeat(&ctx.agent_id).await;
        let output_res = self.execute_intelligence_loop(&ctx, &payload).await;

        match output_res {
            Ok(output) => {
                self.state
                    .yield_phase_transition(agent_id, "Finalization")
                    .await;
                self.record_heartbeat(&ctx.agent_id).await;
                cleanup_guard.usage = output.usage.clone();
                self.finalize_run(&ctx, &output.text, &output.usage).await
            }
            Err((e, usage)) => {
                cleanup_guard.usage = usage;
                Err(e)
            }
        }
    }

    /// Safely truncates a string to a byte limit without breaking UTF-8 boundaries.
    pub(crate) fn safe_truncate(&self, s: &str, limit: usize) -> String {
        if s.len() <= limit {
            return s.to_string();
        }
        let mut end = limit;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}... [TRUNCATED]", &s[..end])
    }

    /// Executes preflight checks (concurrency, context version, and skill subscriptions)
    /// based on the agent's runner policy.
    pub(crate) async fn execute_preflight_checks(
        &self,
        agent_id: &str,
        agent_data: &crate::agent::types::EngineAgent,
    ) -> Result<(), AppError> {
        use sqlx::Row;
        let policy = &agent_data.runner_policy;

        // 1. Update status ledger to 'checking'
        let _ = sqlx::query(
            "UPDATE agent_status_ledger
             SET last_queue_result = 'checking', last_heartbeat = ?
             WHERE agent_id = ?"
        )
        .bind(chrono::Utc::now().timestamp())
        .bind(agent_id)
        .execute(&self.state.resources.pool)
        .await;

        // 2. Concurrency check
        if policy.max_concurrent > 0 {
            let active_claims: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM agent_tasks WHERE claimed_by = ? AND status = 'working'"
            )
            .bind(agent_id)
            .fetch_one(&self.state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?;

            if active_claims >= policy.max_concurrent as i64 {
                let _ = sqlx::query(
                    "UPDATE agent_status_ledger
                     SET last_queue_result = 'blocked concurrent', last_heartbeat = ?
                     WHERE agent_id = ?"
                )
                .bind(chrono::Utc::now().timestamp())
                .bind(agent_id)
                .execute(&self.state.resources.pool)
                .await;

                return Err(AppError::Conflict(format!(
                    "Concurrency limit reached: agent '{}' has {} active claimed tasks (limit is {})",
                    agent_id, active_claims, policy.max_concurrent
                )));
            }
        }

        // 3. Context version check
        if policy.preflight_checks.iter().any(|c| c == "context_version") {
            let ledger_version: i64 = sqlx::query_scalar(
                "SELECT context_version FROM agent_status_ledger WHERE agent_id = ?"
            )
            .bind(agent_id)
            .fetch_optional(&self.state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?
            .unwrap_or(1);

            if ledger_version > agent_data.version as i64 {
                let _ = sqlx::query(
                    "UPDATE agent_status_ledger
                     SET last_queue_result = 'blocked context_version', last_heartbeat = ?
                     WHERE agent_id = ?"
                )
                .bind(chrono::Utc::now().timestamp())
                .bind(agent_id)
                .execute(&self.state.resources.pool)
                .await;

                return Err(AppError::BadRequest(format!(
                    "Preflight validation failed: Agent context version ({}) is behind ledger version ({})",
                    agent_data.version, ledger_version
                )));
            }
        }

        // 4. Skill subscriptions check
        if policy.preflight_checks.iter().any(|c| c == "skill_updates") {
            let subs = sqlx::query(
                "SELECT skill_id, scope_hash, subscription_status FROM skill_subscriptions WHERE agent_id = ?"
            )
            .bind(agent_id)
            .fetch_all(&self.state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?;

            for skill_id in &agent_data.capabilities.skills {
                let norm_skill = skill_id.trim().to_lowercase().replace([' ', '-'], "_");
                let sub = subs.iter().find(|row| {
                    if let Ok(db_skill) = row.try_get::<String, _>("skill_id") {
                        let norm_db = db_skill.trim().to_lowercase().replace([' ', '-'], "_");
                        norm_db == norm_skill
                    } else {
                        false
                    }
                });

                match sub {
                    None => {
                        return Err(AppError::BadRequest(format!(
                            "Preflight verification failed: Skill '{}' is not subscribed by agent '{}'",
                            skill_id, agent_id
                        )));
                    }
                    Some(row) => {
                        let status: String = row.try_get("subscription_status").unwrap_or_default();
                        if status != "approved" {
                            return Err(AppError::BadRequest(format!(
                                "Preflight verification failed: Skill '{}' subscription status is '{}' (requires 'approved')",
                                skill_id, status
                            )));
                        }

                        if let Some(manifest) = self
                            .state
                            .registry
                            .skill_registry
                            .get(skill_id)
                            .or_else(|| self.state.registry.skill_registry.get(&norm_skill))
                        {
                            let current_hash = crate::routes::agentic_engine::compute_skill_scope_hash(&manifest);
                            let approved_hash: String = row.try_get("scope_hash").unwrap_or_default();

                            if current_hash != approved_hash {
                                let _ = sqlx::query(
                                    "UPDATE skill_subscriptions
                                     SET subscription_status = 'pending_reapproval', last_updated_at = ?
                                     WHERE agent_id = ? AND skill_id = ?"
                                )
                                .bind(chrono::Utc::now().timestamp())
                                .bind(agent_id)
                                .bind(skill_id)
                                .execute(&self.state.resources.pool)
                                .await;

                                return Err(AppError::BadRequest(format!(
                                    "Preflight verification failed: Skill '{}' scope has changed and requires reapproval",
                                    skill_id
                                )));
                            }
                        }
                    }
                }
            }
        }

        let _ = sqlx::query(
            "UPDATE agent_status_ledger
             SET last_queue_result = 'executing', last_heartbeat = ?
             WHERE agent_id = ?"
        )
        .bind(chrono::Utc::now().timestamp())
        .bind(agent_id)
        .execute(&self.state.resources.pool)
        .await;

        Ok(())
    }
}




#[cfg(test)]
mod tests;





// Metadata: [mod]
