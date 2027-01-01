//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **AgentRunner RunContext State Bag**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `run_context`.
//! - **Telemetry Link**: Search `[run_context]` in tracing logs.

use super::accounting;
use crate::agent::backlog::MissionBacklog;
use crate::agent::types::{ModelConfig, RoleAuthorityLevel, TaskPayload};
use std::sync::Arc;

/// Context bag for data resolved during the setup phase of a run.
#[derive(Clone)]
pub struct RunContext {
    /// Server-owned receipt; never deserialized from a task request.
    pub accounting: Arc<accounting::MissionAccounting>,
    pub agent_id: String,
    pub name: String,
    pub role: String,
    pub department: String,
    pub description: String,
    pub model_config: ModelConfig,
    pub skills: Vec<String>,
    pub workflows: Vec<String>,
    pub mission_id: String,
    pub user_id: Option<String>,
    pub depth: u32,
    pub lineage: Vec<String>,
    pub provider_name: String,
    pub workspace_root: std::path::PathBuf,
    pub fs_adapter: crate::adapter::filesystem::FilesystemAdapter,
    pub safe_mode: bool,
    pub execution_mode: crate::agent::types::ExecutionMode,
    pub analysis: bool,
    pub traceparent: Option<String>,
    pub trace_id: String,
    pub last_accessed_files: std::sync::Arc<parking_lot::Mutex<Vec<String>>>,
    pub recent_findings: Option<String>,
    pub working_memory: serde_json::Value,
    pub summarized_history: Option<String>,
    pub structured_output: bool,
    pub backlog: Option<Arc<parking_lot::Mutex<MissionBacklog>>>,
    pub primary_goal: Option<String>,
    pub budget_usd: f64,
    pub budget_limit_usd: f64,
    pub current_cost_usd: f64,
    pub reasoning_depth: u32,
    pub act_threshold: f32,
    pub max_turns: u32,
    pub authority_level: RoleAuthorityLevel,
    pub resource_weights: std::collections::HashMap<String, f32>,
    pub security_policy: serde_json::Value,
    pub execution_plane: crate::agent::types::ExecutionPlane,
    pub accept_mode: crate::agent::types::AcceptMode,
    pub mandate: crate::agent::types::Mandate,
    pub active_node_id: std::sync::Arc<parking_lot::Mutex<Option<String>>>,
    pub conflict: std::sync::Arc<crate::security::conflict::ConflictManager>,
    pub metrics: std::sync::Arc<crate::agent::runner::execution_metrics::ExecutionMetrics>,
    pub root_mission_id: String,
    pub cascade_routing: bool,
    pub cancel_handle: crate::agent::swarm_orchestrator::MissionHandle,
    /// Optional isolated Git worktree sandbox bound to `workspace_root` & `fs_adapter`.
    pub worktree_sandbox: Option<crate::adapter::worktree::WorktreeSandbox>,
    /// True when executing inside an isolated Git worktree (owned directly or inherited from parent).
    pub in_isolated_worktree: bool,
    /// Shared micro-USD budget cap (1 USD = 1_000_000 micros) enabling live top-ups mid-flight.
    pub budget_limit_micro_usd: Arc<std::sync::atomic::AtomicU64>,
    /// Server-only seeded conversation history for CAS branch replay.
    pub seed_history: Option<Vec<String>>,
}

impl Default for RunContext {
    fn default() -> Self {
        Self {
            accounting: Arc::new(accounting::MissionAccounting::default()),
            agent_id: "default-agent".to_string(),
            name: "Default".to_string(),
            role: "Specialist".to_string(),
            department: "Standard".to_string(),
            description: "Default test context".to_string(),
            model_config: ModelConfig::default(),
            skills: vec![],
            workflows: vec![],
            mission_id: "default-mission".to_string(),
            user_id: None,
            depth: 0,
            lineage: vec![],
            provider_name: "mock".to_string(),
            workspace_root: std::path::PathBuf::from("."),
            fs_adapter: crate::adapter::filesystem::FilesystemAdapter::new(
                std::path::PathBuf::from("."),
            ),
            safe_mode: false,
            execution_mode: crate::agent::types::ExecutionMode::Swarm,
            analysis: false,
            traceparent: None,
            trace_id: "default-trace".to_string(),
            last_accessed_files: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            recent_findings: None,
            working_memory: serde_json::json!({}),
            summarized_history: None,
            structured_output: false,
            backlog: None,
            primary_goal: None,
            budget_usd: 0.0,
            budget_limit_usd: 10.0,
            current_cost_usd: 0.0,
            reasoning_depth: 1,
            act_threshold: 0.9,
            max_turns: 20,
            authority_level: RoleAuthorityLevel::Specialist,
            resource_weights: std::collections::HashMap::new(),
            security_policy: serde_json::json!({}),
            execution_plane: crate::agent::types::ExecutionPlane::default(),
            accept_mode: crate::agent::types::AcceptMode::default(),
            mandate: crate::agent::types::Mandate::default(),
            active_node_id: std::sync::Arc::new(parking_lot::Mutex::new(None)),
            conflict: std::sync::Arc::new(crate::security::conflict::ConflictManager::new()),
            metrics: std::sync::Arc::new(crate::agent::runner::execution_metrics::ExecutionMetrics::new()),
            root_mission_id: "default-mission".to_string(),
            cascade_routing: false,
            cancel_handle: crate::agent::swarm_orchestrator::MissionHandle::new("default-mission"),
            worktree_sandbox: None,
            in_isolated_worktree: false,
            budget_limit_micro_usd: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            seed_history: None,
        }
    }
}

