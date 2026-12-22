//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Policies Subsystem**: Governs declarative permission policies for tools across agents,
//! maintaining atomic deduplication in SQLite and synchronized in-memory caching.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Database permission write failure, cache refresh contention, or duplicate policy key.
//! - **Telemetry Link**: Search for `[policies]` in tracing logs.
//! - **Trace Scope**: `server-rs::routes::oversight::policies`

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use std::sync::Arc;

use crate::error::AppError;
use crate::routes::oversight::principal::{validate_identifier, OversightPrincipal};
use crate::security::permissions::{PolicyEvalContext, PolicyRuleRecord};
use crate::state::AppState;

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PolicyMode {
    Allow,
    Deny,
    Prompt,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct UpdatePolicyPayload {
    pub tool_name: String,
    #[serde(default)]
    pub agent_id: Option<String>,
    pub mode: PolicyMode,
}

/// GET /v1/oversight/security/policies
#[tracing::instrument(skip(state), name = "governance::get_policies")]
pub async fn get_policies(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let rows = sqlx::query(
        "SELECT tool_name, agent_id, mode FROM permission_policies ORDER BY tool_name ASC, agent_id ASC",
    )
    .fetch_all(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?;

    let mut policies = Vec::with_capacity(rows.len());
    for row in rows {
        let name: String = row.try_get("tool_name").map_err(AppError::Sqlx)?;
        let agent_id: Option<String> = row
            .try_get::<Option<String>, _>("agent_id")
            .map_err(AppError::Sqlx)?
            .filter(|id| !id.trim().is_empty());
        let mode: String = row.try_get("mode").map_err(AppError::Sqlx)?;
        policies.push(json!({
            "tool_name": name,
            "agent_id": agent_id,
            "mode": mode
        }));
    }

    Ok(Json(policies))
}

/// PUT /v1/oversight/security/policies
///
/// Atomically upserts a tool permission policy (properly deduplicating global `agent_id IS NULL`
/// policies in SQLite) and records the policy change in the tamper-evident audit ledger.
#[tracing::instrument(
    skip(principal, state, payload),
    fields(tool_name = %payload.tool_name, operator_id = %principal.id),
    name = "governance::update_policy"
)]
pub async fn update_policy(
    principal: OversightPrincipal,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdatePolicyPayload>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.authorize_global()?.to_string();
    let validated_tool_name = validate_identifier(&payload.tool_name, "tool_name")?;
    let normalized_agent_id = match payload.agent_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_identifier(raw, "agent_id")?),
        _ => None,
    };

    let mode_str = match payload.mode {
        PolicyMode::Allow => "allow",
        PolicyMode::Deny => "deny",
        PolicyMode::Prompt => "prompt",
    };

    let mut tx = state.resources.pool.begin().await.map_err(AppError::Sqlx)?;

    if let Some(ref agent_id) = normalized_agent_id {
        sqlx::query(
            "INSERT INTO permission_policies (tool_name, agent_id, mode, updated_at) VALUES (?, ?, ?, CURRENT_TIMESTAMP) \
             ON CONFLICT(tool_name, agent_id) DO UPDATE SET mode = excluded.mode, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(&validated_tool_name)
        .bind(agent_id)
        .bind(mode_str)
        .execute(&mut *tx)
        .await
        .map_err(AppError::Sqlx)?;
    } else {
        // SQLite treats NULL != NULL in UNIQUE(tool_name, agent_id), so we atomically
        // remove existing global row(s) for `tool_name` inside the transaction before inserting.
        sqlx::query(
            "DELETE FROM permission_policies WHERE tool_name = ? AND (agent_id IS NULL OR agent_id = '')",
        )
        .bind(&validated_tool_name)
        .execute(&mut *tx)
        .await
        .map_err(AppError::Sqlx)?;

        sqlx::query(
            "INSERT INTO permission_policies (tool_name, agent_id, mode, updated_at) VALUES (?, NULL, ?, CURRENT_TIMESTAMP)",
        )
        .bind(&validated_tool_name)
        .bind(mode_str)
        .execute(&mut *tx)
        .await
        .map_err(AppError::Sqlx)?;
    }

    tx.commit().await.map_err(AppError::Sqlx)?;

    state
        .security
        .permission_policy
        .refresh_cache()
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to refresh permission policy cache");
            AppError::InternalServerError("Failed to refresh permission cache".to_string())
        })?;

    let audit_params = json!({
        "tool_name": validated_tool_name,
        "agent_id": normalized_agent_id,
        "mode": mode_str,
        "updated_by": actor
    });
    state
        .security
        .audit_trail
        .record(
            "oversight",
            None,
            Some(&actor),
            "permission_policy_updated",
            &audit_params.to_string(),
        )
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to record policy change in audit trail");
            AppError::InternalServerError("Failed to record policy audit entry".to_string())
        })?;

    state.broadcast_sys(
        &format!(
            "🛡️ Security Policy Updated by {}: {} -> {}",
            actor, validated_tool_name, mode_str
        ),
        "info",
        None,
    );

    Ok((StatusCode::OK, Json(json!({ "status": "ok" }))))
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct UpsertPolicyRulePayload {
    pub id: String,
    #[serde(default = "default_rule_priority")]
    pub priority: i64,
    pub tool_pattern: String,
    #[serde(default)]
    pub path_glob: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    pub action: String,
    #[serde(default)]
    pub require_admin: bool,
    #[serde(default)]
    pub require_aletheia: bool,
    #[serde(default)]
    pub max_cost_usd: Option<f64>,
    #[serde(default = "default_rule_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub description: Option<String>,
}

