//! Persistent scheduling logic and database orchestration for periodic missions.
//!
//! @docs ARCHITECTURE:Continuity
//!
//! ### AI Assist Note
//! **The Scheduler Registry**: Manages the database state for scheduled jobs.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[scheduler]` in tracing logs.
//! - **Persistence**: `scheduled_jobs` and `scheduled_job_runs` tables.

use crate::error::AppError;

use chrono::Utc;
use sqlx::SqlitePool;
use uuid::Uuid;

use super::types::{
    CreateJobRequest, JobRunStatus, ScheduledJob, ScheduledJobRun, UpdateJobRequest,
};

// ─────────────────────────────────────────────────────────
//  DATABASE HELPERS
// ─────────────────────────────────────────────────────────

fn validate_budget_usd(budget: f64) -> Result<f64, AppError> {
    if !budget.is_finite() || budget < 0.0 {
        return Err(AppError::BadRequest(format!(
            "Invalid budget_usd '{}': must be a finite non-negative number",
            budget
        )));
    }
    Ok(if budget == 0.0 { 0.0 } else { budget })
}

fn validate_max_failures(max_failures: i64) -> Result<(), AppError> {
    if max_failures < 1 {
        return Err(AppError::BadRequest(format!(
            "Invalid max_failures '{}': must be at least 1",
            max_failures
        )));
    }
    Ok(())
}

fn validate_non_empty(field: &str, value: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(format!("{} cannot be empty", field)));
    }
    Ok(trimmed.to_string())
}

/// Creates a new scheduled job.
pub async fn create_job(pool: &SqlitePool, req: CreateJobRequest) -> Result<ScheduledJob, AppError> {
    let job_id = Uuid::new_v4().to_string();
    let now = Utc::now();
    let name = validate_non_empty("name", &req.name)?;
    let budget = validate_budget_usd(req.budget_usd.unwrap_or(0.10))?;
    let max_failures = req.max_failures.unwrap_or(3);
    validate_max_failures(max_failures)?;
    let mut meta_val = req.metadata.clone().unwrap_or_else(|| serde_json::json!({}));
    if !meta_val.is_object() {
        return Err(AppError::BadRequest(
            "metadata must be a JSON object".to_string(),
        ));
    }
    if let Some(mode) = req.accept_mode {
        if let Some(obj) = meta_val.as_object_mut() {
            obj.insert(
                "accept_mode".to_string(),
                serde_json::to_value(mode).unwrap_or_default(),
            );
        }
    }
    let metadata_json = if meta_val.as_object().is_some_and(|o| !o.is_empty()) {
        serde_json::to_string(&meta_val).ok()
    } else {
        None
    };

    // Normalize workflow_id: empty or whitespace string is converted to None
    let normalized_workflow_id = req.workflow_id.and_then(|w| {
        let trimmed = w.trim().to_string();
        if trimmed.is_empty() { None } else { Some(trimmed) }
    });

    if normalized_workflow_id.is_none() && req.prompt.trim().is_empty() {
        return Err(AppError::BadRequest(
            "prompt cannot be empty when workflow_id is not specified".to_string(),
        ));
    }

    // Compute next_run_at from cron expression
    // Validates the cron string and calculates the first execution time relative to now.
    let next_run = compute_next_run(&req.cron_expr, &now)?;

    sqlx::query(
        "INSERT INTO scheduled_jobs \
         (id, agent_id, workflow_id, name, prompt, cron_expr, budget_usd, enabled, \
          next_run_at, consecutive_failures, max_failures, created_at, metadata) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,1,?8,0,?9,?10,?11)",
    )
    .bind(&job_id)
    .bind(req.agent_id.trim())
    .bind(&normalized_workflow_id)
    .bind(&name)
    .bind(&req.prompt)
    .bind(req.cron_expr.trim())
    .bind(budget)
    .bind(next_run)
    .bind(max_failures)
    .bind(now)
    .bind(metadata_json)
    .execute(pool)
    .await?;

    get_job_by_id(pool, &job_id)
        .await?
        .ok_or_else(|| AppError::InternalServerError("Failed to retrieve newly created job".to_string()))
}

