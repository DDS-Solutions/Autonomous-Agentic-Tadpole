//! @docs ARCHITECTURE:TestSuites
//!
//! ### AI Assist Note
//! **Runner Tool Pipeline & Security Unit Tests**: Verifies CBS allow-listing, hierarchy
//! boundaries, policy deny gates, Aletheia verification rejections, quote/escape shell bypass
//! defense, Sapphire Gate enforcement, script fallback discovery, and SharedBlackboard facets.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Regression in pre-execution guards, shell validator, or blackboard Observe-mode block.
//! - **Telemetry Link**: Search `[tools_tests]` in cargo test logs.

use super::*;
use crate::agent::constants::*;
use crate::agent::runner::{AgentRunner, RunContext};
use crate::agent::types::{EngineAgent, ToolCall};
use crate::state::AppState;
use std::sync::Arc;

#[tokio::test]
async fn test_execute_tool_cbs_block() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext {
        agent_id: "worker-1".to_string(),
        ..Default::default()
    };

    let mut agent = EngineAgent::default();
    agent.identity.id = ctx.agent_id.clone();
    agent.capabilities.skills = vec!["allowed_skill".to_string()];
    state.registry.agents.insert(ctx.agent_id.clone(), agent);

    let fc = ToolCall {
        name: "forbidden_skill".to_string(),
        args: serde_json::json!({}),
    };

    let mut output = String::new();
    let mut usage = None;
    let result = runner
        .execute_tool(&ctx, &fc, &mut output, &mut usage, "")
        .await;

    assert!(result.is_ok());
    assert!(output.contains("Security Violation: Skill 'forbidden_skill' not in agent allowlist"));
    assert!(output.contains("| RECOVERY: Escalate"));
}

#[tokio::test]
async fn test_execute_tool_hierarchy_block() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext {
        agent_id: AGENT_CEO.to_string(),
        ..Default::default()
    };

    let mut agent = EngineAgent::default();
    agent.identity.id = ctx.agent_id.clone();
    state.registry.agents.insert(ctx.agent_id.clone(), agent);

    let fc = ToolCall {
        name: "spawn_subagent".to_string(),
        args: serde_json::json!({"agent_id": "worker"}),
    };

    let mut output = String::new();
    let mut usage = None;
    let result = runner
        .execute_tool(&ctx, &fc, &mut output, &mut usage, "")
        .await;

    assert!(result.is_ok());
    assert!(
        output.contains("Hierarchy Violation: As CEO, you are prohibited from direct worker recruitment.")
    );
    assert!(output.contains("| RECOVERY: Escalate"));
}

#[tokio::test]
async fn test_execute_tool_policy_deny() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext::default();

    state
        .security
        .permission_policy
        .set_mode("risky_tool", crate::security::permissions::PermissionMode::Deny)
        .await;

    let fc = ToolCall {
        name: "risky_tool".to_string(),
        args: serde_json::json!({}),
    };

    let mut output = String::new();
    let mut usage = None;
    let result = runner
        .execute_tool(&ctx, &fc, &mut output, &mut usage, "")
        .await;

    assert!(result.is_ok());
    assert!(output.contains("Security Violation: Policy for 'risky_tool' is set to DENY"));
    assert!(output.contains("| RECOVERY: Escalate"));
}

#[tokio::test]
async fn test_update_working_memory() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext {
        agent_id: "memory-agent".to_string(),
        ..Default::default()
    };

    let mut agent = EngineAgent::default();
    agent.identity.id = ctx.agent_id.clone();
    agent.state.active_mission = Some(serde_json::json!({"id": ctx.mission_id}));
    state.registry.agents.insert(ctx.agent_id.clone(), agent);

    let mut persisted = state.registry.agents.get(&ctx.agent_id).unwrap().clone();
    persisted.version =
        crate::agent::persistence::create_agent_db(&state.resources.pool, &persisted)
            .await
            .unwrap();
    state.registry.agents.insert(ctx.agent_id.clone(), persisted);

    let fc = ToolCall {
        name: "update_working_memory".to_string(),
        args: serde_json::json!({"memory": {"last_step": "initialized"}}),
    };

    let mut output = String::new();
    let result = runner
        .handle_update_working_memory(&ctx, &fc, &mut output)
        .await;

    assert!(result.is_ok());
    let agent = state.registry.agents.get(&ctx.agent_id).unwrap();
    assert_eq!(agent.state.working_memory["last_step"], "initialized");
}

