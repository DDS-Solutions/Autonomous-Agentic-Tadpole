//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **AgentRunner Unit Tests**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `runner_tests`.
//! - **Telemetry Link**: Search `[runner_tests]` in tracing logs.

use super::*;

#[test]
fn test_derive_subtask_payload() {
    let ctx = RunContext {
        agent_id: "parent".to_string(),
        mission_id: "mission-123".to_string(),
        depth: 1,
        lineage: vec!["grandparent".to_string()],
        accept_mode: crate::agent::types::AcceptMode::Observe,
        mandate: crate::agent::types::Mandate {
            accept_mode: crate::agent::types::AcceptMode::Observe,
            path_boundary: Some("src/".to_string()),
            ..Default::default()
        },
        ..Default::default()
    };

    let payload = ctx.derive_subtask_payload("Hello".to_string());

    assert_eq!(payload.message, "Hello");
    assert_eq!(payload.cluster_id, Some("mission-123".to_string()));
    assert_eq!(payload.swarm_depth, Some(2));
    assert_eq!(payload.swarm_lineage, Some(vec!["grandparent".to_string(), "parent".to_string()]));
    assert_eq!(payload.accept_mode, Some(crate::agent::types::AcceptMode::Observe));
    assert_eq!(payload.mandate.as_ref().and_then(|m| m.path_boundary.as_deref()), Some("src/"));
}

#[tokio::test]
async fn test_safe_truncate() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state);
    
    let s = "Hello World";
    assert_eq!(runner.safe_truncate(s, 5), "Hello... [TRUNCATED]");
    assert_eq!(runner.safe_truncate(s, 20), "Hello World");

    // Test UTF-8 boundary
    let emoji = "👋 Hello";
    // 👋 is 4 bytes. Truncating at 2 should back off to 0.
    let truncated = runner.safe_truncate(emoji, 2);
    assert!(truncated.contains("... [TRUNCATED]"));
}

#[tokio::test]
async fn finding_regression_context_failure_finalizes_initialized_mission_before_returning() {
    let state = crate::test_support::state_with_agent("context-owner", "http://127.0.0.1:9/v1").await;
    let runner = AgentRunner::new(state.clone());
    let error = runner.run("context-owner".to_string(), TaskPayload {
        message: "Validate context".to_string(), cluster_id: Some("...".to_string()), ..Default::default()
    }).await.unwrap_err();
    assert!(matches!(error, AppError::BadRequest(message) if message.contains("workspace ID")));
    assert_eq!(sqlx::query_scalar::<_, String>("SELECT status FROM mission_history WHERE agent_id = 'context-owner'")
        .fetch_one(&state.resources.pool).await.unwrap(), "failed");
    let agent = state.registry.agents.get("context-owner").unwrap().clone();
    assert_eq!(agent.health.status, "idle");
    assert!(agent.state.active_mission.is_none());
    assert_eq!(agent.health.failure_count, 1);
    assert_eq!(state.governance.active_agents.load(Ordering::SeqCst), 0);
    assert_eq!(sqlx::query_scalar::<_, String>("SELECT status FROM agents WHERE id = 'context-owner'")
        .fetch_one(&state.resources.pool).await.unwrap(), "idle");
}

#[tokio::test]
async fn finding_regression_workflow_uses_initialized_mission_and_aggregates_all_steps() {
    let provider = crate::test_support::ProviderStub::start(axum::http::StatusCode::OK, "step completed", false).await;
    let state = crate::test_support::state_with_agent("workflow-owner", &provider.base_url).await;
    let directory = state.base_dir.join("data/workflows");
    tokio::fs::create_dir_all(&directory).await.unwrap();
    tokio::fs::write(directory.join("regression.md"), "## First step\nComplete the first step.\n## Second step\nComplete the second step.\n").await.unwrap();
    state.registry.agents.get_mut("workflow-owner").unwrap().capabilities.workflows = vec!["regression".to_string()];
    let runner = AgentRunner::new(state.clone());
    let output = runner.run("workflow-owner".to_string(), TaskPayload {
        message: "/workflow regression".to_string(), cluster_id: Some("workspace-scope".to_string()), ..Default::default()
    }).await.unwrap();
    assert!(output.contains("First step") && output.contains("Second step"));
    // Each specialist step makes its initial call and a Sentinel re-prompt.
    assert_eq!(provider.calls.load(Ordering::SeqCst), 4);
    let (mission_id, status, cost): (String, String, f64) = sqlx::query_as("SELECT id, status, cost_usd FROM mission_history WHERE agent_id = 'workflow-owner'")
        .fetch_one(&state.resources.pool).await.unwrap();
    assert_ne!(mission_id, "workspace-scope");
    assert_eq!(status, "completed");
    assert!((cost - 0.00008).abs() < 1e-12);
    let agent = state.registry.agents.get("workflow-owner").unwrap();
    assert_eq!(agent.economics.tokens_used, 60);
    assert!(agent.state.active_mission.is_none());
    assert!((state.security.budget_guard.get_global_stats().1 - cost).abs() < 1e-12);
}

