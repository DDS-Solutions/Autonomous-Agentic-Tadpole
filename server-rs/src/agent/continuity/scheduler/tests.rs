//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **Scheduler Unit Tests**: Extracted sibling unit tests for `server-rs/src/agent/continuity/scheduler.rs`.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Unit assertion failure in `scheduler` test suite.
//! - **Telemetry Link**: Search `[scheduler_tests]` in test logs.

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

// Metadata: [scheduler_tests]