#[test]
fn test_normalize_tool_name() {
    assert_eq!(normalize_tool_name("parity_guard"), "parity_guard");
    assert_eq!(normalize_tool_name("execution/parity_guard.py"), "parity_guard");
    assert_eq!(normalize_tool_name("./execution/security_scan.py"), "security_scan");
    assert_eq!(
        normalize_tool_name("execution\\verify_ai_context.py"),
        "verify_ai_context"
    );
    assert_eq!(
        normalize_tool_name("agent_generated/skills/custom_task.py"),
        "custom_task"
    );
    assert_eq!(normalize_tool_name("skills/auto_clean.sh"), "auto_clean");
    assert_eq!(normalize_tool_name("db_health_check.ps1"), "db_health_check");
}

#[test]
fn test_recursive_merge_json() {
    let mut base = serde_json::json!({
        "nested": {
            "key1": "val1",
            "key2": 42
        },
        "array": [1, 2],
        "unchanged": true
    });

    let patch = serde_json::json!({
        "nested": {
            "key2": 100,
            "key3": "new_val"
        },
        "new_top": "hello"
    });

    recursive_merge_json(&mut base, &patch);

    assert_eq!(base["nested"]["key1"], "val1");
    assert_eq!(base["nested"]["key2"], 100);
    assert_eq!(base["nested"]["key3"], "new_val");
    assert_eq!(base["unchanged"], true);
    assert_eq!(base["new_top"], "hello");
}

#[test]
fn test_pre_execution_guards_happy_failure_and_edge() {
    let mut ctx = RunContext {
        agent_id: "guard-tester".to_string(),
        mission_id: "mission-guard-1".to_string(),
        current_cost_usd: 1.25,
        budget_limit_usd: 5.00,
        safe_mode: false,
        ..Default::default()
    };

    let valid_token = ZeroTrustGuard::mint_token(&ctx.agent_id, &ctx.mission_id, ctx.authority_level);
    let read_fc = ToolCall {
        name: "read_file".to_string(),
        args: serde_json::json!({"file_path": "src/main.rs"}),
    };
    let write_fc = ToolCall {
        name: "write_file".to_string(),
        args: serde_json::json!({"filename": "src/lib.rs"}),
    };

    assert!(AgentRunner::validate_pre_execution_guards(&ctx, &read_fc, &valid_token).is_ok());
    assert!(AgentRunner::validate_pre_execution_guards(&ctx, &write_fc, &valid_token).is_ok());
    assert_eq!(extract_target_path(&read_fc.args), Some("src/main.rs"));
    assert_eq!(extract_target_path(&write_fc.args), Some("src/lib.rs"));

    let wrong_agent_token =
        ZeroTrustGuard::mint_token("other-agent", &ctx.mission_id, ctx.authority_level);
    let err_mismatch =
        AgentRunner::validate_pre_execution_guards(&ctx, &read_fc, &wrong_agent_token)
            .expect_err("Mismatched agent token must be rejected");
    assert!(err_mismatch
        .to_string()
        .contains("Invalid or expired CapabilityToken"));

    ctx.safe_mode = true;
    assert!(AgentRunner::validate_pre_execution_guards(&ctx, &read_fc, &valid_token).is_ok());
    let err_safe = AgentRunner::validate_pre_execution_guards(&ctx, &write_fc, &valid_token)
        .expect_err("Mutation tool in safe_mode must be blocked");
    assert!(err_safe.to_string().contains("Safe mode active"));

    ctx.safe_mode = false;
    ctx.accept_mode = crate::agent::types::AcceptMode::Observe;
    assert!(AgentRunner::validate_pre_execution_guards(&ctx, &read_fc, &valid_token).is_ok());
    let err_observe = AgentRunner::validate_pre_execution_guards(&ctx, &write_fc, &valid_token)
        .expect_err("Mutation tool in Observe mode must be blocked");
    assert!(err_observe
        .to_string()
        .contains("Observe (Shadow) mode active"));
    ctx.accept_mode = crate::agent::types::AcceptMode::Auto;

    ctx.safe_mode = false;
    ctx.current_cost_usd = 5.00;
    ctx.budget_limit_usd = 5.00;
    let err_budget = AgentRunner::validate_pre_execution_guards(&ctx, &read_fc, &valid_token)
        .expect_err("Exact budget ceiling equality must halt tool execution");
    assert!(err_budget.to_string().contains("Budget exhausted"));
}

