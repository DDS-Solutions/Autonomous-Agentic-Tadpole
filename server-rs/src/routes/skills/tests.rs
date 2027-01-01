//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **Skills Routes Unit Tests**: Extracted sibling unit tests for `server-rs/src/routes/skills.rs`.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Unit assertion failure in `skills` test suite.
//! - **Telemetry Link**: Search `[skills_tests]` in test logs.

use super::*;

#[tokio::test]
async fn test_capability_proposal_lifecycle() {
    let state = Arc::new(AppState::new_mock().await);

    // 1. Promote an artifact
    let promote_payload = PromotePayload {
        name: "test_auto_skill".to_string(),
        description: "An automated skill created by an agent".to_string(),
        cap_type: "skill".to_string(),
        content: "print('hello from proposed skill')".to_string(),
        agent_id: "agent-001".to_string(),
        mission_id: Some("mission-alpha".to_string()),
    };

    let promote_res = promote_artifact(
        axum::extract::State(state.clone()),
        Json(promote_payload),
    ).await;
    assert!(promote_res.is_ok(), "Promote artifact must succeed");

    // 2. List pending proposals
    let list_res = list_capability_proposals(
        axum::extract::State(state.clone()),
    ).await;
    assert!(list_res.is_ok(), "List proposals must succeed without SQL or type decode error");

    // 3. Query proposals from DB to verify id is string UUID and content is stored
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT id, name, status FROM capability_proposals WHERE name = 'test_auto_skill'",
    )
    .fetch_optional(&state.resources.pool)
    .await
    .unwrap();

    assert!(row.is_some(), "Proposal must exist in database");
    let (proposal_id, name, status) = row.unwrap();
    assert_eq!(name, "test_auto_skill");
    assert_eq!(status, "pending");

    // 4. Resolve proposal (Approve)
    let resolve_res = resolve_capability_proposal(
        axum::extract::Path(proposal_id.clone()),
        axum::extract::State(state.clone()),
        Json(ResolveProposalPayload {
            decision: "approved".to_string(),
        }),
    ).await;
    assert!(resolve_res.is_ok(), "Resolve capability proposal must succeed");

    // Verify status is approved
    let updated_status: (String,) = sqlx::query_as(
        "SELECT status FROM capability_proposals WHERE id = ?",
    )
    .bind(&proposal_id)
    .fetch_one(&state.resources.pool)
    .await
    .unwrap();

    assert_eq!(updated_status.0, "approved");
}

#[tokio::test]
async fn test_put_script_rejects_path_body_name_mismatch() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let payload = SkillDefinition {
        id: None,
        name: "other_name".to_string(),
        description: "desc".to_string(),
        execution_command: "echo hi".to_string(),
        schema: serde_json::json!({}),
        oversight_required: true,
        doc_url: None,
        tags: None,
        full_instructions: None,
        negative_constraints: None,
        verification_script: None,
        category: "user".to_string(),
    };

    let res = post_script(
        axum::extract::Path("expected_name".to_string()),
        axum::extract::State(state.clone()),
        Json(payload),
    )
    .await;
    assert!(matches!(res, Err(AppError::BadRequest(_))));

    // Reject newline/frontmatter injection and traversal in Path(name)
    let bad_wf = WorkflowDefinition {
        id: None,
        name: "bad\n---\ninjected".to_string(),
        content: "hello".to_string(),
        doc_url: None,
        tags: None,
        category: "user".to_string(),
    };
    let wf_res = post_workflow(
        axum::extract::Path("bad\n---\ninjected".to_string()),
        axum::extract::State(state.clone()),
        Json(bad_wf),
    )
    .await;
    assert!(matches!(wf_res, Err(AppError::BadRequest(_))));

    // DELETE nonexistent skill returns 404 NotFound (not 200 OK)
    let del_res = delete_script(
        axum::extract::Path("definitely_missing_skill_xyz".to_string()),
        axum::extract::State(state.clone()),
    )
    .await;
    assert!(matches!(del_res, Err(AppError::NotFound(_))));

    // DELETE traversal name returns 400 BadRequest
    let trav_res = delete_script(
        axum::extract::Path("../outside".to_string()),
        axum::extract::State(state),
    )
    .await;
    assert!(matches!(trav_res, Err(AppError::BadRequest(_))));
}

