//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Agent Lifecycle, Steering & Recovery Routes**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `agent_lifecycle`.
//! - **Telemetry Link**: Search `[agent_lifecycle]` in tracing logs.

use super::spawn_agent_runner;
use crate::agent::mission::get_swarm_graph;
use crate::agent::persistence::update_and_persist_agent;
use crate::agent::types::{EngineAgent, TaskPayload};
use crate::error::AppError;
use crate::state::AppState;
use axum::{extract::{Path, State}, http::StatusCode, response::IntoResponse, Json};
use std::sync::Arc;

/// POST /agents/:id/pause
#[tracing::instrument(skip(state), fields(agent_id = %agent_id), name = "agent_registry::pause")]
pub async fn pause_agent(
    Path(agent_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let _lifecycle = state.registry.lock_agent(&agent_id).await;

    update_and_persist_agent(&state, &agent_id, |agent| {
        agent.pause();
    }).await?;

    // Zombie Task Termination
    if let Some((_, abort_handle)) = state.comms.active_runners.remove(&agent_id) {
        tracing::info!("🛑 [Gateway] Aborting active runner for suspended agent: {}", agent_id);
        abort_handle.abort();
    }
    if let Some(mission_id) = state
        .registry
        .agents
        .get(&agent_id)
        .and_then(|a| a.state.active_mission.as_ref().and_then(|m| m.get("id")).and_then(|v| v.as_str()).map(ToString::to_string))
    {
        if let Some((_, mh)) = state.comms.mission_handles.remove(&mission_id) {
            mh.abort();
        }
    }

    Ok(Json(serde_json::json!({ "status": "ok" })))
}


/// POST /agents/:id/resume
#[tracing::instrument(skip(state), fields(agent_id = %agent_id), name = "agent_registry::resume")]
pub async fn resume_agent(
    Path(agent_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let _lifecycle = state.registry.lock_agent(&agent_id).await;

    update_and_persist_agent(&state, &agent_id, |agent| {
        agent.resume();
    }).await?;

    Ok(Json(serde_json::json!({ "status": "ok" })))
}

#[derive(serde::Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct SteerAgentPayload {
    pub message: String,
    #[serde(default)]
    pub priority: Option<String>,
}

const MAX_STEERING_QUEUE_LEN: usize = 16;
const MAX_STEERING_MESSAGE_BYTES: usize = 8 * 1024;

/// POST /v1/agents/{id}/steer
///
/// Enqueues a non-destructive live steering directive for an active agent runner.
/// The directive is drained and injected at the top of the agent's next reasoning turn.
#[tracing::instrument(
    skip(principal, state, payload),
    fields(agent_id = %agent_id, operator = %principal.id),
    name = "agent_gateway::steer"
)]
pub async fn steer_agent(
    principal: crate::routes::oversight::principal::OversightPrincipal,
    Path(agent_id): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SteerAgentPayload>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.ensure_authenticated()?.to_string();
    let message = payload.message.trim();
    if message.is_empty() {
        return Err(AppError::BadRequest(
            "Steering message cannot be empty".to_string(),
        ));
    }
    if message.len() > MAX_STEERING_MESSAGE_BYTES {
        return Err(AppError::BadRequest(format!(
            "Steering message exceeds maximum size of {} bytes",
            MAX_STEERING_MESSAGE_BYTES
        )));
    }
    let priority = payload
        .priority
        .as_deref()
        .unwrap_or("normal")
        .trim()
        .to_lowercase();
    if !matches!(priority.as_str(), "normal" | "urgent") {
        return Err(AppError::BadRequest(
            "Steering priority must be 'normal' or 'urgent'".to_string(),
        ));
    }

    if !state.registry.agents.contains_key(&agent_id) {
        return Err(AppError::NotFound(format!("Agent '{}' not found", agent_id)));
    }
    if !state.comms.active_runners.contains_key(&agent_id) {
        return Err(AppError::Conflict(format!(
            "Agent '{}' is not currently executing an active mission",
            agent_id
        )));
    }

    let queued_len = {
        let mut queue = state
            .comms
            .steering_queues
            .entry(agent_id.clone())
            .or_default();
        if queue.len() >= MAX_STEERING_QUEUE_LEN {
            return Err(AppError::Conflict(format!(
                "Steering queue for agent '{}' is full (max {} directives)",
                agent_id, MAX_STEERING_QUEUE_LEN
            )));
        }
        queue.push_back(crate::state::hubs::comm::SteeringDirective {
            id: uuid::Uuid::new_v4().to_string(),
            message: message.to_string(),
            priority: priority.clone(),
            issued_by: actor.clone(),
            created_at: chrono::Utc::now(),
        });
        queue.len()
    };

    let redacted_msg = state.security.secret_redactor.redact(message);
    let _ = state
        .security
        .audit_trail
        .record(
            &agent_id,
            None,
            Some(&actor),
            "agent_steered",
            &serde_json::json!({
                "agent_id": agent_id,
                "priority": priority,
                "message": redacted_msg,
                "submitted_by": actor
            })
            .to_string(),
        )
        .await;

    state.emit_event(serde_json::json!({
        "type": "agent:steered",
        "agent_id": agent_id,
        "priority": priority,
        "message": redacted_msg,
        "queued": queued_len
    }));

    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "status": "queued",
            "agent_id": agent_id,
            "queued": queued_len
        })),
    ))
}