#[tokio::test]
async fn test_resolve_script_fallback_skill_discovers_execution_scripts_and_enforces_oversight() {
    let dir = tempfile::tempdir().unwrap();
    let exec_dir = dir.path().join("execution");
    std::fs::create_dir_all(&exec_dir).unwrap();
    std::fs::write(exec_dir.join("probe_script.py"), "print('ok')\n").unwrap();

    let found = AgentRunner::resolve_script_fallback_skill(dir.path(), "probe_script")
        .await
        .expect("Should synthesize fallback skill for existing script");
    assert_eq!(found.name, "probe_script");
    assert_eq!(found.execution_command, "python execution/probe_script.py");
    assert!(found.oversight_required);

    let missing = AgentRunner::resolve_script_fallback_skill(dir.path(), "nonexistent_script").await;
    assert!(missing.is_none());
}

#[tokio::test]
async fn test_execute_tool_aletheia_gate_rejection() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext {
        agent_id: "worker-mutator".to_string(),
        ..Default::default()
    };

    let mut agent = EngineAgent::default();
    agent.identity.id = ctx.agent_id.clone();
    agent.capabilities.skills = vec!["write_file".to_string()];
    state.registry.agents.insert(ctx.agent_id.clone(), agent);

    let fc = ToolCall {
        name: "write_file".to_string(),
        args: serde_json::json!({
            "path": "src/core.rs",
            "blast_radius": 45,
            "content": "pub fn mutated() {}"
        }),
    };

    let mut output = String::new();
    let mut usage = None;
    let result = runner
        .execute_tool(&ctx, &fc, &mut output, &mut usage, "")
        .await;

    assert!(result.is_ok());
    assert!(output.contains("Aletheia Gate REJECTED mutation 'write_file'"));
    assert!(output.contains("exceeds safety threshold (15)"));
}

#[tokio::test]
async fn test_handle_execute_shell_blocks_quote_and_escape_bypasses() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext {
        agent_id: "worker-shell-bypass".to_string(),
        ..Default::default()
    };

    for malicious in [
        r#"python "-c" "__import__('os').system('id')""#,
        r#"python \-c "__import__('os').system('id')""#,
        r#"python ^-c "print(1)""#,
        r#"node "--eval=process.exit(1)""#,
        r#"cat .ssh/id_ed25519"#,
        r#"node --env-file=.env app.js"#,
    ] {
        let fc = ToolCall {
            name: "execute_shell".to_string(),
            args: serde_json::json!({ "command": malicious }),
        };
        let mut output = String::new();
        runner
            .handle_execute_shell(&ctx, &fc, &mut output)
            .await
            .unwrap();
        assert!(
            output.contains("SECURITY BLOCKED"),
            "Live handle_execute_shell failed to block bypass '{}': got '{}'",
            malicious,
            output
        );
        assert!(
            state.comms.oversight_queue.is_empty(),
            "Blocked shell command must never enqueue oversight"
        );
    }
}

