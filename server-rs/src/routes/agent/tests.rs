//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **Agent Routes Unit Tests**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `agent_routes_tests`.
//! - **Telemetry Link**: Search `[agent_routes_tests]` in tracing logs.


use super::*;
use crate::agent::types::{EngineAgent, TaskPayload};

#[tokio::test]
async fn stale_saves_cannot_recreate_deleted_agents_or_overwrite_duplicates() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let mut agent = EngineAgent::default();
    agent.identity.id = "late-save".to_string();
    agent.version = crate::agent::persistence::create_agent_db(&state.resources.pool, &agent).await.unwrap();
    assert!(matches!(crate::agent::persistence::create_agent_db(&state.resources.pool, &agent).await, Err(AppError::Conflict(_))));
    state.registry.agents.insert(agent.identity.id.clone(), agent.clone());
    delete_agent(State(state.clone()), Path(agent.identity.id.clone())).await.unwrap();
    assert!(matches!(crate::agent::persistence::save_agent_db(&state.resources.pool, &agent).await, Err(AppError::Conflict(_))));
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agents WHERE id = ?")
        .bind(&agent.identity.id).fetch_one(&state.resources.pool).await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn batch_conflict_rolls_back_and_never_adopts_a_newer_version() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    for id in ["batch-a", "batch-b"] {
        let mut agent = EngineAgent::default();
        agent.identity.id = id.to_string();
        agent.version = crate::agent::persistence::create_agent_db(&state.resources.pool, &agent).await.unwrap();
        state.registry.agents.insert(id.to_string(), agent);
    }
    sqlx::query("UPDATE agents SET name = 'durable-newer-name', version = version + 1 WHERE id = 'batch-b'")
        .execute(&state.resources.pool).await.unwrap();
    for _ in 0..2 {
        assert!(matches!(state.save_agents().await, Err(AppError::Conflict(_))));
        for id in ["batch-a", "batch-b"] { assert_eq!(state.registry.agents.get(id).unwrap().version, 1); }
    }
    let row: (String, i64) = sqlx::query_as("SELECT name, version FROM agents WHERE id = 'batch-b'")
        .fetch_one(&state.resources.pool).await.unwrap();
    assert_eq!(row, ("durable-newer-name".to_string(), 2));
    let version: i64 = sqlx::query_scalar("SELECT version FROM agents WHERE id = 'batch-a'")
        .fetch_one(&state.resources.pool).await.unwrap();
    assert_eq!(version, 1);
}

#[tokio::test]
async fn concurrent_creation_has_exactly_one_winner() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let mut attempts = tokio::task::JoinSet::new();
    for _ in 0..32 {
        let state = state.clone();
        attempts.spawn(async move {
            let mut agent = EngineAgent::default();
            agent.identity.id = "contended-id".to_string();
            create_agent(State(state), Json(agent)).await.map(|_| ())
        });
    }
    let mut successes = 0;
    while let Some(result) = attempts.join_next().await {
        match result.unwrap() { Ok(()) => successes += 1, Err(AppError::Conflict(_)) => {}, Err(error) => panic!("{error}") }
    }
    assert_eq!(successes, 1);
    assert!(state.registry.agents.contains_key("contended-id"));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM agents WHERE id = 'contended-id'")
        .fetch_one(&state.resources.pool).await.unwrap(), 1);
}

#[tokio::test]
async fn immediate_execution_cleans_registered_handle() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let lock = state.registry.lock_agent("instant").await;
    let execution = spawn_agent_execution(state.clone(), "instant".to_string(), async { Ok("done".to_string()) });
    drop(lock);
    assert_eq!(execution.await.unwrap().unwrap(), "done");
    assert!(!state.comms.active_runners.contains_key("instant"));
}