/// POST /agents/:id/reset
///
/// @docs API_REFERENCE:ResetAgent
/// Resets an agent's failure count and returns it to idle status.
/// Used to clear "Self-heal cooldowns" after configuration fixes.
#[tracing::instrument(skip(state), fields(agent_id = %agent_id), name = "agent_registry::reset")]
pub async fn reset_agent(
    Path(agent_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let _lifecycle = state.registry.lock_agent(&agent_id).await;

    update_and_persist_agent(&state, &agent_id, |agent| {
        agent.reset();
    }).await?;

    // Zombie Task Termination on Reset
    if let Some((_, abort_handle)) = state.comms.active_runners.remove(&agent_id) {
        tracing::info!("🛑 [Gateway] Aborting specific runner for reset agent: {}", agent_id);
        abort_handle.abort();
    }
    if let Some(mission_id) = state
        .registry
        .agents
        .get(&agent_id)
        .and_then(|a| a.state.active_mission.as_ref().and_then(|m| m.get("id")).and_then(|v| v.as_str()).map(ToString::to_string))
    {
        if let Some((_, mh)) = state.comms.mission_handles.remove(&mission_id) {
            mh.abort();
        }
    }

    Ok(Json(
        serde_json::json!({ "status": "ok", "message": "Failure count reset and tasks terminated." }),
    ))
}


/// POST /agents/:id/mission
///
/// Synchronizes a mission objective to an agent's active mission state.
#[tracing::instrument(skip(state, mission), fields(agent_id = %id), name = "agent_registry::sync_mission")]
pub async fn sync_mission(
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(mission): Json<serde_json::Value>,
) -> Result<impl IntoResponse, AppError> {
    let _lifecycle = state.registry.lock_agent(&id).await;

    update_and_persist_agent(&state, &id, |agent| {
        agent.set_mission(mission);
    }).await?;

    Ok(Json(serde_json::json!({ "status": "ok" })))
}


/// GET /v1/agents/graph
///
/// Retrieves the complete knowledge graph of agents, missions, and their
/// relationships for real-time visualization in the dashboard.
pub async fn get_swarm_graph_handler(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let graph = get_swarm_graph(&state)
        .await?;
    Ok(Json(graph))
}

/// Scans the database on startup and resumes runners for agents found in an active ("busy") state.
pub async fn recover_active_agents(state: Arc<AppState>) {
    use futures::StreamExt;

    let agents: Vec<EngineAgent> = state
        .registry
        .agents
        .iter()
        .map(|kv| kv.value().clone())
        .collect();

    let busy_agents: Vec<_> = agents
        .into_iter()
        .filter(|a| a.health.status == "busy" || a.health.status == "working")
        .collect();

    if busy_agents.is_empty() {
        return;
    }

    futures::stream::iter(busy_agents)
        .for_each_concurrent(8, |agent| {
            let state = state.clone();
            async move {
                if let Some(task) = agent.state.current_task.clone() {
                    let is_ephemeral_status = task.starts_with("Executing tool:")
                        || task.starts_with("Consulting intelligence")
                        || task.starts_with("Evaluating mutation")
                        || task.trim().is_empty();

                    if !is_ephemeral_status {
                        let agent_id = agent.identity.id.clone();
                        let cluster_id = agent
                            .state
                            .active_mission
                            .as_ref()
                            .and_then(|m| m.get("id"))
                            .and_then(|id| id.as_str())
                            .map(|s| s.to_string());

                        tracing::info!(
                            "🔄 [State Recovery] Recovering active agent {} for task: {}",
                            agent_id,
                            task
                        );

                        let payload = TaskPayload {
                            message: task,
                            cluster_id,
                            ..Default::default()
                        };

                        let _lifecycle = state.registry.lock_agent(&agent_id).await;
                        if state.registry.agents.contains_key(&agent_id) && !state.comms.active_runners.contains_key(&agent_id) {
                            spawn_agent_runner(state.clone(), agent_id.clone(), payload);
                        }
                    } else {
                        // Reset to idle since task is ephemeral progress status or empty.
                        reset_agent_to_idle(&state, &agent.identity.id).await;
                    }
                } else {
                    reset_agent_to_idle(&state, &agent.identity.id).await;
                }
            }
        })
        .await;
}

/// Helper to reset an agent to idle and persist the updated state.
async fn reset_agent_to_idle(state: &Arc<AppState>, aid: &str) {
    let _lifecycle = state.registry.lock_agent(aid).await;
    let mut clone = state.registry.agents.get(aid).map(|e| e.value().clone());

    if let Some(ref mut a) = clone {
        a.health.status = "idle".to_string();
        match crate::agent::persistence::save_agent_db(&state.resources.pool, a).await {
            Ok(new_ver) => {
                a.version = new_ver;
                if let Some(mut entry) = state.registry.agents.get_mut(aid) {
                    *entry = a.clone();
                }
            }
            Err(e) => {
                tracing::error!(
                    "❌ [State Recovery] Failed to reset agent {} to idle: {}. Memory NOT modified.",
                    aid, e
                );
            }
        }
    }
}

// Metadata: [agent_lifecycle]