impl RunContext {
    /// Returns true whenever mutations are prohibited (`Chat`, `Plan`, legacy Safe Mode, or Shadow/Observe mode).
    pub fn is_read_only(&self) -> bool {
        self.safe_mode
            || self.execution_mode.is_safe_mode()
            || self.accept_mode == crate::agent::types::AcceptMode::Observe
    }

    /// Returns the shared swarm root mission ID used to partition `SharedBlackboard` entries.
    pub fn blackboard_scope(&self) -> &str {
        if self.depth == 0 || self.root_mission_id.trim().is_empty() {
            &self.mission_id
        } else {
            &self.root_mission_id
        }
    }

    pub fn derive_subtask_payload(&self, message: String) -> TaskPayload {
        // Preserve the parent's workspace cluster folder name instead of creating a brand-new
        // empty workspace keyed by `mission_id` (parent worktrees are inherited directly via
        // `root_mission_id` in `context.rs::prepare_run_context`).
        let inherited_cluster_id = self
            .workspace_root
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != "." && *s != "..")
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.mission_id.clone());

        TaskPayload {
            message,
            cluster_id: Some(inherited_cluster_id),
            provider: Some(self.model_config.provider),
            model_id: if self.model_config.model_id.trim().is_empty() {
                Some("gemma4:e4b".to_string())
            } else {
                Some(self.model_config.model_id.clone())
            },
            api_key: self.model_config.api_key.clone(),
            base_url: self.model_config.base_url.clone(),
            rpm: self.model_config.rpm,
            tpm: self.model_config.tpm,
            rpd: self.model_config.rpd,
            tpd: self.model_config.tpd,
            context_window: self.model_config.context_window,
            input_cost_per_m: self.model_config.input_cost_per_m,
            output_cost_per_m: self.model_config.output_cost_per_m,
            swarm_depth: Some(self.depth + 1),
            swarm_lineage: Some({
                let mut l = self.lineage.clone();
                l.push(self.agent_id.clone());
                l
            }),
            external_id: self.model_config.external_id.clone(),
            safe_mode: Some(self.safe_mode),
            execution_mode: if self.execution_mode != crate::agent::types::ExecutionMode::Swarm {
                Some(self.execution_mode)
            } else {
                None
            },
            traceparent: self.traceparent.clone(),
            user_id: self.user_id.clone(),
            context_files: Some(self.last_accessed_files.lock().clone()),
            recent_findings: self.recent_findings.clone(),
            structured_output: Some(false),
            primary_goal: self.primary_goal.clone(),
            execution_plane: Some(self.execution_plane),
            accept_mode: Some(self.accept_mode),
            mandate: Some(self.mandate.clone()),
            cascade_routing: Some(self.cascade_routing),
            root_mission_id: Some(self.blackboard_scope().to_string()),
            ..Default::default()
        }
    }

    /// Creates a partial RunContext from an isolated ToolContext.
    /// Used for bridging between Zero-Trust tools and legacy AgentRunner handlers.
    pub fn from_tool_ctx(ctx: &crate::agent::runner::tools::ToolContext) -> Self {
        if let Some(live_ctx) = ctx.state.comms.mission_contexts.get(&ctx.mission_id) {
            if live_ctx.agent_id == ctx.agent_id {
                return live_ctx.clone();
            }
        }
        let agent = ctx
            .state
            .registry
            .agents
            .get(&ctx.agent_id)
            .map(|a| a.value().clone());

        let model_config = agent
            .as_ref()
            .map(|a| a.models.model.clone())
            .unwrap_or_default();

        let (name, role, department, authority_level) = if let Some(ref a) = agent {
            (
                a.identity.name.clone(),
                a.identity.role.clone(),
                a.identity.department.clone(),
                crate::agent::types::RoleAuthorityLevel::from_role(&a.identity.role),
            )
        } else {
            (
                ctx.agent_id.clone(),
                "Specialist".to_string(),
                "Operations".to_string(),
                crate::agent::types::RoleAuthorityLevel::Specialist,
            )
        };

        Self {
            agent_id: ctx.agent_id.clone(),
            name,
            role,
            department: department.clone(),
            authority_level,
            mission_id: ctx.mission_id.clone(),
            depth: ctx.depth,
            lineage: ctx.lineage.clone(),
            safe_mode: ctx.safe_mode,
            primary_goal: ctx.primary_goal.clone(),
            last_accessed_files: ctx.last_accessed_files.clone(),
            metrics: ctx.metrics.clone(),
            accounting: ctx.accounting.clone(),
            workspace_root: ctx.workspace_root.clone(),
            fs_adapter: ctx.fs_adapter.clone(),
            budget_usd: ctx.budget_usd,
            budget_limit_usd: ctx.budget_limit_usd,
            security_policy: ctx.security_policy.clone(),
            execution_plane: ctx.execution_plane,
            accept_mode: ctx.accept_mode,
            mandate: ctx.mandate.clone(),
            trace_id: ctx.trace_id.clone(),
            traceparent: Some(ctx.trace_id.clone()),
            model_config,
            active_node_id: std::sync::Arc::new(parking_lot::Mutex::new(ctx.active_node_id.clone())),
            ..Default::default()
        }
    }

    #[allow(dead_code)]
    pub fn resolve_paths(&self) -> (String, String, String) {
        let cluster_name = self
            .workspace_root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        let agent_memory_dir = format!("data/agents/{}/memory.lance", self.agent_id);
        let mission_scope_dir = format!(
            "data/workspaces/{}/missions/{}/scope.lance",
            cluster_name, self.mission_id
        );

        (cluster_name, agent_memory_dir, mission_scope_dir)
    }
}

// Metadata: [run_context]
