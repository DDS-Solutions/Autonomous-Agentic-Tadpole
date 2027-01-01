//! Conversation Continuity — Mission-driven context API
//!
//! Provides endpoints for recurring mission scheduling, long-running
//! workflows, and job lifecycle management.
//!
//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Conversation Continuity API**: Orchestrates the REST surface for
//! long-running mission context, **Job Scheduling**, and multi-step
//! **Workflow Management**. Features **Cron-Based Execution**:
//! recurring jobs rely on standard `cron` expressions for high-fidelity
//! timing. Implements **Workflow Sequencing**: coordinates the
//! execution of chained agent tasks. AI agents should verify `cron`
//! syntax and agent availability before creating/updating continuity
//! jobs to prevent runtime scheduling failures (CONT-01).
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[continuity]` in tracing logs.
//! - **Failure Path**: 400 Bad Request on invalid cron expressions,
//!   404 on missing workflow/agent IDs, or job execution stalls due to
//!   budget exhaustion or runner suspension.
//! - **Trace Scope**: `server-rs::routes::continuity`

use crate::agent::continuity::{
    scheduler::{create_job, delete_job, get_job_by_id, list_jobs, list_runs_for_job, update_job},
    types::{CreateJobRequest, UpdateJobRequest},
    workflow::WorkflowEngine,
};
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Json},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Deserialize)]
pub struct CreateWorkflowRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AddStepRequest {
    pub agent_id: String,
    pub name: String,
    pub prompt_template: String,
    pub step_order: i32,
}

// ─────────────────────────────────────────────────────────
//  GET /v1/continuity/jobs
// ─────────────────────────────────────────────────────────

/// Lists all scheduled jobs.
#[tracing::instrument(skip(state), name = "continuity::list_jobs")]
pub async fn list_jobs_handler(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let jobs = list_jobs(&state.resources.pool)
        .await?;
    Ok(Json(json!({ "jobs": jobs, "count": jobs.len() })))
}

// ─────────────────────────────────────────────────────────
//  POST /v1/continuity/jobs
// ─────────────────────────────────────────────────────────

/// Creates a new scheduled job.
#[tracing::instrument(skip(state, req), name = "continuity::create_job")]
pub async fn create_job_handler(
    State(state): State<Arc<AppState>>,
    Json(mut req): Json<CreateJobRequest>,
) -> Result<impl IntoResponse, AppError> {
    // 1. Normalize workflow_id: Treat empty or whitespace strings as None
    if let Some(ref wf) = req.workflow_id {
        if wf.trim().is_empty() {
            req.workflow_id = None;
        } else {
            req.workflow_id = Some(wf.trim().to_string());
        }
    }

    req.agent_id = req.agent_id.trim().to_string();

    // 2. Validate agent and workflow targets
    if let Some(wf_id) = req.workflow_id.as_deref() {
        let wf_exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM workflows WHERE id = ?1")
            .bind(wf_id)
            .fetch_one(&state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?
            > 0;
        if !wf_exists {
            return Err(AppError::NotFound(format!(
                "Workflow '{}' not found. Only continuity workflows can be scheduled.",
                wf_id
            )));
        }

        // If agent_id is empty for a workflow, resolve supervisor from first step or registry
        if req.agent_id.is_empty() {
            let step_agent = sqlx::query_scalar::<_, String>(
                "SELECT agent_id FROM workflow_steps WHERE workflow_id = ?1 ORDER BY step_order ASC LIMIT 1"
            )
            .bind(wf_id)
            .fetch_optional(&state.resources.pool)
            .await
            .map_err(AppError::Sqlx)?;

            if let Some(agent) = step_agent {
                req.agent_id = agent;
            } else if let Some(first_agent) = state.registry.agents.iter().next() {
                req.agent_id = first_agent.key().clone();
            } else {
                return Err(AppError::BadRequest(
                    "No agent available to supervise workflow execution".to_string(),
                ));
            }
        } else if !state.registry.agents.contains_key(&req.agent_id) {
            return Err(AppError::NotFound(format!(
                "Agent '{}' not found",
                req.agent_id
            )));
        }
    } else {
        if req.agent_id.is_empty() {
            return Err(AppError::BadRequest(
                "agent_id is required when workflow_id is not specified".to_string(),
            ));
        }
        if !state.registry.agents.contains_key(&req.agent_id) {
            return Err(AppError::NotFound(format!(
                "Agent '{}' not found",
                req.agent_id
            )));
        }
    }

    let job = create_job(&state.resources.pool, req)
        .await
        .map_err(|e| match e {
            AppError::Sqlx(sqlx::Error::Database(ref db_err))
                if db_err.is_foreign_key_violation() =>
            {
                AppError::NotFound("Referenced workflow not found".to_string())
            }
            other => other,
        })?;

    tracing::info!(
        "🕐 [Continuity] New job created: '{}' for agent '{}'",
        job.name,
        job.agent_id
    );
    state.emit_event(json!({
        "type": "engine:continuity_job_created",
        "data": job
    }));

    Ok((StatusCode::CREATED, Json(json!(job))))
}

// ─────────────────────────────────────────────────────────
//  GET /v1/continuity/jobs/:id
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state), name = "continuity::get_job")]
pub async fn get_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let job = get_job_by_id(&state.resources.pool, &job_id)
        .await?;

    match job {
        Some(j) => Ok(Json(json!(j))),
        None => Err(AppError::NotFound("Job not found".to_string())),
    }
}

// ─────────────────────────────────────────────────────────
//  PUT /v1/continuity/jobs/:id
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state, req), name = "continuity::update_job")]
pub async fn update_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
    Json(mut req): Json<UpdateJobRequest>,
) -> Result<impl IntoResponse, AppError> {
    if let Some(ref wf) = req.workflow_id {
        let trimmed = wf.trim();
        if !trimmed.is_empty() {
            let wf_exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM workflows WHERE id = ?1")
                .bind(trimmed)
                .fetch_one(&state.resources.pool)
                .await
                .map_err(AppError::Sqlx)?
                > 0;
            if !wf_exists {
                return Err(AppError::NotFound(format!(
                    "Workflow '{}' not found",
                    trimmed
                )));
            }
            req.workflow_id = Some(trimmed.to_string());
        }
    }

    let job = update_job(&state.resources.pool, &job_id, req)
        .await
        .map_err(|e| match e {
            AppError::Sqlx(sqlx::Error::Database(ref db_err))
                if db_err.is_foreign_key_violation() =>
            {
                AppError::NotFound("Referenced workflow not found".to_string())
            }
            other => other,
        })?;
    Ok(Json(json!(job)))
}

// ─────────────────────────────────────────────────────────
//  DELETE /v1/continuity/jobs/:id
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state), name = "continuity::delete_job")]
pub async fn delete_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    delete_job(&state.resources.pool, &job_id)
        .await?;
    tracing::info!("🗑 [Continuity] Job '{}' deleted.", job_id);
    Ok(StatusCode::NO_CONTENT)
}

// ─────────────────────────────────────────────────────────
//  GET /v1/continuity/jobs/:id/runs
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state), name = "continuity::list_job_runs")]
pub async fn list_job_runs_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let runs = list_runs_for_job(&state.resources.pool, &job_id, 50)
        .await?;
    Ok(Json(json!({ "runs": runs, "count": runs.len() })))
}

// ─────────────────────────────────────────────────────────
//  POST /v1/continuity/jobs/:id/enable
//  POST /v1/continuity/jobs/:id/disable
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state), name = "continuity::enable_job")]
pub async fn enable_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let req = UpdateJobRequest {
        enabled: Some(true),
        ..Default::default()
    };
    let job = update_job(&state.resources.pool, &job_id, req).await?;
    Ok(Json(json!(job)))
}

#[tracing::instrument(skip(state), name = "continuity::disable_job")]
pub async fn disable_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let req = UpdateJobRequest {
        enabled: Some(false),
        ..Default::default()
    };
    let job = update_job(&state.resources.pool, &job_id, req).await?;
    Ok(Json(json!(job)))
}

// ─────────────────────────────────────────────────────────
//  GET /v1/continuity/workflows
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state), name = "continuity::list_workflows")]
pub async fn list_workflows_handler(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let engine = WorkflowEngine::new(state);
    let workflows = engine.list_workflows().await?;
    Ok(Json(
        json!({ "workflows": workflows, "count": workflows.len() }),
    ))
}

// ─────────────────────────────────────────────────────────
//  POST /v1/continuity/workflows
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state, req), name = "continuity::create_workflow")]
pub async fn create_workflow_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateWorkflowRequest>,
) -> Result<impl IntoResponse, AppError> {
    let wf_name = req.name.trim().to_string();
    if wf_name.is_empty() {
        return Err(AppError::BadRequest("Workflow name cannot be empty".to_string()));
    }
    let engine = WorkflowEngine::new(state);
    let workflow = engine
        .create_workflow(wf_name, req.description)
        .await?;
    Ok((StatusCode::CREATED, Json(json!(workflow))))
}

// ─────────────────────────────────────────────────────────
//  POST /v1/continuity/workflows/:id/steps
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state, req), name = "continuity::add_workflow_step")]
pub async fn add_workflow_step_handler(
    State(state): State<Arc<AppState>>,
    Path(workflow_id): Path<String>,
    Json(req): Json<AddStepRequest>,
) -> Result<impl IntoResponse, AppError> {
    let agent_id = req.agent_id.trim().to_string();
    if agent_id.is_empty() {
        return Err(AppError::BadRequest("agent_id cannot be empty".to_string()));
    }
    let step_name = req.name.trim().to_string();
    if step_name.is_empty() {
        return Err(AppError::BadRequest("Step name cannot be empty".to_string()));
    }
    if req.prompt_template.trim().is_empty() {
        return Err(AppError::BadRequest("prompt_template cannot be empty".to_string()));
    }
    if !state.registry.agents.contains_key(&agent_id) {
        return Err(AppError::NotFound(format!(
            "Agent '{}' not found in registry",
            agent_id
        )));
    }

    let engine = WorkflowEngine::new(state);
    let step = engine
        .add_step(
            &workflow_id,
            &agent_id,
            step_name,
            req.prompt_template,
            req.step_order,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(json!(step))))
}

// ─────────────────────────────────────────────────────────
//  DELETE /v1/continuity/workflows/:id
// ─────────────────────────────────────────────────────────

#[tracing::instrument(skip(state), name = "continuity::delete_workflow")]
pub async fn delete_workflow_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let engine = WorkflowEngine::new(state);
    engine.delete_workflow(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}





// Metadata: [continuity]