#[tokio::test]
async fn test_handle_execute_shell_sandboxed_default_deny() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    state
        .governance
        .auto_approve_safe_skills
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let runner = AgentRunner::new(state.clone());
    let ctx = RunContext {
        agent_id: "worker-shell".to_string(),
        ..Default::default()
    };

    let mut agent = EngineAgent::default();
    agent.identity.id = ctx.agent_id.clone();
    agent.capabilities.skills = vec!["execute_shell".to_string()];
    state.registry.agents.insert(ctx.agent_id.clone(), agent);

    let state_resolver = state.clone();
    let saw_oversight = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let saw_oversight_clone = saw_oversight.clone();
    let resolver_task = tokio::spawn(async move {
        for _ in 0..100 {
            let pending_id = state_resolver
                .comms
                .oversight_resolvers
                .iter()
                .next()
                .map(|e| e.key().clone());
            if let Some(id) = pending_id {
                saw_oversight_clone.store(true, std::sync::atomic::Ordering::SeqCst);
                if let Some((_, tx)) = state_resolver.comms.oversight_resolvers.remove(&id) {
                    let _ = tx.send(crate::state::hubs::comm::OversightResolution::approved());
                }
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    });

    let fc = ToolCall {
        name: "execute_shell".to_string(),
        args: serde_json::json!({ "command": "echo test" }),
    };

    let mut output = String::new();
    let mut usage = None;
    let _ = runner
        .execute_tool(&ctx, &fc, &mut output, &mut usage, "")
        .await;
    let _ = resolver_task.await;

    assert!(
        saw_oversight.load(std::sync::atomic::Ordering::SeqCst),
        "execute_shell must ALWAYS enqueue Sapphire Gate oversight even when auto_approve_safe_skills=true"
    );
    assert!(
        output.contains("REJECTED by Oversight")
            || output.contains("Unsandboxed shell execution on host is disabled by default")
            || output.contains("SHELL OUTPUT"),
        "Unexpected output: {}",
        output
    );
}

#[tokio::test]
async fn test_blackboard_tools_facet_write_read_and_observe_block() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());

    let parent_ctx = RunContext {
        agent_id: "worker-a".to_string(),
        mission_id: "root-bb-mission".to_string(),
        root_mission_id: "root-bb-mission".to_string(),
        depth: 1,
        ..Default::default()
    };

    let sibling_ctx = RunContext {
        agent_id: "worker-b".to_string(),
        mission_id: "child-b-mission".to_string(),
        root_mission_id: "root-bb-mission".to_string(),
        depth: 1,
        accept_mode: crate::agent::types::AcceptMode::Observe,
        ..Default::default()
    };

    let scope_guard = state.comms.blackboard.scoped_mission("root-bb-mission");

    let write_fc = ToolCall {
        name: "blackboard_write".to_string(),
        args: serde_json::json!({
            "key": "findings#arch",
            "value": { "status": "ok", "modules": 4 },
            "tags": ["architecture"]
        }),
    };
    let mut write_out = String::new();
    let mut usage = None;
    runner
        .execute_tool(&parent_ctx, &write_fc, &mut write_out, &mut usage, "")
        .await
        .unwrap();
    assert!(write_out.contains("version: 1"));

    let read_fc = ToolCall {
        name: "blackboard_read".to_string(),
        args: serde_json::json!({ "key": "findings#arch" }),
    };
    let mut read_out = String::new();
    runner
        .execute_tool(&sibling_ctx, &read_fc, &mut read_out, &mut usage, "")
        .await
        .unwrap();
    assert!(read_out.contains("\"modules\": 4"));

    let mut blocked_out = String::new();
    runner
        .execute_tool(&sibling_ctx, &write_fc, &mut blocked_out, &mut usage, "")
        .await
        .unwrap();
    assert!(
        blocked_out.contains("Observe (Shadow) mode active: mutation tool 'blackboard_write' is blocked")
    );

    drop(scope_guard);
    assert!(state.comms.blackboard.get("root-bb-mission", "findings").is_none());
}

#[test]
fn test_manifest_and_dispatcher_have_full_registration_parity() {
    let manifest = manifest::load_core_tool_manifest();
    let dispatcher = dispatcher::Dispatcher::new();
    let manifest_names: std::collections::HashSet<&str> =
        manifest.iter().map(|d| d.name.as_str()).collect();

    for def in &manifest {
        assert!(
            dispatcher.registry.get(&def.name).is_some(),
            "Manifest tool '{}' must be registered in Dispatcher",
            def.name
        );
    }

    // Bidirectional parity: every tool registered in Dispatcher must also be documented in Manifest
    for registered in dispatcher.registry.list_tools() {
        assert!(
            manifest_names.contains(registered.name.as_str()),
            "Dispatcher tool '{}' is missing from core tool manifest",
            registered.name
        );
    }

    // Critical previously-missing tools must all be registered and discoverable
    for required in [
        "patch_file",
        "grep_search",
        "list_file_symbols",
        "get_symbol_body",
        "get_symbol_context",
        "get_impacted_tests",
        "search_mission_knowledge",
        "pin_mission",
        "propose_capability",
        "request_peer_audit",
        "submit_peer_review",
        "query_financial_logs",
        "archive_to_vault",
        "recruit_specialist",
        "notify_discord",
    ] {
        assert!(
            dispatcher.registry.get(required).is_some(),
            "Expected core tool '{}' to be registered in ToolRegistry",
            required
        );
    }
}