fn default_rule_priority() -> i64 {
    100
}

fn default_rule_enabled() -> bool {
    true
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct SimulatePolicyPayload {
    pub tool_name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub estimated_cost_usd: Option<f64>,
}

fn validate_policy_pattern(value: &str, field: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return Err(AppError::BadRequest(format!(
            "Field '{}' must be between 1 and 256 characters",
            field
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::BadRequest(format!(
            "Field '{}' contains invalid control characters",
            field
        )));
    }
    Ok(trimmed.to_string())
}

/// GET /v1/oversight/security/policy-rules
#[tracing::instrument(skip(state), name = "governance::get_policy_rules")]
pub async fn get_policy_rules(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let rules: Vec<PolicyRuleRecord> = state
        .security
        .permission_policy
        .load_policy_rules()
        .await
        .map_err(|e| AppError::InternalServerError(format!("Failed to load policy rules: {}", e)))?;

    Ok(Json(json!({ "rules": rules })))
}

/// PUT /v1/oversight/security/policy-rules
#[tracing::instrument(
    skip(principal, state, payload),
    fields(rule_id = %payload.id, operator_id = %principal.id),
    name = "governance::upsert_policy_rule"
)]
pub async fn upsert_policy_rule(
    principal: OversightPrincipal,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpsertPolicyRulePayload>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.authorize_global()?.to_string();
    let rule_id = validate_identifier(&payload.id, "id")?;
    let tool_pattern = validate_policy_pattern(&payload.tool_pattern, "tool_pattern")?;
    let path_glob = match payload.path_glob.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_policy_pattern(raw, "path_glob")?),
        _ => None,
    };
    let agent_id = match payload.agent_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_policy_pattern(raw, "agent_id")?),
        _ => None,
    };
    let action = payload.action.trim().to_lowercase();
    if !matches!(action.as_str(), "allow" | "prompt" | "dual_control" | "deny") {
        return Err(AppError::BadRequest(format!(
            "Invalid policy action '{}': expected one of allow, prompt, dual_control, deny",
            payload.action
        )));
    }
    if let Some(cost) = payload.max_cost_usd {
        if !cost.is_finite() || cost < 0.0 || cost > 100_000.0 {
            return Err(AppError::BadRequest(
                "max_cost_usd must be a finite number between 0 and 100000".to_string(),
            ));
        }
    }
    let require_admin = payload.require_admin || action == "dual_control";
    let require_aletheia = payload.require_aletheia || action == "dual_control";

    sqlx::query(
        "INSERT INTO policy_rules \
         (id, priority, tool_pattern, path_glob, agent_id, action, require_admin, require_aletheia, max_cost_usd, enabled, description, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, CURRENT_TIMESTAMP) \
         ON CONFLICT(id) DO UPDATE SET \
         priority = excluded.priority, \
         tool_pattern = excluded.tool_pattern, \
         path_glob = excluded.path_glob, \
         agent_id = excluded.agent_id, \
         action = excluded.action, \
         require_admin = excluded.require_admin, \
         require_aletheia = excluded.require_aletheia, \
         max_cost_usd = excluded.max_cost_usd, \
         enabled = excluded.enabled, \
         description = excluded.description, \
         updated_at = CURRENT_TIMESTAMP",
    )
    .bind(&rule_id)
    .bind(payload.priority)
    .bind(&tool_pattern)
    .bind(&path_glob)
    .bind(&agent_id)
    .bind(&action)
    .bind(if require_admin { 1_i64 } else { 0_i64 })
    .bind(if require_aletheia { 1_i64 } else { 0_i64 })
    .bind(payload.max_cost_usd)
    .bind(if payload.enabled { 1_i64 } else { 0_i64 })
    .bind(&payload.description)
    .execute(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?;

    state
        .security
        .permission_policy
        .refresh_cache()
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to refresh policy rules cache");
            AppError::InternalServerError("Failed to refresh policy rules cache".to_string())
        })?;

    let audit_params = json!({
        "rule_id": rule_id,
        "priority": payload.priority,
        "tool_pattern": tool_pattern,
        "path_glob": path_glob,
        "agent_id": agent_id,
        "action": action,
        "require_admin": require_admin,
        "require_aletheia": require_aletheia,
        "enabled": payload.enabled,
        "updated_by": actor
    });
    state
        .security
        .audit_trail
        .record(
            "oversight",
            None,
            Some(&actor),
            "policy_rule_upserted",
            &audit_params.to_string(),
        )
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to record policy rule upsert in audit trail");
            AppError::InternalServerError("Failed to record policy rule audit entry".to_string())
        })?;

    Ok((StatusCode::OK, Json(json!({ "status": "ok", "id": rule_id }))))
}