#[tokio::test]
async fn test_delete_conflict_preserves_runner_and_success_aborts_it() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    for id in ["delete-runner", "ledger-peer"] {
        let mut agent = EngineAgent::default();
        agent.identity.id = id.to_string();
        agent.version = crate::agent::persistence::create_agent_db(&state.resources.pool, &agent).await.unwrap();
        state.registry.agents.insert(id.to_string(), agent);
    }
    sqlx::query("INSERT INTO a2a_ledger (tx_id, debit_agent_id, credit_agent_id, amount_micros, lock_id) VALUES ('delete-tx', 'delete-runner', 'ledger-peer', 1, 'delete-lock')")
        .execute(&state.resources.pool).await.unwrap();
    let runner = tokio::spawn(std::future::pending::<()>());
    state.comms.active_runners.insert(
        "delete-runner".to_string(),
        crate::state::hubs::comm::RunnerHandle::new(runner.abort_handle(), runner.id()),
    );

    let result = delete_agent(State(state.clone()), Path("delete-runner".to_string())).await;
    assert!(matches!(result, Err(AppError::Conflict(_))));
    assert!(state.registry.agents.contains_key("delete-runner"));
    assert!(state.comms.active_runners.contains_key("delete-runner"));
    assert!(!runner.is_finished());

    sqlx::query("DELETE FROM a2a_ledger WHERE tx_id = 'delete-tx'").execute(&state.resources.pool).await.unwrap();
    assert!(delete_agent(State(state.clone()), Path("delete-runner".to_string())).await.is_ok());
    assert!(!state.registry.agents.contains_key("delete-runner"));
    assert!(!state.comms.active_runners.contains_key("delete-runner"));
    assert!(runner.await.unwrap_err().is_cancelled());
}

#[test]
fn test_agent_response_suspended_is_not_healthy() {
    let mut agent = EngineAgent::default();
    agent.health.status = "suspended".to_string();
    agent.health.failure_count = 0;

    let res = AgentResponse::from(&agent);
    assert!(!res.is_healthy, "Suspended agent must have is_healthy == false even with 0 failures");
    assert_eq!(res.status, "suspended");
}

#[test]
fn test_agent_response_idle_is_healthy() {
    let mut agent = EngineAgent::default();
    agent.health.status = "idle".to_string();
    agent.health.failure_count = 0;

    let res = AgentResponse::from(&agent);
    assert!(res.is_healthy, "Idle agent with 0 failures must be healthy");
    assert_eq!(res.status, "idle");
}

#[test]
fn test_agent_response_failure_count_threshold() {
    let mut agent = EngineAgent::default();
    agent.health.status = "idle".to_string();
    agent.health.failure_count = 5;

    let res = AgentResponse::from(&agent);
    assert!(!res.is_healthy, "Agent with 5 failures must not be healthy");
    assert!(res.is_throttled, "Agent with 5 failures must be throttled");
    assert_eq!(res.failure_count, 5);
}

#[test]
fn test_task_payload_auto_resume_deserialization() {
    let json_camel = r#"{"message": "hello", "autoResume": true, "userId": "0"}"#;
    let payload: TaskPayload = serde_json::from_str(json_camel).unwrap();
    assert_eq!(payload.auto_resume, Some(true));
    assert_eq!(payload.user_id.as_deref(), Some("0"));

    let json_snake = r#"{"message": "hello", "auto_resume": true}"#;
    let payload_snake: TaskPayload = serde_json::from_str(json_snake).unwrap();
    assert_eq!(payload_snake.auto_resume, Some(true));
}

#[tokio::test]
async fn test_steer_agent_requires_active_runner_and_queues_directive() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let mut agent = EngineAgent::default();
    agent.identity.id = "steer-agent".to_string();
    state.registry.agents.insert("steer-agent".to_string(), agent);
    let op = crate::routes::oversight::principal::OversightPrincipal::with_scope(
        "op-steer",
        crate::middleware::auth::OperatorScope::Operator,
    );

    // 1. Idle agent -> 409 Conflict
    let idle_err = steer_agent(
        op.clone(),
        Path("steer-agent".to_string()),
        State(state.clone()),
        Json(SteerAgentPayload {
            message: "Focus on tests".to_string(),
            priority: Some("urgent".to_string()),
        }),
    )
    .await
    .err()
    .expect("Steering an idle agent must return Conflict");
    assert!(matches!(idle_err, AppError::Conflict(_)));

    // 2. Active runner -> 202 Accepted and queued in steering_queues
    let task = tokio::spawn(std::future::pending::<()>());
    state.comms.active_runners.insert(
        "steer-agent".to_string(),
        crate::state::hubs::comm::RunnerHandle::new(task.abort_handle(), task.id()),
    );

    let ok = steer_agent(
        op,
        Path("steer-agent".to_string()),
        State(state.clone()),
        Json(SteerAgentPayload {
            message: "Focus on unit tests first".to_string(),
            priority: Some("urgent".to_string()),
        }),
    )
    .await;
    assert!(ok.is_ok());
    assert_eq!(
        state.comms.steering_queues.get("steer-agent").map(|q| q.len()),
        Some(1)
    );
    task.abort();
}

// Metadata: [agent_routes_tests]