#[test]
fn test_secret_path_filter_allows_source_code_blocks_credentials() {
    use crate::utils::security::is_prohibited_secret_path;

    // Legitimate engine source files must NOT be blocked
    assert!(!is_prohibited_secret_path("server-rs/src/agent/tokenizer.rs"));
    assert!(!is_prohibited_secret_path("server-rs/src/secret_redactor.rs"));
    assert!(!is_prohibited_secret_path("crates/tadpole-intelligence/src/graph/key.rs"));
    assert!(!is_prohibited_secret_path("server-rs/src/routes/token_rotation_tests.rs"));
    assert!(!is_prohibited_secret_path(".env.example"));
    assert!(!is_prohibited_secret_path(".env.schema"));

    // Actual secrets & databases MUST be blocked
    assert!(is_prohibited_secret_path(".env"));
    assert!(is_prohibited_secret_path(".env.local"));
    assert!(is_prohibited_secret_path("certs/server.pem"));
    assert!(is_prohibited_secret_path("certs/private.key"));
    assert!(is_prohibited_secret_path("credentials.json"));
    assert!(is_prohibited_secret_path("token.json"));
    assert!(is_prohibited_secret_path("data/tadpole.db"));
}

#[tokio::test]
async fn test_patch_file_paginated_read_recursive_grep_and_oversight_diff_preview() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state.clone());
    let temp = tempfile::tempdir().unwrap();

    // Seed nested workspace files including a large 400-line file
    std::fs::create_dir_all(temp.path().join("src/nested")).unwrap();
    let big_body: String = (1..=400)
        .map(|i| format!("pub fn helper_{}() -> usize {{ {} }}\n", i, i))
        .collect();
    std::fs::write(temp.path().join("src/nested/big.rs"), &big_body).unwrap();
    std::fs::write(temp.path().join(".env"), "NEURAL_TOKEN=supersecret\n").unwrap();

    let ctx = RunContext {
        agent_id: "worker-edit".to_string(),
        workspace_root: temp.path().to_path_buf(),
        fs_adapter: crate::adapter::filesystem::FilesystemAdapter::new(temp.path().to_path_buf()),
        skills: vec![
            "read_file".to_string(),
            "write_file".to_string(),
            "grep_search".to_string(),
        ],
        ..Default::default()
    };

    // 1. Paginated read_file reads exact line range > 8KB cleanly
    let mut usage = None;
    let read_fc = ToolCall {
        name: "read_file".to_string(),
        args: serde_json::json!({
            "filename": "src/nested/big.rs",
            "start_line": 350,
            "end_line": 355
        }),
    };
    let read_out = runner.handle_read_file(&ctx, &read_fc, &mut usage).await.unwrap();
    assert!(read_out.contains("[Lines 350-355 of 400]"));
    assert!(read_out.contains("L350: pub fn helper_350()"));
    assert!(read_out.contains("L355: pub fn helper_355()"));

    // 2. Recursive regex grep_search accepts schema `query`/`path` AND skips `.env`
    let grep_fc = ToolCall {
        name: "grep_search".to_string(),
        args: serde_json::json!({
            "query": "fn helper_35[0-2]\\(",
            "path": "."
        }),
    };
    let grep_out = runner.handle_grep_search(&ctx, &grep_fc, &mut usage).await.unwrap();
    assert!(grep_out.contains("src/nested/big.rs"));
    assert!(grep_out.contains("350: pub fn helper_350()"));
    assert!(grep_out.contains("352: pub fn helper_352()"));
    assert!(!grep_out.contains("supersecret"));

    // 3. Invalid regex returns structured Validation error
    let bad_grep = ToolCall {
        name: "grep_search".to_string(),
        args: serde_json::json!({ "query": "[unclosed", "path": "." }),
    };
    assert!(matches!(
        runner.handle_grep_search(&ctx, &bad_grep, &mut usage).await,
        Err(error::ToolExecutionError::Validation(_))
    ));

    // 4. Surgical patch_file modifies only the target line and rejects non-matching targets
    let patch_fc = ToolCall {
        name: "patch_file".to_string(),
        args: serde_json::json!({
            "filename": "src/nested/big.rs",
            "target": "pub fn helper_350() -> usize { 350 }",
            "replacement": "pub fn helper_350() -> usize { 999 }"
        }),
    };
    let patch_out = runner.handle_patch_file(&ctx, &patch_fc).await.unwrap();
    assert!(patch_out.contains("Successfully patched src/nested/big.rs"));
    let updated = std::fs::read_to_string(temp.path().join("src/nested/big.rs")).unwrap();
    assert!(updated.contains("helper_350() -> usize { 999 }"));
    assert!(updated.contains("helper_1() -> usize { 1 }"));
    assert!(updated.contains("helper_400() -> usize { 400 }"));

    // Non-matching target fails with Validation and preserves disk state
    let miss_patch = ToolCall {
        name: "patch_file".to_string(),
        args: serde_json::json!({
            "filename": "src/nested/big.rs",
            "target": "does_not_exist_snippet",
            "replacement": "noop"
        }),
    };
    assert!(matches!(
        runner.handle_patch_file(&ctx, &miss_patch).await,
        Err(error::ToolExecutionError::Validation(_))
    ));

    // 5. Oversight diff preview works for spec-compliant `filename` on both write_file & patch_file
    let (write_preview, write_paths) = crate::agent::runner::oversight::build_redacted_action_preview(
        "write_file",
        &serde_json::json!({"filename": "src/nested/big.rs", "content": "new content"}),
        temp.path(),
    );
    assert!(write_preview.is_some());
    assert_eq!(write_paths, vec!["src/nested/big.rs"]);

    let (patch_preview, patch_paths) = crate::agent::runner::oversight::build_redacted_action_preview(
        "patch_file",
        &patch_fc.args,
        temp.path(),
    );
    let preview_str = patch_preview.expect("patch_file must produce diff preview");
    assert!(preview_str.contains("-pub fn helper_350() -> usize { 350 }"));
    assert!(preview_str.contains("+pub fn helper_350() -> usize { 999 }"));
    assert_eq!(patch_paths, vec!["src/nested/big.rs"]);
}

