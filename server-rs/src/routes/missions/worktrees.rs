//! @docs ARCHITECTURE:Storage
//!
//! ### AI Assist Note
//! **Worktree Proposal Merge Gate Routes**: Exposes isolated Git worktree diff
//! proposals for human inspection, Admin-gated atomic merges into repository `HEAD`
//! (serialized via `worktree_merge_lock` + OCC status transitions + Merkle audit),
//! and Operator-gated branch discards.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Dirty main repository (409), merge conflict (409), Admin scope
//!   required (403), or already-resolved proposal replay (409).
//! - **Telemetry Link**: Search `[worktrees]` in tracing logs.
//! - **Trace Scope**: `server-rs::routes::missions::worktrees`

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::Serialize;
use serde_json::json;
use sqlx::Row;
use std::path::PathBuf;
use std::sync::Arc;

use crate::adapter::worktree::WorktreeSandbox;
use crate::error::AppError;
use crate::routes::oversight::principal::{validate_identifier, OversightPrincipal};
use crate::state::AppState;

#[derive(Debug, Serialize, Clone)]
pub struct WorktreeProposalView {
    pub id: String,
    pub mission_id: String,
    pub agent_id: String,
    pub branch_name: String,
    pub base_ref: String,
    pub worktree_path: String,
    pub status: String,
    pub diff_hash: String,
    pub files_changed: i64,
    pub additions: i64,
    pub deletions: i64,
    pub diff_preview: Option<String>,
    pub created_at: String,
    pub resolved_at: Option<String>,
    pub resolved_by: Option<String>,
}