/// Updates fields on a scheduled job atomically in a transaction.
pub async fn update_job(
    pool: &SqlitePool,
    job_id: &str,
    req: UpdateJobRequest,
) -> Result<ScheduledJob, AppError> {
    let now = Utc::now();

    // Validate all inputs before acquiring an IMMEDIATE write transaction.
    let validated_name = req
        .name
        .as_deref()
        .map(|n| validate_non_empty("name", n))
        .transpose()?;
    let validated_cron = match req.cron_expr.as_deref() {
        Some(expr) => {
            let next_run = compute_next_run(expr, &now)?;
            Some((expr.trim().to_string(), next_run))
        }
        None => None,
    };
    let validated_budget = req.budget_usd.map(validate_budget_usd).transpose()?;
    if let Some(max_f) = req.max_failures {
        validate_max_failures(max_f)?;
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    if let Some((ref cron_trimmed, next_run)) = validated_cron {
        sqlx::query("UPDATE scheduled_jobs SET cron_expr = ?1, next_run_at = ?2 WHERE id = ?3")
            .bind(cron_trimmed)
            .bind(next_run)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
    }

    if let Some(ref name) = validated_name {
        sqlx::query("UPDATE scheduled_jobs SET name = ?1 WHERE id = ?2")
            .bind(name)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(prompt) = &req.prompt {
        sqlx::query("UPDATE scheduled_jobs SET prompt = ?1 WHERE id = ?2")
            .bind(prompt)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(budget) = validated_budget {
        sqlx::query("UPDATE scheduled_jobs SET budget_usd = ?1 WHERE id = ?2")
            .bind(budget)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(enabled) = req.enabled {
        if enabled {
            let current: Option<(i64, String, chrono::DateTime<Utc>)> = sqlx::query_as(
                "SELECT enabled, cron_expr, next_run_at FROM scheduled_jobs WHERE id = ?1",
            )
            .bind(job_id)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some((was_enabled, current_cron, current_next_run)) = current {
                if was_enabled == 0 {
                    // Re-enabling an auto-disabled job resets failures and avoids an immediate stale-fire storm.
                    let next_run = if validated_cron.is_none() && current_next_run <= now {
                        compute_next_run(&current_cron, &now)?
                    } else {
                        current_next_run
                    };
                    sqlx::query(
                        "UPDATE scheduled_jobs SET enabled = 1, consecutive_failures = 0, next_run_at = ?1 WHERE id = ?2",
                    )
                    .bind(next_run)
                    .bind(job_id)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        } else {
            sqlx::query("UPDATE scheduled_jobs SET enabled = 0 WHERE id = ?1")
                .bind(job_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    if let Some(workflow_id) = &req.workflow_id {
        let normalized = if workflow_id.trim().is_empty() {
            None
        } else {
            Some(workflow_id.trim().to_string())
        };
        sqlx::query("UPDATE scheduled_jobs SET workflow_id = ?1 WHERE id = ?2")
            .bind(normalized)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(max_f) = req.max_failures {
        sqlx::query("UPDATE scheduled_jobs SET max_failures = ?1 WHERE id = ?2")
            .bind(max_f)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(mode) = req.accept_mode {
        let existing_meta: Option<Option<String>> =
            sqlx::query_scalar("SELECT metadata FROM scheduled_jobs WHERE id = ?1")
                .bind(job_id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(maybe_meta_str) = existing_meta {
            let mut meta_val: serde_json::Value = match maybe_meta_str {
                Some(s) => serde_json::from_str(&s).map_err(|_| {
                    AppError::BadRequest(
                        "Existing metadata is invalid JSON and cannot update accept_mode"
                            .to_string(),
                    )
                })?,
                None => serde_json::json!({}),
            };
            let obj = meta_val.as_object_mut().ok_or_else(|| {
                AppError::BadRequest(
                    "Existing metadata must be a JSON object to update accept_mode".to_string(),
                )
            })?;
            obj.insert(
                "accept_mode".to_string(),
                serde_json::to_value(mode).unwrap_or_default(),
            );
            let serialized = serde_json::to_string(&meta_val).ok();
            sqlx::query("UPDATE scheduled_jobs SET metadata = ?1 WHERE id = ?2")
                .bind(serialized)
                .bind(job_id)
                .execute(&mut *tx)
                .await?;
        }
    }

    let row = sqlx::query("SELECT * FROM scheduled_jobs WHERE id = ?1")
        .bind(job_id)
        .fetch_optional(&mut *tx)
        .await?;

    let job = row
        .map(|r| row_to_job(&r))
        .ok_or_else(|| AppError::NotFound(format!("Job not found: {}", job_id)))?;

    tx.commit().await?;

    Ok(job)
}

/// Deletes a scheduled job and all its historical run logs.
///
/// # Warning
/// This operation is destructive and cannot be undone. All audit records for
/// the job's runs will be deleted via the database's ON DELETE CASCADE constraint.
pub async fn delete_job(pool: &SqlitePool, job_id: &str) -> Result<(), AppError> {
    sqlx::query("DELETE FROM scheduled_jobs WHERE id = ?1")
        .bind(job_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_job_by_id(pool: &SqlitePool, job_id: &str) -> Result<Option<ScheduledJob>, AppError> {
    let row = sqlx::query("SELECT * FROM scheduled_jobs WHERE id = ?1")
        .bind(job_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| row_to_job(&r)))
}

pub async fn list_jobs(pool: &SqlitePool) -> Result<Vec<ScheduledJob>, AppError> {
    let rows = sqlx::query("SELECT * FROM scheduled_jobs ORDER BY created_at DESC")
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(row_to_job).collect())
}

pub async fn list_runs_for_job(
    pool: &SqlitePool,
    job_id: &str,
    limit: i64,
) -> Result<Vec<ScheduledJobRun>, AppError> {
    let rows = sqlx::query(
        "SELECT * FROM scheduled_job_runs WHERE job_id = ?1 ORDER BY started_at DESC LIMIT ?2",
    )
    .bind(job_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(row_to_run).collect())
}

/// Fetches all enabled jobs whose next_run_at <= now. Called by the scheduler loop.
pub async fn get_due_jobs(pool: &SqlitePool) -> Result<Vec<ScheduledJob>, AppError> {
    let now = Utc::now();
    let rows = sqlx::query("SELECT * FROM scheduled_jobs WHERE enabled = 1 AND next_run_at <= ?1")
        .bind(now)
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(row_to_job).collect())
}

/// Records a successful or failed "tick" of a job execution.
///
/// Re-reads the live `cron_expr` and `max_failures` inside a `BEGIN IMMEDIATE`
/// transaction so mid-flight admin updates are never clobbered by stale snapshots.
pub async fn record_job_tick(
    pool: &SqlitePool,
    job_id: &str,
    success: bool,
) -> Result<(), AppError> {
    let now = Utc::now();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let live: Option<(String, String, String, i64)> = sqlx::query_as(
        "SELECT name, agent_id, cron_expr, max_failures FROM scheduled_jobs WHERE id = ?1",
    )
    .bind(job_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((job_name, agent_id, cron_expr, max_failures)) = live else {
        tx.commit().await?;
        return Ok(());
    };

    let next_run = compute_next_run(&cron_expr, &now)?;

    if success {
        sqlx::query(
            "UPDATE scheduled_jobs SET last_run_at=?1, next_run_at=?2, consecutive_failures=0 WHERE id=?3",
        )
        .bind(now)
        .bind(next_run)
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    } else {
        let updated: Option<(i64, i64)> = sqlx::query_as(
            "UPDATE scheduled_jobs \
             SET last_run_at=?1, next_run_at=?2, \
                 consecutive_failures=consecutive_failures+1, \
                 enabled = CASE WHEN consecutive_failures+1 >= ?3 THEN 0 ELSE enabled END \
             WHERE id=?4 \
             RETURNING enabled, consecutive_failures",
        )
        .bind(now)
        .bind(next_run)
        .bind(max_failures)
        .bind(job_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        if let Some((enabled, consecutive_failures)) = updated {
            if enabled == 0 {
                tracing::warn!(
                    "🚫 [Continuity] Job '{}' (agent: {}) auto-disabled after {} consecutive failures.",
                    job_name, agent_id, consecutive_failures
                );
            }
        }
    }
    Ok(())
}

/// Creates a run record for a job.
pub async fn create_job_run(pool: &SqlitePool, job_id: &str) -> Result<ScheduledJobRun, AppError> {
    let run_id = Uuid::new_v4().to_string();
    let now = Utc::now();

    sqlx::query(
        "INSERT INTO scheduled_job_runs (id, job_id, started_at, status, cost_usd) \
         VALUES (?1, ?2, ?3, 'running', 0.0)",
    )
    .bind(&run_id)
    .bind(job_id)
    .bind(now)
    .execute(pool)
    .await?;

    Ok(ScheduledJobRun {
        id: run_id,
        job_id: job_id.to_string(),
        mission_id: None,
        started_at: now,
        completed_at: None,
        status: JobRunStatus::Running,
        cost_usd: 0.0,
        output_summary: None,
    })
}

/// Finalises a run record.
pub async fn complete_job_run(
    pool: &SqlitePool,
    run_id: &str,
    mission_id: Option<&str>,
    status: JobRunStatus,
    cost_usd: f64,
    output_summary: Option<&str>,
) -> Result<(), AppError> {
    let now = Utc::now();
    sqlx::query(
        "UPDATE scheduled_job_runs \
         SET completed_at=?1, mission_id=?2, status=?3, cost_usd=?4, output_summary=?5 \
         WHERE id=?6",
    )
    .bind(now)
    .bind(mission_id)
    .bind(status.as_str())
    .bind(cost_usd)
    .bind(output_summary)
    .bind(run_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Advances the given `now` by the cron period to compute `next_run_at`.
/// Uses the `cron` crate for full standard-compliant support.
pub fn compute_next_run(
    cron_expr: &str,
    from: &chrono::DateTime<Utc>,
) -> Result<chrono::DateTime<Utc>, AppError> {
    use cron::Schedule;
    use std::str::FromStr;

    // Support shorthand aliases
    let trimmed = cron_expr.trim();
    let expr = match trimmed {
        "@hourly" => "0 0 * * * *",
        "@daily" => "0 0 0 * * *",
        "@weekly" => "0 0 0 * * SUN",
        "@monthly" => "0 0 0 1 * *",
        shorthand if shorthand.starts_with('@') => {
            return Err(AppError::BadRequest(format!("Unsupported shorthand: {}", shorthand)));
        }
        _ => trimmed,
    };

    // Standard 5-field cron to 6-field (prepend 0 seconds)
    let expr = if expr.split_whitespace().count() == 5 {
        format!("0 {}", expr)
    } else {
        expr.to_string()
    };

    let schedule = Schedule::from_str(&expr)
        .map_err(|e| AppError::BadRequest(format!("Invalid cron expression '{}': {}", expr, e)))?;

    let start_ts = jiff::Timestamp::new(
        from.timestamp(),
        from.timestamp_subsec_nanos().min(999_999_999) as i32,
    )
    .map_err(|e| AppError::BadRequest(format!("Timestamp out of range for cron schedule: {}", e)))?;
    let start = start_ts.to_zoned_datetime(jiff::tz::TimeZone::UTC);

    let next = schedule.after(start).next().ok_or_else(|| {
        AppError::BadRequest(format!("No future run time found for cron expression '{}'", expr))
    })?;

    let next_ts = next.timestamp();
    chrono::DateTime::from_timestamp(
        next_ts.as_second(),
        next_ts.subsec_nanosecond().clamp(0, 999_999_999) as u32,
    )
    .ok_or_else(|| {
        AppError::InternalServerError("Computed cron fire time out of Chrono range".to_string())
    })
}

// ─────────────────────────────────────────────────────────
//  ROW MAPPERS
// ─────────────────────────────────────────────────────────

fn row_to_job(row: &sqlx::sqlite::SqliteRow) -> ScheduledJob {
    use sqlx::Row;
    let enabled: i64 = row.get("enabled");
    let metadata_str: Option<String> = row.get("metadata");
    ScheduledJob {
        id: row.get("id"),
        agent_id: row.get("agent_id"),
        workflow_id: row.get("workflow_id"),
        name: row.get("name"),
        prompt: row.get("prompt"),
        cron_expr: row.get("cron_expr"),
        budget_usd: row.get("budget_usd"),
        enabled: enabled != 0,
        last_run_at: row.get("last_run_at"),
        next_run_at: row.get("next_run_at"),
        consecutive_failures: row.get("consecutive_failures"),
        max_failures: row.get("max_failures"),
        created_at: row.get("created_at"),
        metadata: metadata_str.and_then(|s| serde_json::from_str(&s).ok()),
    }
}

fn row_to_run(row: &sqlx::sqlite::SqliteRow) -> ScheduledJobRun {
    use sqlx::Row;
    let status_str: String = row.get("status");
    ScheduledJobRun {
        id: row.get("id"),
        job_id: row.get("job_id"),
        mission_id: row.get("mission_id"),
        started_at: row.get("started_at"),
        completed_at: row.get("completed_at"),
        status: match status_str.as_str() {
            "running" => JobRunStatus::Running,
            "completed" => JobRunStatus::Completed,
            "failed" => JobRunStatus::Failed,
            "budget_exceeded" => JobRunStatus::BudgetExceeded,
            "dropped" => JobRunStatus::Dropped,
            _ => JobRunStatus::Skipped,
        },
        cost_usd: row.get("cost_usd"),
        output_summary: row.get("output_summary"),
    }
}

// ─────────────────────────────────────────────────────────
//  TESTS
// ─────────────────────────────────────────────────────────


#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Timelike, Utc};

    #[test]
    fn test_compute_next_run_daily_cron() {
        let from = Utc::now();
        let result = compute_next_run("0 9 * * *", &from);
        assert!(
            result.is_ok(),
            "Should parse daily cron: {:?}",
            result.err()
        );
        let next = result.unwrap();
        assert!(next > from, "next_run should be in the future");
    }

    #[test]
    fn test_compute_next_run_shorthand_hourly() {
        use chrono::TimeZone;
        let from = Utc.with_ymd_and_hms(2024, 1, 1, 10, 30, 0).unwrap();
        let next = compute_next_run("@hourly", &from).unwrap();
        assert_eq!(next.hour(), 11);
        assert_eq!(next.minute(), 0);
    }

    #[test]
    fn test_compute_next_run_shorthand_weekly() {
        use chrono::{Datelike, TimeZone, Weekday};
        let from = Utc.with_ymd_and_hms(2026, 12, 31, 12, 0, 0).unwrap();
        let next = compute_next_run("@weekly", &from).unwrap();
        assert_eq!(next.weekday(), Weekday::Sun);
        assert_eq!((next.year(), next.month(), next.day()), (2027, 1, 3));
        assert_eq!((next.hour(), next.minute(), next.second()), (0, 0, 0));
        assert!(next > from);
    }

    #[test]
    fn test_compute_next_run_cron_and_timestamp_boundaries() {
        use chrono::{Datelike, TimeZone};
        // Pre-1970 with non-zero nanos clamps to 1970 epoch start
        let pre_epoch = chrono::DateTime::from_timestamp(-10, 500_000_000).unwrap();
        let from_pre = compute_next_run("0 0 * * *", &pre_epoch).unwrap();
        assert_eq!((from_pre.year(), from_pre.month(), from_pre.day()), (1970, 1, 1));

        // Year > 3000 returns Err (no panic)
        let post_max = Utc.with_ymd_and_hms(3001, 1, 1, 0, 0, 0).unwrap();
        assert!(compute_next_run("0 0 * * *", &post_max).is_err());

        // Leap-second nanosecond (23:59:60.500 represented as 59s + 1.5s nanos) clamps cleanly to 23:59:59.999999999
        let leap = chrono::NaiveDate::from_ymd_opt(2026, 12, 31)
            .unwrap()
            .and_hms_nano_opt(23, 59, 59, 1_500_000_000)
            .unwrap()
            .and_utc();
        let after_leap = compute_next_run("0 0 * * *", &leap).unwrap();
        assert_eq!((after_leap.year(), after_leap.month(), after_leap.day()), (2027, 1, 1));

        // 6-field and 7-field cron expressions
        let from = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let six = compute_next_run("30 0 12 * * *", &from).unwrap();
        assert_eq!((six.hour(), six.minute(), six.second()), (12, 0, 30));
        let seven = compute_next_run("0 0 9 15 6 * 2028", &from).unwrap();
        assert_eq!((seven.year(), seven.month(), seven.day()), (2028, 6, 15));
    }

    #[test]
    fn test_compute_next_run_invalid_cron() {
        let from = Utc::now();
        let result = compute_next_run("not a cron", &from);
        assert!(result.is_err(), "Invalid cron should return Err");
        assert!(compute_next_run("@yearly", &from).is_err(), "Unsupported shorthand should return Err");
        assert!(compute_next_run("0 0 0 30 2 *", &from).is_err(), "Impossible calendar date should return Err");
    }

    #[test]
    fn test_compute_next_run_trims_whitespace_and_rollover() {
        use chrono::{Datelike, TimeZone};
        let from = Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap();
        let next = compute_next_run("  0 0 * * *  ", &from).unwrap();
        assert_eq!((next.year(), next.month(), next.day(), next.hour(), next.minute()), (2027, 1, 1, 0, 0));
    }

    #[tokio::test]
    async fn test_job_validation_and_trimming() {
        use crate::db::init_db;
        let pool = init_db("sqlite::memory:").await.unwrap();

        for bad_budget in [-0.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = create_job(
                &pool,
                CreateJobRequest {
                    agent_id: "agent-1".to_string(),
                    workflow_id: None,
                    name: "Bad Budget".to_string(),
                    prompt: "Test".to_string(),
                    cron_expr: "* * * * *".to_string(),
                    budget_usd: Some(bad_budget),
                    max_failures: Some(3),
                    metadata: None,
                    accept_mode: None,
                },
            )
            .await
            .unwrap_err();
            assert!(matches!(err, AppError::BadRequest(_)), "Expected BadRequest for budget={}", bad_budget);
        }

        // Non-object metadata must be rejected so accept_mode: Observe cannot fail open to Auto
        for bad_meta in [
            serde_json::json!([]),
            serde_json::json!("str"),
            serde_json::json!(123),
        ] {
            let err = create_job(
                &pool,
                CreateJobRequest {
                    agent_id: "agent-1".to_string(),
                    workflow_id: None,
                    name: "Bad Meta".to_string(),
                    prompt: "Test".to_string(),
                    cron_expr: "* * * * *".to_string(),
                    budget_usd: Some(0.1),
                    max_failures: Some(3),
                    metadata: Some(bad_meta),
                    accept_mode: Some(crate::agent::types::AcceptMode::Observe),
                },
            )
            .await
            .unwrap_err();
            assert!(matches!(err, AppError::BadRequest(_)));
        }

        // Empty name and standalone empty prompt rejected
        let empty_name = create_job(
            &pool,
            CreateJobRequest {
                agent_id: "agent-1".to_string(),
                workflow_id: None,
                name: "   ".to_string(),
                prompt: "Test".to_string(),
                cron_expr: "* * * * *".to_string(),
                budget_usd: Some(0.1),
                max_failures: Some(3),
                metadata: None,
                accept_mode: None,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(empty_name, AppError::BadRequest(_)));

        let empty_prompt = create_job(
            &pool,
            CreateJobRequest {
                agent_id: "agent-1".to_string(),
                workflow_id: None,
                name: "No Prompt".to_string(),
                prompt: "   ".to_string(),
                cron_expr: "* * * * *".to_string(),
                budget_usd: Some(0.1),
                max_failures: Some(3),
                metadata: None,
                accept_mode: None,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(empty_prompt, AppError::BadRequest(_)));

        let err = create_job(
            &pool,
            CreateJobRequest {
                agent_id: "agent-1".to_string(),
                workflow_id: None,
                name: "Bad Failures".to_string(),
                prompt: "Test".to_string(),
                cron_expr: "* * * * *".to_string(),
                budget_usd: Some(0.1),
                max_failures: Some(0),
                metadata: None,
                accept_mode: None,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::BadRequest(_)));

        let created = create_job(
            &pool,
            CreateJobRequest {
                agent_id: "agent-1".to_string(),
                workflow_id: None,
                name: "  Trimmed  ".to_string(),
                prompt: "Test".to_string(),
                cron_expr: "  0 * * * *  ".to_string(),
                budget_usd: Some(-0.0),
                max_failures: Some(1),
                metadata: None,
                accept_mode: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(created.name, "Trimmed");
        assert_eq!(created.cron_expr, "0 * * * *");
        assert!(created.budget_usd == 0.0 && created.budget_usd.is_sign_positive());

        let updated = update_job(
            &pool,
            &created.id,
            UpdateJobRequest {
                name: Some("  Renamed  ".to_string()),
                cron_expr: Some("  0 9 * * *  ".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(updated.name, "Renamed");
        assert_eq!(updated.cron_expr, "0 9 * * *");

        let bad_update = update_job(
            &pool,
            &created.id,
            UpdateJobRequest {
                budget_usd: Some(-1.0),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(bad_update, AppError::BadRequest(_)));

        let bad_max_f = update_job(
            &pool,
            &created.id,
            UpdateJobRequest {
                max_failures: Some(0),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(bad_max_f, AppError::BadRequest(_)));

        let missing = update_job(
            &pool,
            "missing-job-id",
            UpdateJobRequest {
                enabled: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(missing, AppError::NotFound(_)));

        // Corrupted non-object metadata in DB must fail closed when updating accept_mode
        sqlx::query("UPDATE scheduled_jobs SET metadata = '[]' WHERE id = ?1")
            .bind(&created.id)
            .execute(&pool)
            .await
            .unwrap();
        let bad_meta_update = update_job(
            &pool,
            &created.id,
            UpdateJobRequest {
                accept_mode: Some(crate::agent::types::AcceptMode::Observe),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(bad_meta_update, AppError::BadRequest(_)));
    }

    #[tokio::test]
    async fn test_db_job_lifecycle() {
        use crate::db::init_db;
        let pool = init_db("sqlite::memory:").await.unwrap();

        let req = CreateJobRequest {
            agent_id: "agent-1".to_string(),
            workflow_id: None,
            name: "Test Job".to_string(),
            prompt: "Say hello".to_string(),
            cron_expr: "* * * * *".to_string(),
            budget_usd: Some(0.5),
            max_failures: Some(3),
            metadata: None,
            accept_mode: None,
        };

        // 1. Create
        let job = create_job(&pool, req).await.expect("Failed to create job");
        assert_eq!(job.name, "Test Job");
        assert!(job.enabled);

        // 2. Fetch due - Manually set next_run_at to the past to ensure it's due
        let past = Utc::now() - chrono::Duration::minutes(1);
        sqlx::query("UPDATE scheduled_jobs SET next_run_at = ?1 WHERE id = ?2")
            .bind(past)
            .bind(&job.id)
            .execute(&pool)
            .await
            .unwrap();

        let due = get_due_jobs(&pool).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, job.id);

        // 3. Record success tick (reads live cron_expr / max_failures from DB)
        record_job_tick(&pool, &job.id, true).await.unwrap();
        let updated = get_job_by_id(&pool, &job.id).await.unwrap().unwrap();
        assert_eq!(updated.consecutive_failures, 0);
        assert!(updated.last_run_at.is_some());

        // Update max_failures to 2 and verify live value governs auto-disable
        update_job(
            &pool,
            &job.id,
            UpdateJobRequest {
                max_failures: Some(2),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        // 4. Record failure until auto-disabled
        record_job_tick(&pool, &job.id, false).await.unwrap();
        let updated = get_job_by_id(&pool, &job.id).await.unwrap().unwrap();
        assert_eq!(updated.consecutive_failures, 1);
        assert!(updated.enabled);

        record_job_tick(&pool, &job.id, false).await.unwrap();
        let updated = get_job_by_id(&pool, &job.id).await.unwrap().unwrap();
        assert_eq!(updated.consecutive_failures, 2);
        assert!(!updated.enabled, "Job should be auto-disabled after 2 failures");

        // 5. Re-enabling resets consecutive_failures and advances past next_run_at
        sqlx::query("UPDATE scheduled_jobs SET next_run_at = ?1 WHERE id = ?2")
            .bind(past)
            .bind(&job.id)
            .execute(&pool)
            .await
            .unwrap();
        let reenabled = update_job(
            &pool,
            &job.id,
            UpdateJobRequest {
                enabled: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(reenabled.enabled);
        assert_eq!(reenabled.consecutive_failures, 0);
        assert!(reenabled.next_run_at > Utc::now());

        // 6. Tick on deleted job is a clean no-op
        delete_job(&pool, &job.id).await.unwrap();
        record_job_tick(&pool, &job.id, false).await.unwrap();
    }

    #[tokio::test]
    async fn test_create_job_run_lifecycle() {
        use crate::db::init_db;
        let pool = init_db("sqlite::memory:").await.unwrap();
        
        // Create a job first to satisfy foreign key constraint
        let req = CreateJobRequest {
            agent_id: "agent-1".to_string(),
            workflow_id: None,
            name: "Test Job".to_string(),
            prompt: "Say hello".to_string(),
            cron_expr: "* * * * *".to_string(),
            budget_usd: None,
            max_failures: None,
            metadata: None,
            accept_mode: None,
        };
        let job = create_job(&pool, req).await.unwrap();

        let run = create_job_run(&pool, &job.id).await.expect("Failed to create run");
        assert_eq!(run.status, JobRunStatus::Running);

        complete_job_run(&pool, &run.id, Some("mission-123"), JobRunStatus::Completed, 0.05, Some("Done")).await.unwrap();
        
        let runs = list_runs_for_job(&pool, &job.id, 10).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, JobRunStatus::Completed);
        assert_eq!(runs[0].mission_id, Some("mission-123".to_string()));
    }

    #[tokio::test]
    async fn test_create_job_with_observe_mode() {
        use crate::db::init_db;
        use crate::agent::types::AcceptMode;
        let pool = init_db("sqlite::memory:").await.unwrap();

        let req = CreateJobRequest {
            agent_id: "agent-obs".to_string(),
            workflow_id: None,
            name: "Shadow Job".to_string(),
            prompt: "Simulate code changes".to_string(),
            cron_expr: "* * * * *".to_string(),
            budget_usd: Some(0.20),
            max_failures: None,
            metadata: None,
            accept_mode: Some(AcceptMode::Observe),
        };
        let job = create_job(&pool, req).await.unwrap();
        assert_eq!(job.accept_mode(), AcceptMode::Observe);

        let updated = update_job(
            &pool,
            &job.id,
            UpdateJobRequest {
                accept_mode: Some(AcceptMode::Auto),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(updated.accept_mode(), AcceptMode::Auto);

        let run = create_job_run(&pool, &job.id).await.unwrap();
        complete_job_run(
            &pool,
            &run.id,
            Some("mission-dropped"),
            JobRunStatus::Dropped,
            0.0,
            Some("Dropped duplicate trigger"),
        )
        .await
        .unwrap();
        let runs = list_runs_for_job(&pool, &job.id, 10).await.unwrap();
        assert_eq!(runs[0].status, JobRunStatus::Dropped);
    }
}





// Metadata: [scheduler]
