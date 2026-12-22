//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Structured Escalations Subsystem**: Exposes Overlord-facing escalation briefs
//! (`verifier_disagreement`, `file_lease_conflict`, `doom_loop`, `budget_envelope`)
//! with OCC resolution transitions, Admin-gated budget top-ups propagating live to
//! active `RunContext.budget_limit_micro_usd` + `mission_history` + `budget_guard`,
//! and Merkle-audited resolutions.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Escalation replay conflict (409), Admin scope required on top-up (403),
//!   or invalid top-up amount (400).
//! - **Telemetry Link**: Search `[escalations]` in tracing logs.
//! - **Trace Scope**: `server-rs::routes::oversight::escalations`

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::error::AppError;
use crate::routes::oversight::principal::{validate_identifier, OversightPrincipal};
use crate::state::hubs::comm::EscalationResolution;
use crate::state::AppState;

const MAX_BUDGET_TOP_UP_USD: f64 = 10_000.0;

#[derive(Deserialize, Debug, Default)]
pub struct ListEscalationsQuery {
    pub status: Option<String>,
    pub mission_id: Option<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct EscalationView {
    pub id: String,
    pub mission_id: String,
    pub agent_id: String,
    pub reason: String,
    pub summary: String,
    pub recommended_action: Option<String>,
    pub status: String,
    pub resolution_action: Option<String>,
    pub resolution_notes: Option<String>,
    pub created_at: String,
    pub resolved_at: Option<String>,
    pub resolved_by: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ResolveEscalationPayload {
    pub action: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub top_up_usd: Option<f64>,
}

/// GET /v1/oversight/escalations
#[tracing::instrument(skip(state), name = "oversight::list_escalations")]
pub async fn list_escalations(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ListEscalationsQuery>,
) -> Result<impl IntoResponse, AppError> {
    let status_filter = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mission_filter = query
        .mission_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let rows = match (status_filter, mission_filter) {
        (Some(st), Some(mid)) => {
            sqlx::query(
                "SELECT id, mission_id, agent_id, kind, evidence_json, status, \
                 resolution, resolution_note, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', created_at) as created_at_iso, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', resolved_at) as resolved_at_iso, \
                 resolved_by \
                 FROM oversight_escalations \
                 WHERE status = ?1 AND mission_id = ?2 \
                 ORDER BY created_at DESC LIMIT 100",
            )
            .bind(st)
            .bind(mid)
            .fetch_all(&state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?
        }
        (Some(st), None) => {
            sqlx::query(
                "SELECT id, mission_id, agent_id, kind, evidence_json, status, \
                 resolution, resolution_note, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', created_at) as created_at_iso, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', resolved_at) as resolved_at_iso, \
                 resolved_by \
                 FROM oversight_escalations \
                 WHERE status = ?1 \
                 ORDER BY created_at DESC LIMIT 100",
            )
            .bind(st)
            .fetch_all(&state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?
        }
        (None, Some(mid)) => {
            sqlx::query(
                "SELECT id, mission_id, agent_id, kind, evidence_json, status, \
                 resolution, resolution_note, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', created_at) as created_at_iso, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', resolved_at) as resolved_at_iso, \
                 resolved_by \
                 FROM oversight_escalations \
                 WHERE mission_id = ?1 \
                 ORDER BY created_at DESC LIMIT 100",
            )
            .bind(mid)
            .fetch_all(&state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?
        }
        (None, None) => {
            sqlx::query(
                "SELECT id, mission_id, agent_id, kind, evidence_json, status, \
                 resolution, resolution_note, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', created_at) as created_at_iso, \
                 strftime('%Y-%m-%dT%H:%M:%SZ', resolved_at) as resolved_at_iso, \
                 resolved_by \
                 FROM oversight_escalations \
                 ORDER BY created_at DESC LIMIT 100",
            )
            .fetch_all(&state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?
        }
    };

    let mut escalations = Vec::with_capacity(rows.len());
    for row in rows {
        let evidence_raw: String = row.try_get("evidence_json").unwrap_or_else(|_| "{}".to_string());
        let evidence: serde_json::Value = serde_json::from_str(&evidence_raw).unwrap_or_default();
        let summary = evidence
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or(&evidence_raw)
            .to_string();
        let recommended_action = evidence
            .get("recommended_action")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);

        escalations.push(EscalationView {
            id: row.try_get("id").map_err(AppError::Sqlx)?,
            mission_id: row.try_get("mission_id").map_err(AppError::Sqlx)?,
            agent_id: row.try_get("agent_id").map_err(AppError::Sqlx)?,
            reason: row.try_get("kind").map_err(AppError::Sqlx)?,
            summary,
            recommended_action,
            status: row.try_get("status").map_err(AppError::Sqlx)?,
            resolution_action: row.try_get("resolution").ok(),
            resolution_notes: row.try_get("resolution_note").ok(),
            created_at: row
                .try_get::<Option<String>, _>("created_at_iso")
                .ok()
                .flatten()
                .unwrap_or_default(),
            resolved_at: row.try_get("resolved_at_iso").ok(),
            resolved_by: row.try_get("resolved_by").ok(),
        });
    }

    Ok(Json(json!({ "escalations": escalations })))
}

/// POST /v1/oversight/escalations/{id}/resolve
#[tracing::instrument(
    skip(principal, state, payload),
    fields(escalation_id = %escalation_id, operator = %principal.id),
    name = "oversight::resolve_escalation"
)]
pub async fn resolve_escalation(
    principal: OversightPrincipal,
    Path(escalation_id): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ResolveEscalationPayload>,
) -> Result<impl IntoResponse, AppError> {
    let validated_id = validate_identifier(&escalation_id, "id")?;
    let action = payload.action.trim().to_lowercase();
    if !matches!(
        action.as_str(),
        "resume" | "abort" | "top_up_budget" | "reassign"
    ) {
        return Err(AppError::BadRequest(format!(
            "Invalid escalation resolution action '{}': expected resume, abort, top_up_budget, or reassign",
            payload.action
        )));
    }

    let row = sqlx::query(
        "SELECT mission_id, agent_id, kind, status FROM oversight_escalations WHERE id = ?1",
    )
    .bind(&validated_id)
    .fetch_optional(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?
    .ok_or_else(|| {
        AppError::NotFound(format!("Escalation '{}' not found", validated_id))
    })?;

    let mission_id: String = row.try_get("mission_id").map_err(AppError::Sqlx)?;
    let agent_id: String = row.try_get("agent_id").map_err(AppError::Sqlx)?;
    let reason: String = row.try_get("kind").map_err(AppError::Sqlx)?;
    let status: String = row.try_get("status").map_err(AppError::Sqlx)?;

    if status != "open" {
        return Err(AppError::Conflict(format!(
            "Escalation '{}' is already '{}'",
            validated_id, status
        )));
    }

    let actor = principal.authorize_mission(Some(&mission_id))?.to_string();

    // SEC: Validate Admin scope & financial bounds BEFORE mutating any state
    let validated_top_up: Option<f64> = if action == "top_up_budget" {
        principal.authorize_global()?;
        let amount = payload.top_up_usd.ok_or_else(|| {
            AppError::BadRequest("top_up_usd is required for action 'top_up_budget'".to_string())
        })?;
        if !amount.is_finite() || amount <= 0.0 || amount > MAX_BUDGET_TOP_UP_USD {
            return Err(AppError::BadRequest(format!(
                "top_up_usd must be finite and between 0 and {}",
                MAX_BUDGET_TOP_UP_USD
            )));
        }
        Some(amount)
    } else {
        None
    };

    let redacted_notes = payload
        .notes
        .as_deref()
        .map(|n| state.security.secret_redactor.redact(n));

    // H-2: Atomic single-transaction OCC guard BEFORE mutating mission budget or live state
    let mut tx = state
        .resources
        .pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(AppError::Sqlx)?;

    let updated = sqlx::query(
        "UPDATE oversight_escalations \
         SET status = 'resolved', resolution = ?1, resolution_note = ?2, \
             resolved_at = CURRENT_TIMESTAMP, resolved_by = ?3 \
         WHERE id = ?4 AND status = 'open'",
    )
    .bind(&action)
    .bind(&redacted_notes)
    .bind(&actor)
    .bind(&validated_id)
    .execute(&mut *tx)
    .await
    .map_err(AppError::Sqlx)?;

    if updated.rows_affected() == 0 {
        return Err(AppError::Conflict(format!(
            "Escalation '{}' was already resolved by another operator",
            validated_id
        )));
    }

    let mut new_budget_usd: Option<f64> = None;
    if let Some(amount) = validated_top_up {
        let current_budget: f64 = sqlx::query_scalar(
            "SELECT COALESCE(budget_usd, 0.0) FROM mission_history WHERE id = ?1",
        )
        .bind(&mission_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(AppError::Sqlx)?
        .unwrap_or(0.0);

        let updated_budget = (current_budget + amount).max(amount);
        sqlx::query("UPDATE mission_history SET budget_usd = ?1 WHERE id = ?2")
            .bind(updated_budget)
            .bind(&mission_id)
            .execute(&mut *tx)
            .await
            .map_err(AppError::Sqlx)?;
        new_budget_usd = Some(updated_budget);
    }

    tx.commit().await.map_err(AppError::Sqlx)?;

    // Propagate committed top-up to budget_guard and live RunContext ONLY after OCC commit
    if let Some(updated_budget) = new_budget_usd {
        let _ = state
            .security
            .budget_guard
            .update_mission_quota(&mission_id, updated_budget, None)
            .await;

        if let Some(mut ctx) = state.comms.mission_contexts.get_mut(&mission_id) {
            ctx.budget_usd = updated_budget;
            ctx.budget_limit_usd = updated_budget;
            ctx.budget_limit_micro_usd.store(
                (updated_budget * 1_000_000.0).round() as u64,
                Ordering::SeqCst,
            );
        }
    }

    // Wake any paused runner awaiting this escalation
    if let Some((_, tx)) = state.comms.escalation_resolvers.remove(&validated_id) {
        let _ = tx.send(EscalationResolution {
            action: action.clone(),
            note: payload.notes.clone(),
            new_budget_usd: new_budget_usd.or(payload.top_up_usd),
            resolved_by: actor.clone(),
        });
    }

    let _ = state
        .security
        .audit_trail
        .record(
            &agent_id,
            Some(&mission_id),
            Some(&actor),
            "escalation_resolved",
            &json!({
                "escalation_id": validated_id,
                "reason": reason,
                "action": action,
                "new_budget_usd": new_budget_usd,
                "notes": redacted_notes,
                "resolved_by": actor
            })
            .to_string(),
        )
        .await;

    state.emit_event(json!({
        "type": "oversight:escalation_resolved",
        "id": validated_id,
        "mission_id": mission_id,
        "agent_id": agent_id,
        "action": action,
        "new_budget_usd": new_budget_usd
    }));

    Ok((
        StatusCode::OK,
        Json(json!({
            "status": "resolved",
            "id": validated_id,
            "action": action,
            "new_budget_usd": new_budget_usd
        })),
    ))
}

// Metadata: [escalations]