#[tokio::test]
async fn test_default_build_hybrid_rag_vault_and_long_term_memory_hot_reload() {
    let state = Arc::new(AppState::new_mock().await);
    let runner = AgentRunner::new(state.clone());

    // 1. Seed directives/LONG_TERM_MEMORY.md and a local BM25 doc in the isolated test base_dir
    let directives_dir = state.base_dir.join("directives");
    let docs_dir = state.base_dir.join("docs");
    std::fs::create_dir_all(&directives_dir).unwrap();
    std::fs::create_dir_all(&docs_dir).unwrap();

    let ltm_path = directives_dir.join("LONG_TERM_MEMORY.md");
    std::fs::write(&ltm_path, "# LTM v1\nPrefer surgical patch_file edits.\n").unwrap();
    std::fs::write(
        docs_dir.join("SANDBOX_GUIDE.md"),
        "# Sandbox Guide\nLocal gemma4 sandbox runs with zero cloud embeddings via Hybrid BM25.\n",
    )
    .unwrap();

    let ltm_v1 = state.resources.get_memory_context().await.unwrap();
    assert!(ltm_v1.contains("LTM v1"));

    // 2. Modify LONG_TERM_MEMORY.md (simulating Agent 99 debrief) and verify mtime hot-reload
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    std::fs::write(
        &ltm_path,
        "# LTM v2\nAgent 99 debrief: Hybrid RRF memory is live on default builds.\n",
    )
    .unwrap();
    let ltm_v2 = state.resources.get_memory_context().await.unwrap();
    assert!(
        ltm_v2.contains("LTM v2"),
        "get_memory_context must hot-reload updated LONG_TERM_MEMORY.md, got: {ltm_v2}"
    );

    // 3. Archive nugget to global vault on default build (no vector-memory feature, no API key)
    let ctx = RunContext {
        agent_id: "local-specialist".to_string(),
        mission_id: "mission-hybrid-rag-test".to_string(),
        workspace_root: state.base_dir.clone(),
        ..Default::default()
    };
    let archive_fc = ToolCall {
        name: "archive_to_global_vault".to_string(),
        args: serde_json::json!({
            "topic": "worktree-isolation",
            "content": "Sub-agents inherit their parent worktree root cleanly without extra clones."
        }),
    };
    let archive_res = runner
        .handle_archive_to_global_vault(&ctx, &archive_fc)
        .await
        .unwrap();
    assert!(
        archive_res.contains("GLOBAL ARCHIVE SUCCESS"),
        "Default build vault archive must succeed, got: {archive_res}"
    );

    // 4. Search global vault + mission knowledge + gather_global_intelligence on default build
    let search_vault_fc = ToolCall {
        name: "search_global_vault".to_string(),
        args: serde_json::json!({ "query": "worktree isolation clones" }),
    };
    let vault_hits = runner
        .handle_search_global_vault(&ctx, &search_vault_fc)
        .await
        .unwrap();
    assert!(
        vault_hits.contains("GLOBAL INTELLIGENCE RETRIEVED")
            && vault_hits.contains("inherit their parent worktree"),
        "Default build global vault search must return persisted nuggets, got: {vault_hits}"
    );

    let search_mission_fc = ToolCall {
        name: "search_mission_knowledge".to_string(),
        args: serde_json::json!({ "query": "gemma4 sandbox Hybrid BM25" }),
    };
    let mission_hits = runner
        .handle_search_mission_knowledge(&ctx, &search_mission_fc)
        .await
        .unwrap();
    assert!(
        mission_hits.contains("SEARCH RESULTS FOR") && mission_hits.contains("SANDBOX_GUIDE"),
        "Default build search_mission_knowledge must return local BM25/SQLite hits, got: {mission_hits}"
    );

    let gathered = runner
        .gather_global_intelligence(&ctx, "worktree isolation")
        .await
        .unwrap();
    assert!(
        gathered.contains("UNTRUSTED_EXTERNAL_DATA")
            && gathered.contains("inherit their parent worktree"),
        "gather_global_intelligence must fence and return default-build hybrid RAG hits, got: {gathered}"
    );
}