#[tokio::test]
async fn test_promote_and_resolve_hook_and_primitive_json_proposals() {
    let state = Arc::new(AppState::new_mock().await);

    // (a) Plain-text hook proposal -> promote includes default hook_type/active -> resolve succeeds (200) -> second resolve returns 409 Conflict
    let hook_name = "test_pass3_plain_hook";
    let promote_hook = promote_artifact(
        axum::extract::State(state.clone()),
        Json(PromotePayload {
            name: hook_name.to_string(),
            description: "Plain text hook".to_string(),
            cap_type: "hook".to_string(),
            content: "echo post-analysis-ok".to_string(),
            agent_id: "agent-001".to_string(),
            mission_id: Some("mission-p3".to_string()),
        }),
    )
    .await;
    assert!(promote_hook.is_ok(), "Plain-text hook promotion must succeed");

    let (hook_id,): (String,) = sqlx::query_as(
        "SELECT id FROM capability_proposals WHERE name = ? ORDER BY created_at DESC LIMIT 1",
    )
    .bind(hook_name)
    .fetch_one(&state.resources.pool)
    .await
    .unwrap();

    let first_resolve = resolve_capability_proposal(
        axum::extract::Path(hook_id.clone()),
        axum::extract::State(state.clone()),
        Json(ResolveProposalPayload {
            decision: "approved".to_string(),
        }),
    )
    .await;
    assert!(
        first_resolve.is_ok(),
        "Approving plain-text promoted hook must succeed with 200 OK, got: {:?}",
        first_resolve.err()
    );

    let second_resolve = resolve_capability_proposal(
        axum::extract::Path(hook_id),
        axum::extract::State(state.clone()),
        Json(ResolveProposalPayload {
            decision: "approved".to_string(),
        }),
    )
    .await;
    assert!(
        matches!(second_resolve, Err(AppError::Conflict(_))),
        "Re-resolving an already-resolved proposal must fail with 409 Conflict"
    );

    // (b) Edge case: bare JSON primitive `"123"` promoted as hook or workflow must wrap into valid JSON object and resolve cleanly
    let prim_wf_name = "test_pass3_prim_wf";
    let promote_prim = promote_artifact(
        axum::extract::State(state.clone()),
        Json(PromotePayload {
            name: prim_wf_name.to_string(),
            description: "Primitive JSON literal content".to_string(),
            cap_type: "workflow".to_string(),
            content: "123".to_string(),
            agent_id: "agent-001".to_string(),
            mission_id: None,
        }),
    )
    .await;
    assert!(promote_prim.is_ok());

    let (wf_id,): (String,) = sqlx::query_as(
        "SELECT id FROM capability_proposals WHERE name = ? ORDER BY created_at DESC LIMIT 1",
    )
    .bind(prim_wf_name)
    .fetch_one(&state.resources.pool)
    .await
    .unwrap();

    let wf_resolve = resolve_capability_proposal(
        axum::extract::Path(wf_id),
        axum::extract::State(state.clone()),
        Json(ResolveProposalPayload {
            decision: "approved".to_string(),
        }),
    )
    .await;
    assert!(
        wf_resolve.is_ok(),
        "Primitive-JSON promoted workflow must resolve cleanly, got: {:?}",
        wf_resolve.err()
    );

    // Clean up generated test artifacts so the repository data/ dir remains pristine
    let _ = delete_hook(axum::extract::Path(hook_name.to_string()), axum::extract::State(state.clone())).await;
    let _ = delete_workflow(axum::extract::Path(prim_wf_name.to_string()), axum::extract::State(state)).await;
}

// Metadata: [skills_tests]
