//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Engine Governance (Lifecycle Manager)**: Orchestrates the
//! emergency kill switches, graceful shutdowns, and global state
//! persistence for the Tadpole OS engine. Features **Emergency Kill
//! Switch**: provides a centralized mechanism to halt all active
//! agent processing and clear the oversight queue during systemic
//! crises. Implements **Graceful Shutdown Protocols**: ensures
//! that all agent states and mission histories are durable
//! persistent to SQLite before terminating the process. AI agents
//! should monitor the `engine:kill` and `engine:shutdown` events to
//! handle disconnection and state resumption (GOV-05).
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Partial agent halting due to registry lock
//!   contention, database write failures during shutdown, or zombie
//!   processes if the delayed exit fails to trigger.
//! - **Telemetry Link**: Search `[engine_control]` in tracing logs.
//!   in `tracing` logs for governance audit events.
//! - **Trace Scope**: `server-rs::routes::engine_control`



use crate::state::AppState;
use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use std::sync::Arc;

/// POST /v1/engine/kill
///
/// Emergency kill switch that halts all active swarm processing.
/// Sets every agent's status to "idle" and clears their active missions.
///
/// @docs OPERATIONS_MANUAL:EmergencyKill
#[tracing::instrument(skip(state), name = "governance::kill_swarm")]
pub async fn kill_agents(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let mut halted = 0usize;

    for mut entry in state.registry.agents.iter_mut() {
        let current_status = entry.health.status.as_str();
        if current_status == "active"
            || current_status == "busy"
            || current_status == "thinking"
            || current_status == "coding"
            || current_status == "speaking"
        {
            entry.health.status = "idle".to_string();
            entry.state.active_mission = None;
            halted += 1;
        }
    }

    // Abort all active runners (in-flight tasks / async loops)
    let mut aborted_runners = 0usize;
    let runner_keys: Vec<String> = state
        .comms
        .active_runners
        .iter()
        .map(|e| e.key().clone())
        .collect();
    for id in runner_keys {
        if let Some((_, handle)) = state.comms.active_runners.remove(&id) {
            handle.abort();
            aborted_runners += 1;
        }
    }

    // Abort all pending oversight entries — no point waiting for approval on halted agents
    let pending_ids: Vec<String> = state
        .comms
        .oversight_queue
        .iter()
        .map(|e| e.key().clone())
        .collect();
    for id in &pending_ids {
        state.comms.oversight_queue.remove(id);
        if let Some((_, resolver)) = state.comms.oversight_resolvers.remove(id) {
            let _ = resolver.send(crate::state::hubs::comm::OversightResolution::rejected());
        }
    }

    // Abort any missions paused on active escalations (e.g., budget top-up)
    let escalation_ids: Vec<String> = state
        .comms
        .escalation_resolvers
        .iter()
        .map(|e| e.key().clone())
        .collect();
    for id in &escalation_ids {
        if let Some((_, resolver)) = state.comms.escalation_resolvers.remove(id) {
            let _ = resolver.send(crate::state::hubs::comm::EscalationResolution {
                action: "abort".to_string(),
                note: Some("Killed by operator kill switch".to_string()),
                new_budget_usd: None,
                resolved_by: "kill_switch".to_string(),
            });
        }
    }

    // Mark claimed in-flight tasks as failed so they don't remain stuck in working/needs_input state
    let tasks_aborted = match sqlx::query(
        "UPDATE agent_tasks SET status = 'failed', current_receipt = 'killed_by_operator', updated_at = CURRENT_TIMESTAMP WHERE status IN ('working', 'needs_input')"
    )
    .execute(&state.resources.pool)
    .await {
        Ok(res) => res.rows_affected(),
        Err(e) => {
            tracing::error!("Failed to cancel agent_tasks during emergency kill: {}", e);
            0
        }
    };

    // Persist mutated agent states to SQLite to guarantee persistence across engine restarts
    state.save_agents().await?;

    tracing::warn!(
        "🛑 [Kill Switch] Halted {} agents, aborted {} runners, failed {} active tasks, cleared {} pending oversight entries.",
        halted,
        aborted_runners,
        tasks_aborted,
        pending_ids.len()
    );

    state.emit_event(serde_json::json!({
        "type": "engine:kill",
        "halted_agents": halted,
        "aborted_runners": aborted_runners,
        "failed_tasks": tasks_aborted,
        "cleared_oversight": pending_ids.len()
    }));

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "halted_agents": halted,
            "aborted_runners": aborted_runners,
            "failed_tasks": tasks_aborted,
            "cleared_oversight": pending_ids.len()
        })),
    ))
}

/// POST /engine/shutdown — Graceful server shutdown.
///
/// Persists all agent state to the database and then terminates the process.
/// The caller should expect the connection to drop after receiving the response.
#[tracing::instrument(skip(state), name = "governance::shutdown")]
pub async fn shutdown_engine(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    tracing::warn!("💀 [Shutdown] Engine shutdown requested by operator. Persisting state...");

    // Flush all volatile registries and buffers to SQLite before shutting down
    state.flush_all().await;

    state.emit_event(serde_json::json!({
        "type": "engine:shutdown",
        "message": "Engine shutting down. Goodbye."
    }));

    // Spawn a delayed exit so the response can be sent first
    tokio::spawn(async {
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        tracing::info!("👋 Engine process exiting.");
        std::process::exit(0);
    });

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "message": "Shutdown initiated. State persisted."
        })),
    )
}



// Metadata: [engine_control]