/// DELETE /v1/oversight/security/policy-rules/{id}
#[tracing::instrument(
    skip(principal, state),
    fields(rule_id = %rule_id, operator_id = %principal.id),
    name = "governance::delete_policy_rule"
)]
pub async fn delete_policy_rule(
    principal: OversightPrincipal,
    Path(rule_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.authorize_global()?.to_string();
    let validated_id = validate_identifier(&rule_id, "id")?;

    let result = sqlx::query("DELETE FROM policy_rules WHERE id = ?")
        .bind(&validated_id)
        .execute(&state.resources.pool)
        .await
        .map_err(AppError::Sqlx)?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Policy rule '{}' not found",
            validated_id
        )));
    }

    state
        .security
        .permission_policy
        .refresh_cache()
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to refresh policy rules cache");
            AppError::InternalServerError("Failed to refresh policy rules cache".to_string())
        })?;

    state
        .security
        .audit_trail
        .record(
            "oversight",
            None,
            Some(&actor),
            "policy_rule_deleted",
            &json!({ "rule_id": validated_id, "deleted_by": actor }).to_string(),
        )
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to record policy rule deletion in audit trail");
            AppError::InternalServerError("Failed to record policy rule audit entry".to_string())
        })?;

    Ok((StatusCode::OK, Json(json!({ "status": "deleted", "id": validated_id }))))
}

/// POST /v1/oversight/security/policies/simulate
///
/// Zero-side-effect dry-run evaluator for declarative policy rules and permissions.
/// Accessible to ReadOnly, Operator, and Admin tokens (never writes to DB or audit ledger).
#[tracing::instrument(
    skip(state, payload),
    fields(tool_name = %payload.tool_name),
    name = "governance::simulate_policy"
)]
pub async fn simulate_policy(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SimulatePolicyPayload>,
) -> Result<impl IntoResponse, AppError> {
    let tool_name = validate_policy_pattern(&payload.tool_name, "tool_name")?;
    let eval_ctx = PolicyEvalContext {
        tool_name,
        path: payload.path.filter(|s| !s.trim().is_empty()),
        agent_id: payload.agent_id.filter(|s| !s.trim().is_empty()),
        estimated_cost_usd: payload.estimated_cost_usd,
        privacy_mode: state
            .governance
            .privacy_mode
            .load(std::sync::atomic::Ordering::Relaxed),
    };

    let result = state.security.permission_policy.evaluate(&eval_ctx).await;

    Ok(Json(json!({
        "matched_rule_id": result.matched_rule_id,
        "effective_action": result.effective_action,
        "mode": result.mode,
        "require_admin": result.require_admin,
        "require_aletheia": result.require_aletheia,
        "reason": result.reason,
        "dry_run": true
    })))
}

// Metadata: [policies]