/// GET /v1/missions/{id}/worktrees
///
/// Lists worktree diff proposals for a specific mission (or across all missions when `id` is `"all"`).
#[tracing::instrument(skip(state), fields(mission_id = %mission_id), name = "missions::list_worktree_proposals")]
pub async fn list_worktree_proposals(
    Path(mission_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let trimmed = mission_id.trim();
    let rows = if trimmed == "all" || trimmed == "*" {
        sqlx::query(
            "SELECT id, mission_id, agent_id, branch_name, base_commit, worktree_path, status, \
             diff_sha256, files_changed, insertions, deletions, diff_preview, \
             strftime('%Y-%m-%dT%H:%M:%SZ', created_at) as created_at_iso, \
             strftime('%Y-%m-%dT%H:%M:%SZ', resolved_at) as resolved_at_iso, \
             resolved_by \
             FROM worktree_proposals \
             ORDER BY created_at DESC LIMIT 50",
        )
        .fetch_all(&state.resources.pool)
        .await
        .map_err(AppError::Sqlx)?
    } else {
        sqlx::query(
            "SELECT id, mission_id, agent_id, branch_name, base_commit, worktree_path, status, \
             diff_sha256, files_changed, insertions, deletions, diff_preview, \
             strftime('%Y-%m-%dT%H:%M:%SZ', created_at) as created_at_iso, \
             strftime('%Y-%m-%dT%H:%M:%SZ', resolved_at) as resolved_at_iso, \
             resolved_by \
             FROM worktree_proposals \
             WHERE mission_id = ? \
             ORDER BY created_at DESC LIMIT 50",
        )
        .bind(trimmed)
        .fetch_all(&state.resources.pool)
        .await
        .map_err(AppError::Sqlx)?
    };

    let mut proposals = Vec::with_capacity(rows.len());
    for row in rows {
        proposals.push(WorktreeProposalView {
            id: row.try_get("id").map_err(AppError::Sqlx)?,
            mission_id: row.try_get("mission_id").map_err(AppError::Sqlx)?,
            agent_id: row.try_get("agent_id").map_err(AppError::Sqlx)?,
            branch_name: row.try_get("branch_name").map_err(AppError::Sqlx)?,
            base_ref: row.try_get("base_commit").map_err(AppError::Sqlx)?,
            worktree_path: row.try_get("worktree_path").map_err(AppError::Sqlx)?,
            status: row.try_get("status").map_err(AppError::Sqlx)?,
            diff_hash: row.try_get("diff_sha256").map_err(AppError::Sqlx)?,
            files_changed: row.try_get("files_changed").map_err(AppError::Sqlx)?,
            additions: row.try_get("insertions").map_err(AppError::Sqlx)?,
            deletions: row.try_get("deletions").map_err(AppError::Sqlx)?,
            diff_preview: row.try_get("diff_preview").ok(),
            created_at: row
                .try_get::<Option<String>, _>("created_at_iso")
                .ok()
                .flatten()
                .unwrap_or_default(),
            resolved_at: row.try_get("resolved_at_iso").ok(),
            resolved_by: row.try_get("resolved_by").ok(),
        });
    }

    Ok(Json(json!({ "proposals": proposals })))
}

/// POST /v1/missions/{id}/worktrees/{proposal_id}/merge
///
/// Atomically merges an isolated worktree proposal branch into repository HEAD.
/// Requires `Admin` scope (`authorize_global`), clean working tree, and OCC open status.
#[tracing::instrument(
    skip(principal, state),
    fields(mission_id = %mission_id, proposal_id = %proposal_id, operator = %principal.id),
    name = "missions::merge_worktree_proposal"
)]
pub async fn merge_worktree_proposal(
    principal: OversightPrincipal,
    Path((mission_id, proposal_id)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.authorize_global()?.to_string();
    let validated_proposal_id = validate_identifier(&proposal_id, "proposal_id")?;

    // H-4: Hold worktree_merge_lock across status check, Git merge, and DB OCC update
    // so concurrent discard / reaper sweeps cannot race with HEAD mutation.
    let _merge_guard = state.resources.worktree_merge_lock.lock().await;

    let row = sqlx::query(
        "SELECT mission_id, agent_id, branch_name, base_commit, worktree_path, status, diff_sha256 \
         FROM worktree_proposals WHERE id = ?1 AND mission_id = ?2",
    )
    .bind(&validated_proposal_id)
    .bind(&mission_id)
    .fetch_optional(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?
    .ok_or_else(|| {
        AppError::NotFound(format!(
            "Worktree proposal '{}' not found for mission '{}'",
            validated_proposal_id, mission_id
        ))
    })?;

    let status: String = row.try_get("status").map_err(AppError::Sqlx)?;
    if status != "open" {
        return Err(AppError::Conflict(format!(
            "Worktree proposal '{}' is already '{}'",
            validated_proposal_id, status
        )));
    }

    let agent_id: String = row.try_get("agent_id").map_err(AppError::Sqlx)?;
    let branch_name: String = row.try_get("branch_name").map_err(AppError::Sqlx)?;
    let base_ref: String = row.try_get("base_commit").map_err(AppError::Sqlx)?;
    let worktree_path: String = row.try_get("worktree_path").map_err(AppError::Sqlx)?;
    let diff_hash: String = row.try_get("diff_sha256").map_err(AppError::Sqlx)?;

    let sandbox = WorktreeSandbox {
        repo_root: state.base_dir.clone(),
        worktree_path: PathBuf::from(&worktree_path),
        branch_name: branch_name.clone(),
        base_ref,
        git_bin: state
            .resources
            .git_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("git")),
    };

    let merged_commit = sandbox
        .merge_into_head_with_guard(&validated_proposal_id)
        .await?;

    let updated = sqlx::query(
        "UPDATE worktree_proposals \
         SET status = 'merged', resolved_at = CURRENT_TIMESTAMP, resolved_by = ?1 \
         WHERE id = ?2 AND status = 'open'",
    )
    .bind(&actor)
    .bind(&validated_proposal_id)
    .execute(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?;
    drop(_merge_guard);

    if updated.rows_affected() == 0 {
        return Err(AppError::Conflict(format!(
            "Worktree proposal '{}' was already resolved by another operator",
            validated_proposal_id
        )));
    }

    let audit_params = json!({
        "proposal_id": validated_proposal_id,
        "mission_id": mission_id,
        "agent_id": agent_id,
        "branch_name": branch_name,
        "diff_hash": diff_hash,
        "merged_commit": merged_commit,
        "merged_by": actor
    });
    let _ = state
        .security
        .audit_trail
        .record(
            &agent_id,
            Some(&mission_id),
            Some(&actor),
            "worktree_proposal_merged",
            &audit_params.to_string(),
        )
        .await;

    state.emit_event(json!({
        "type": "worktree:merged",
        "proposal_id": validated_proposal_id,
        "mission_id": mission_id,
        "branch_name": branch_name,
        "merged_commit": merged_commit
    }));

    Ok((
        StatusCode::OK,
        Json(json!({
            "status": "merged",
            "proposal_id": validated_proposal_id,
            "merged_commit": merged_commit
        })),
    ))
}

/// POST /v1/missions/{id}/worktrees/{proposal_id}/discard
///
/// Discards an open worktree proposal and deletes its temporary worktree + branch.
#[tracing::instrument(
    skip(principal, state),
    fields(mission_id = %mission_id, proposal_id = %proposal_id, operator = %principal.id),
    name = "missions::discard_worktree_proposal"
)]
pub async fn discard_worktree_proposal(
    principal: OversightPrincipal,
    Path((mission_id, proposal_id)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let actor = principal.authorize_mission(Some(&mission_id))?.to_string();
    let validated_proposal_id = validate_identifier(&proposal_id, "proposal_id")?;

    // H-4: Serialize discard against merge_worktree_proposal via worktree_merge_lock
    let _merge_guard = state.resources.worktree_merge_lock.lock().await;

    let row = sqlx::query(
        "SELECT agent_id, branch_name, worktree_path, status \
         FROM worktree_proposals WHERE id = ?1 AND mission_id = ?2",
    )
    .bind(&validated_proposal_id)
    .bind(&mission_id)
    .fetch_optional(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?
    .ok_or_else(|| {
        AppError::NotFound(format!(
            "Worktree proposal '{}' not found for mission '{}'",
            validated_proposal_id, mission_id
        ))
    })?;

    let status: String = row.try_get("status").map_err(AppError::Sqlx)?;
    if status != "open" {
        return Err(AppError::Conflict(format!(
            "Worktree proposal '{}' is already '{}'",
            validated_proposal_id, status
        )));
    }

    let agent_id: String = row.try_get("agent_id").map_err(AppError::Sqlx)?;
    let branch_name: String = row.try_get("branch_name").map_err(AppError::Sqlx)?;
    let worktree_path: String = row.try_get("worktree_path").map_err(AppError::Sqlx)?;

    let updated = sqlx::query(
        "UPDATE worktree_proposals \
         SET status = 'discarded', resolved_at = CURRENT_TIMESTAMP, resolved_by = ?1 \
         WHERE id = ?2 AND status = 'open'",
    )
    .bind(&actor)
    .bind(&validated_proposal_id)
    .execute(&state.resources.pool)
    .await
    .map_err(AppError::Sqlx)?;

    if updated.rows_affected() == 0 {
        return Err(AppError::Conflict(format!(
            "Worktree proposal '{}' was already resolved",
            validated_proposal_id
        )));
    }

    let repo_root = state.base_dir.clone();
    let wt_path = PathBuf::from(&worktree_path);
    let br_name = branch_name.clone();
    let git_bin = state.resources.git_path.clone();
    let _ = tokio::task::spawn_blocking(move || {
        WorktreeSandbox::cleanup_paths(&repo_root, &wt_path, &br_name, git_bin.as_deref());
    })
    .await;
    drop(_merge_guard);

    let _ = state
        .security
        .audit_trail
        .record(
            &agent_id,
            Some(&mission_id),
            Some(&actor),
            "worktree_proposal_discarded",
            &json!({
                "proposal_id": validated_proposal_id,
                "mission_id": mission_id,
                "branch_name": branch_name,
                "discarded_by": actor
            })
            .to_string(),
        )
        .await;

    state.emit_event(json!({
        "type": "worktree:discarded",
        "proposal_id": validated_proposal_id,
        "mission_id": mission_id,
        "branch_name": branch_name
    }));

    Ok((
        StatusCode::OK,
        Json(json!({
            "status": "discarded",
            "proposal_id": validated_proposal_id
        })),
    ))
}

// Metadata: [worktrees]