#[tokio::test]
async fn finding_regression_initialization_write_failure_leaves_no_ghost_mission() {
    let state = crate::test_support::state_with_agent("initialization-owner", "http://127.0.0.1:9/v1").await;
    sqlx::query("CREATE TRIGGER reject_initialization BEFORE UPDATE ON agents BEGIN SELECT RAISE(ABORT, 'injected initialization failure'); END")
        .execute(&state.resources.pool).await.unwrap();
    let runner = AgentRunner::new(state.clone());
    assert!(runner.run("initialization-owner".to_string(), TaskPayload {
        message: "Validate initialization".to_string(), ..Default::default()
    }).await.is_err());
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM mission_history WHERE agent_id = 'initialization-owner'")
        .fetch_one(&state.resources.pool).await.unwrap(), 0);
    let agent = state.registry.agents.get("initialization-owner").unwrap();
    assert_eq!(agent.health.status, "idle");
    assert_eq!(agent.version, 1);
    assert!(agent.state.active_mission.is_none());
}

#[tokio::test]
async fn finding_regression_terminal_write_failure_preserves_owned_mission_for_recovery() {
    let state = crate::test_support::state_with_agent("terminal-owner", "http://127.0.0.1:9/v1").await;
    sqlx::query("CREATE TRIGGER reject_terminal_status BEFORE UPDATE ON mission_history WHEN NEW.status = 'failed' BEGIN SELECT RAISE(ABORT, 'injected terminal failure'); END")
        .execute(&state.resources.pool).await.unwrap();
    let _lifecycle = state.registry.lock_agent("terminal-owner").await;
    let task = crate::routes::agent::spawn_agent_runner(state.clone(), "terminal-owner".to_string(), TaskPayload {
        message: "Validate terminal recovery".to_string(), cluster_id: Some("...".to_string()), ..Default::default()
    });
    drop(_lifecycle);
    assert!(matches!(task.await.unwrap(), Err(AppError::Sqlx(_))));
    let lifecycle = state.registry.lock_agent("terminal-owner").await;
    assert_eq!(sqlx::query_scalar::<_, String>("SELECT status FROM mission_history WHERE agent_id = 'terminal-owner'")
        .fetch_one(&state.resources.pool).await.unwrap(), "active");
    let mut agent = state.registry.agents.get("terminal-owner").unwrap().clone();
    assert_eq!(agent.health.status, "busy");
    assert!(agent.state.active_mission.is_some());
    assert!(!state.comms.active_runners.contains_key("terminal-owner"));
    // A permanent storage failure must remain visible and retain ownership.
    // Once storage recovers, the reaper uses the ordinary terminal transaction.
    sqlx::query("DROP TRIGGER reject_terminal_status").execute(&state.resources.pool).await.unwrap();
    agent.health.heartbeat_at = Some(chrono::Utc::now() - chrono::Duration::seconds(700));
    agent.version = crate::agent::persistence::save_agent_db(&state.resources.pool, &agent).await.unwrap();
    state.registry.agents.insert("terminal-owner".to_string(), agent);
    drop(lifecycle);
    // Drop cleanup may already have recovered after the rejecting trigger was removed.
    crate::agent::persistence::reap_stale_agents(&state, 300).await.unwrap();
    assert_eq!(sqlx::query_scalar::<_, String>("SELECT status FROM mission_history WHERE agent_id = 'terminal-owner'")
        .fetch_one(&state.resources.pool).await.unwrap(), "failed");
    assert_eq!(state.registry.agents.get("terminal-owner").unwrap().health.status, "idle");
}

#[tokio::test]
async fn finding_regression_cancelled_initialization_recovers_unclaimed_mission() {
    let state = crate::test_support::state_with_agent("cancel-initialization", "http://127.0.0.1:9/v1").await;
    let mut connections = Vec::new();
    for _ in 0..state.resources.pool.options().get_max_connections() {
        connections.push(state.resources.pool.acquire().await.unwrap());
    }
    let mut events = state.comms.event_tx.subscribe();
    let runner = AgentRunner::new(state.clone());
    let caller = tokio::spawn(async move {
        runner.run("cancel-initialization".to_string(), TaskPayload { message: "Initialize".to_string(), ..Default::default() }).await
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let event = events.recv().await.unwrap();
            if event["phase"] == "Initialization" { break; }
        }
        // Let initialization own its lifecycle lock and wait for SQL.
        while state.registry.try_lock_agent("cancel-initialization").is_ok() {
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    drop(connections);
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let statuses: Vec<String> = sqlx::query_scalar("SELECT status FROM mission_history WHERE agent_id = 'cancel-initialization'")
                .fetch_all(&state.resources.pool).await.unwrap();
            if statuses == ["failed"] && state.comms.mission_contexts.is_empty() { break; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
    let agent = state.registry.agents.get("cancel-initialization").unwrap().clone();
    assert_eq!(agent.health.status, "idle");
    assert!(agent.state.active_mission.is_none());
    assert_eq!(state.governance.active_agents.load(Ordering::SeqCst), 0);
}

// Metadata: [runner_tests]
