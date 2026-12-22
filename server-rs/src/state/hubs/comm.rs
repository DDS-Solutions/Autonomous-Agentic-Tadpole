//! @docs ARCHITECTURE:State
//!
//! ### AI Assist Note
//! **Signal Hub**: Orchestrates real-time event broadcasting and oversight
//! resolution. Manages low-latency **WebSocket Streams** for telemetry,
//! system logs, and high-speed **Binary Pulses**. Features a
//! **Resolver-based Oversight Queue**, ephemeral **Mission Capability Leases**,
//! **Live Mid-Flight Steering Queues**, and **Escalation Resolvers**.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[comm]` in tracing logs.
//! - **Failure Path**: Broadcast channel lag causing dropped telemetry,
//!   oversight resolver timeout (leading to task abortion), or memory
//!   leaks in the `DashMap` due to unconsumed oversight entries.
//! - **Trace Scope**: `server-rs::state::hubs::comm`

use crate::agent::types::{ApprovalScope, OversightEntry};
use crate::types::LogEntry;
use dashmap::DashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::{broadcast, oneshot};

/// Structured resolution delivered from `POST /v1/oversight/:id/decide` to a waiting agent runner.
#[derive(Debug, Clone)]
pub struct OversightResolution {
    pub approved: bool,
    pub guidance: Option<String>,
    pub edited_params: Option<serde_json::Value>,
    pub scope: ApprovalScope,
}

impl OversightResolution {
    pub fn approved() -> Self {
        Self {
            approved: true,
            guidance: None,
            edited_params: None,
            scope: ApprovalScope::Once,
        }
    }

    pub fn rejected() -> Self {
        Self {
            approved: false,
            guidance: None,
            edited_params: None,
            scope: ApprovalScope::Once,
        }
    }
}

/// Ephemeral mission-scoped approval lease cleared unconditionally when the mission exits.
#[derive(Debug, Clone)]
pub struct MissionCapabilityLease {
    pub agent_id: String,
    pub normalized_tool: String,
    pub path_prefix: Option<String>,
    pub granted_by: String,
    pub granted_at: chrono::DateTime<chrono::Utc>,
}

/// High-priority live steering directive queued for an actively running agent.
#[derive(Debug, Clone)]
pub struct SteeringDirective {
    pub id: String,
    pub message: String,
    pub priority: String,
    pub issued_by: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Resolution delivered to a mission paused on an escalation (e.g., budget top-up).
#[derive(Debug, Clone)]
pub struct EscalationResolution {
    pub action: String,
    pub note: Option<String>,
    pub new_budget_usd: Option<f64>,
    pub resolved_by: String,
}

/// Handle representing an active agent runner task with its associated TaskId for race-free eviction.
#[derive(Debug, Clone)]
pub struct RunnerHandle {
    pub abort_handle: tokio::task::AbortHandle,
    pub task_id: tokio::task::Id,
    /// Server-created scheduled-run identity; never taken from request body claims.
    pub job_run_id: Option<String>,
}

impl RunnerHandle {
    pub fn new(abort_handle: tokio::task::AbortHandle, task_id: tokio::task::Id) -> Self {
        Self { abort_handle, task_id, job_run_id: None }
    }

    pub fn abort(&self) {
        self.abort_handle.abort();
    }
}

/// Hub for real-time broadcast and event orchestration.
pub struct CommunicationHub {
    /// Broadcast system logs to all connected UI WebSockets.
    pub tx: broadcast::Sender<LogEntry>,
    /// Dedicated broadcast for Engine events (decisions, lifecycle changes).
    pub event_tx: broadcast::Sender<serde_json::Value>,
    /// Dedicated high-speed broadcast for agent telemetry (thinking, status).
    pub telemetry_tx: broadcast::Sender<serde_json::Value>,
    /// Dedicated high-speed broadcast for neural audio streams (PCM chunks).
    pub audio_stream_tx: broadcast::Sender<Vec<u8>>,
    /// High-speed binary pulse broadcasting for swarm visualization.
    pub pulse_tx: broadcast::Sender<Arc<crate::telemetry::pulse_types::SwarmPulse>>,
    /// Pending Oversight entries awaiting human decision.
    pub oversight_queue: DashMap<String, OversightEntry>,
    /// Resolvers for pending oversight promises.
    pub oversight_resolvers: DashMap<String, oneshot::Sender<OversightResolution>>,
    /// Captured guidance/answers from operator decisions on pending oversight entries.
    pub oversight_answers: DashMap<String, String>,
    /// Ephemeral mission-scoped approval leases keyed by `mission_id`.
    pub mission_leases: DashMap<String, Vec<MissionCapabilityLease>>,
    /// Bounded FIFO live steering directives keyed by `agent_id`.
    pub steering_queues: DashMap<String, VecDeque<SteeringDirective>>,
    /// Resolvers for missions paused on an active escalation (e.g. budget top-up).
    pub escalation_resolvers: DashMap<String, oneshot::Sender<EscalationResolution>>,
    /// Active AbortHandles and TaskIds for running agents, allowing for definitive task cancellation and safe eviction.
    pub active_runners: DashMap<String, RunnerHandle>,
    /// Retains received usage and owning run identity through cancellation/storage failures.
    pub mission_contexts: DashMap<String, crate::agent::runner::RunContext>,
    /// Cooperative cancellation handles for active missions and spawned sub-agent trees.
    pub mission_handles: DashMap<String, crate::agent::swarm_orchestrator::MissionHandle>,
    /// Mission-partitioned O(1) SharedBlackboard for parallel agent synthesis & handoff.
    pub blackboard: Arc<crate::agent::blackboard::SharedBlackboard>,
    /// Monotonic sequence counter for outbound engine events.
    pub event_sequence: std::sync::atomic::AtomicU64,
}

// Metadata: [comm]
