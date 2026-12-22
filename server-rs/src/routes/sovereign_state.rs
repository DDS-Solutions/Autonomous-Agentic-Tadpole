//! @docs ARCHITECTURE:Gateways
//! 
//! ### AI Assist Note
//! **! Sovereign State API — Multiversal Session Tree**
//! This module implements high-fidelity logic for the Sovereign Reality layer.
//! 
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, state desynchronization, or resource exhaustion.
//! - **Telemetry Link**: Search `[sovereign_state]` in tracing logs.
//! 
//! Sovereign State API — Multiversal Session Tree
//!
//! Provides high-fidelity access to branched session history and 
//! state evolution.

use crate::error::AppError;
use crate::state::AppState;
use axum::{
    extract::{Path, State},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct AppendNodeRequest {
    pub parent_id: Option<String>,
    pub role: String,
    pub content: String,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ReplayNodeRequest {
    #[serde(default)]
    pub steering_prompt: Option<String>,
}

/// GET /v1/sovereign/missions/:mission_id/nodes/:leaf_id/history
///
/// Reconstructs the linear history for a specific branch tip.
pub async fn get_session_history(
    Path((mission_id, leaf_id)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    // Mission boundary check: ensure leaf_id belongs to mission_id
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM mission_nodes WHERE id = ?1 AND mission_id = ?2"
    )
    .bind(&leaf_id)
    .bind(&mission_id)
    .fetch_one(&state.resources.pool)
    .await
    .map_err(|e| AppError::InternalServerError(format!("Database query error: {}", e)))?;

    if count == 0 {
        return Err(AppError::NotFound(format!(
            "Leaf node '{}' not found in mission '{}'",
            leaf_id, mission_id
        )));
    }

    let history = state.traverse_session_history_sovereign(&leaf_id).await?;
    
    Ok(Json(json!({
        "status": "success",
        "history": history,
        "leaf_id": leaf_id,
        "mission_id": mission_id
    })))
}

/// GET /v1/sovereign/missions/:mission_id/leaves
///
/// Returns all leaf nodes (tips) for a specific mission.
pub async fn get_mission_leaves(
    Path(mission_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let leaves = sqlx::query(
            r#"
            SELECT id, role, content, created_at 
            FROM mission_nodes 
            WHERE mission_id = ?1 AND id NOT IN (SELECT parent_id FROM mission_nodes WHERE parent_id IS NOT NULL)
            ORDER BY created_at DESC
            "#,
        )
        .bind(&mission_id)
        .fetch_all(&state.resources.pool)
        .await
        .map_err(|e| AppError::InternalServerError(format!("Failed to fetch leaves: {}", e)))?;

    let result: Vec<_> = leaves.into_iter().map(|l| {
        use sqlx::Row;
        json!({
            "id": l.try_get::<String, _>("id").unwrap_or_default(),
            "role": l.try_get::<String, _>("role").unwrap_or_default(),
            "content": l.try_get::<String, _>("content").unwrap_or_default(),
            "created_at": l.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok()
        })
    }).collect();

    Ok(Json(json!({
        "status": "success",
        "leaves": result
    })))
}

/// POST /v1/sovereign/missions/:mission_id/nodes
///
/// Appends a new node to the session tree (creates a fork if parent_id is an ancestor).
pub async fn append_session_node(
    Path(mission_id): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AppendNodeRequest>,
) -> Result<impl IntoResponse, AppError> {
    if payload.content.len() > 65536 {
        return Err(AppError::BadRequest(
            "Node content exceeds maximum permitted size of 64KB".to_string(),
        ));
    }

    let node_id = state.append_session_node_sovereign(
        &mission_id,
        payload.parent_id,
        &payload.role,
        &payload.content,
        payload.metadata,
    ).await?;

    Ok(Json(json!({
        "status": "success",
        "node_id": node_id
    })))
}

/// POST /v1/sovereign/missions/:mission_id/nodes/:node_id/revert
///
/// Reverts the mission tip to a specific node (Time Travel).
pub async fn revert_to_node(
    Path((mission_id, node_id)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    state.revert_to_node_sovereign(&mission_id, &node_id).await?;
    
    Ok(Json(json!({
        "status": "success",
        "mission_id": mission_id,
        "active_node_id": node_id
    })))
}

/// POST /v1/sovereign/missions/:mission_id/nodes/:node_id/replay
///
/// Reconstructs the linear CAS history up to `node_id`, forks from that ancestor node,
/// and dispatches a live `AgentRunner` seeded with the reconstructed history without
/// re-invoking the LLM for prior turns.
pub async fn replay_from_node(
    principal: crate::routes::oversight::principal::OversightPrincipal,
    Path((mission_id, node_id)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ReplayNodeRequest>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.authorize_mission(Some(&mission_id))?.to_string();

    // 1. Verify target node belongs to mission_id
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM mission_nodes WHERE id = ?1 AND mission_id = ?2",
    )
    .bind(&node_id)
    .bind(&mission_id)
    .fetch_one(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?;

    if count == 0 {
        return Err(AppError::NotFound(format!(
            "Node '{}' not found in mission '{}'",
            node_id, mission_id
        )));
    }

    // 2. Resolve owning agent_id from mission_history
    let agent_id: String = sqlx::query_scalar("SELECT agent_id FROM mission_history WHERE id = ?1")
        .bind(&mission_id)
        .fetch_optional(&state.resources.pool)
        .await
        .map_err(AppError::Sqlx)?
        .ok_or_else(|| AppError::NotFound(format!("Mission '{}' not found", mission_id)))?;

    if !state.registry.agents.contains_key(&agent_id) {
        return Err(AppError::NotFound(format!(
            "Agent '{}' for mission '{}' is not registered",
            agent_id, mission_id
        )));
    }

    // 3. Reconstruct linear CAS history up to node_id
    let history_nodes = state.traverse_session_history_sovereign(&node_id).await?;
    let seed_history: Vec<String> = history_nodes
        .iter()
        .filter_map(|item| {
            let role = item.get("role")?.as_str()?.to_uppercase();
            let content = item.get("content")?.as_str()?;
            Some(format!("{}: {}", role, content))
        })
        .collect();

    let steering = payload
        .steering_prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Continue execution from this forked CAS checkpoint.");

    if steering.len() > 8192 {
        return Err(AppError::BadRequest(
            "steering_prompt exceeds maximum length of 8192 bytes".to_string(),
        ));
    }

    // 4. Check agent suspension/busy state BEFORE reverting tip or spawning; drop lock before audit `.await`
    let task_payload = crate::agent::types::TaskPayload {
        message: steering.to_string(),
        root_mission_id: Some(mission_id.clone()),
        ..Default::default()
    };

    {
        let _lifecycle = state.registry.lock_agent(&agent_id).await;
        if let Some(agent_ref) = state.registry.agents.get(&agent_id) {
            if agent_ref.health.status == "suspended" {
                return Err(AppError::BadRequest(format!(
                    "Agent '{}' is suspended and cannot execute a CAS branch replay",
                    agent_id
                )));
            }
        }
        if state.comms.active_runners.contains_key(&agent_id) {
            return Err(AppError::Conflict(format!(
                "Agent '{}' is currently busy executing another mission; wait or pause before replaying",
                agent_id
            )));
        }

        state.revert_to_node_sovereign(&mission_id, &node_id).await?;

        let runner = crate::agent::runner::AgentRunner::new(state.clone());
        let run_agent_id = agent_id.clone();
        crate::routes::agent::spawn_agent_execution(
            state.clone(),
            agent_id.clone(),
            async move {
                // Keep CAS mission_nodes strictly scoped per mission_id (parent_node_id = None on new mission)
                runner
                    .run_with_seed_history(run_agent_id, task_payload, seed_history, None)
                    .await
            },
        );
    }

    let redacted_steer = state.security.secret_redactor.redact(steering);
    let _ = state
        .security
        .audit_trail
        .record(
            &agent_id,
            Some(&mission_id),
            Some(&actor),
            "mission_node_replayed",
            &json!({
                "mission_id": mission_id,
                "replayed_from_node": node_id,
                "steering_prompt": redacted_steer,
                "triggered_by": actor
            })
            .to_string(),
        )
        .await;

    state.emit_event(json!({
        "type": "mission:replayed",
        "mission_id": mission_id,
        "agent_id": agent_id,
        "replayed_from_node": node_id
    }));

    Ok((
        axum::http::StatusCode::ACCEPTED,
        Json(json!({
            "status": "accepted",
            "agent_id": agent_id,
            "mission_id": mission_id,
            "replayed_from_node": node_id
        })),
    ))
}

// Metadata: [sovereign_state]