#[tokio::test]
async fn test_aletheia_escalates_high_blast_radius_for_surgical_patch_file() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state);
    let ctx = RunContext {
        agent_id: "worker-surgical".to_string(),
        ..Default::default()
    };
    let patch_fc = ToolCall {
        name: "patch_file".to_string(),
        args: serde_json::json!({
            "filename": "src/core.rs",
            "target": "old",
            "replacement": "new",
            "blast_radius": 45
        }),
    };
    let mut validation = security::ValidationResult {
        oversight_required: false,
        oversight_reason: String::new(),
        dual_control_required: false,
        aletheia_verdict: None,
    };

    runner
        .evaluate_aletheia_gate(&ctx, &patch_fc, &mut validation, None)
        .await
        .expect("High blast radius on surgical patch_file must escalate to Oversight rather than hard-reject");
    assert!(validation.oversight_required);
    assert_eq!(
        validation.aletheia_verdict.as_deref(),
        Some("escalated_blast_radius")
    );
}

#[tokio::test]
async fn test_parameter_smuggling_and_fr11_normalized_prefix_blocked() {
    use crate::agent::runner::tools::security::{DefaultSecurityManager, SecurityManager};
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state);
    let sec_mgr = DefaultSecurityManager;

    let mut ctx = RunContext {
        agent_id: "worker-smuggle".to_string(),
        execution_plane: crate::agent::types::ExecutionPlane::SmbDigitalTwin,
        ..Default::default()
    };
    ctx.mandate.path_boundary = Some("docs".to_string());

    // 1. Parameter smuggling with conflicting path & filename MUST fail closed
    let smuggled_fc = ToolCall {
        name: "patch_file".to_string(),
        args: serde_json::json!({
            "path": "docs/ok.md",
            "filename": "server-rs/src/router.rs",
            "target": "old",
            "replacement": "new"
        }),
    };
    let smuggle_err = sec_mgr
        .pre_validate(&runner, &ctx, &smuggled_fc)
        .await
        .expect_err("Conflicting path aliases must fail closed");
    assert!(
        matches!(smuggle_err, error::ToolExecutionError::SecurityBlocked(ref m) if m.contains("Conflicting path parameter aliases")),
        "Unexpected error: {:?}",
        smuggle_err
    );

    // 2. FR-11 Plane 2 relative prefix bypass (`./server-rs/...`) MUST fail closed
    let rel_bypass_fc = ToolCall {
        name: "patch_file".to_string(),
        args: serde_json::json!({
            "filename": "./server-rs/src/main.rs",
            "target": "old",
            "replacement": "new"
        }),
    };
    let fr11_err = sec_mgr
        .pre_validate(&runner, &ctx, &rel_bypass_fc)
        .await
        .expect_err("FR-11 must block ./server-rs/ mutations");
    assert!(matches!(fr11_err, error::ToolExecutionError::SecurityBlocked(_)));

    // 3. `dir` alias on grep_search MUST honor Mandate.path_boundary & conflict checks
    let dir_escape_fc = ToolCall {
        name: "grep_search".to_string(),
        args: serde_json::json!({ "dir": "server-rs/src", "query": "router" }),
    };
    let dir_err = sec_mgr
        .pre_validate(&runner, &ctx, &dir_escape_fc)
        .await
        .expect_err("grep_search dir outside Mandate.path_boundary must fail closed");
    assert!(matches!(dir_err, error::ToolExecutionError::SecurityBlocked(_)));

    let dir_conflict_fc = ToolCall {
        name: "grep_search".to_string(),
        args: serde_json::json!({ "path": "docs", "dir": "server-rs/src", "query": "router" }),
    };
    assert!(matches!(
        sec_mgr.pre_validate(&runner, &ctx, &dir_conflict_fc).await,
        Err(error::ToolExecutionError::SecurityBlocked(_))
    ));

    // 4. delete_file on secret file via `path` alias MUST fail closed
    let del_secret_fc = ToolCall {
        name: "delete_file".to_string(),
        args: serde_json::json!({ "path": ".env" }),
    };
    assert!(matches!(
        runner.handle_delete_file(&ctx, &del_secret_fc).await,
        Err(error::ToolExecutionError::SecurityBlocked(_))
    ));
}

#[tokio::test]
async fn test_patch_file_crlf_multiline_preserves_crlf_and_blocks_secrets() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let runner = AgentRunner::new(state);
    let temp = tempfile::tempdir().unwrap();

    // Create a Windows CRLF multi-line Rust source file
    let crlf_content = "fn alpha() {\r\n    let x = 1;\r\n    let y = 2;\r\n}\r\n";
    std::fs::write(temp.path().join("win.rs"), crlf_content).unwrap();
    std::fs::write(temp.path().join(".env_prod"), "SECRET=abc\n").unwrap();
    std::fs::write(temp.path().join(".npmrc"), "//registry/:_authToken=xyz\n").unwrap();

    let ctx = RunContext {
        agent_id: "worker-crlf".to_string(),
        workspace_root: temp.path().to_path_buf(),
        fs_adapter: crate::adapter::filesystem::FilesystemAdapter::new(temp.path().to_path_buf()),
        skills: vec!["read_file".to_string(), "write_file".to_string()],
        ..Default::default()
    };

    // LLM supplies LF multi-line target against CRLF file on disk
    let patch_fc = ToolCall {
        name: "patch_file".to_string(),
        args: serde_json::json!({
            "filename": "win.rs",
            "target": "    let x = 1;\n    let y = 2;",
            "replacement": "    let x = 10;\n    let y = 20;"
        }),
    };
    let res = runner.handle_patch_file(&ctx, &patch_fc).await.unwrap();
    assert!(res.contains("Successfully patched win.rs"));

    let written = std::fs::read_to_string(temp.path().join("win.rs")).unwrap();
    assert_eq!(
        written,
        "fn alpha() {\r\n    let x = 10;\r\n    let y = 20;\r\n}\r\n",
        "CRLF multi-line patch must match LF targets and preserve CRLF line endings"
    );

    // Workspace read_file & patch_file MUST block secret files (.env_prod, .npmrc)
    let mut usage = None;
    for secret in [".env_prod", ".npmrc"] {
        let rf = ToolCall {
            name: "read_file".to_string(),
            args: serde_json::json!({ "filename": secret }),
        };
        assert!(matches!(
            runner.handle_read_file(&ctx, &rf, &mut usage).await,
            Err(error::ToolExecutionError::SecurityBlocked(_))
        ));
    }

    // VerificationGate must include `patch_file` even with no synthetic blast_radius arg
    let gate = crate::agent::verification_gate::VerificationGate::default();
    assert!(
        gate.requires_verification(&crate::agent::verification_gate::MutationProposal {
            agent_id: "worker-crlf".to_string(),
            skill_name: "patch_file".to_string(),
            parameters: serde_json::json!({ "filename": "win.rs" }),
            affected_path: Some("win.rs".to_string()),
            reported_blast_radius: 1,
            oversight_required: false,
        }),
        "patch_file must require Aletheia verification even without explicit blast_radius arg"
    );
}

#[tokio::test]
async fn test_persist_local_institutional_memory_errors_when_no_table_writable() {
    let empty_pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let err = crate::services::rag_fusion::persist_local_institutional_memory(
        &empty_pool,
        "ghost-agent",
        "m-none",
        "topic",
        "content",
    )
    .await;
    assert!(
        err.is_err(),
        "persist_local_institutional_memory must return Err when zero rows are persisted"
    );
}

// Metadata: [tests]
