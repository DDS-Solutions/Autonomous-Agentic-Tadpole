//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Route Assembly (Gateway Orchestrator)**: Orchestrates the
//! high-speed mapping of REST and WebSocket handlers for the Tadpole
//! OS engine. Features **Sovereign Security Policy Enforcement**:
//! wraps protected `/v1` routes in `NEURAL_TOKEN` validation,
//! brute-force prevention, and rate-limiting middleware. Implements
//! **Static Asset Serving & SPA Fallback**: serves the React frontend
//! from the `dist/` directory with automated `index.html` resolution
//! for client-side routing. Includes **Feature-Gated Vector Memory**:
//! routes are conditionally compiled (`vector-memory`) to ensure
//! compatibility with diverse hardware targets (ROUT-01).
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: CORS origin mismatches causing frontend XHR
//!   failures, 401 Unauthorized due to incorrect Bearer tokens, or
//!   501 Not Implemented for disabled feature-gated memory routes.
//! - **Telemetry Link**: Search for `[router]` or `[Auth]` in
//!   `tracing` logs for request-id tracking and permission denials.
//! - **Trace Scope**: `server-rs::router`

use crate::error::AppError;
use crate::state::AppState;
use crate::{middleware, routes};
use axum::{
    response::IntoResponse,
    routing::{get, post, put},
    Router,
};
use std::sync::Arc;
use tower_http::services::{ServeDir, ServeFile};

/// Creates and configures the main Axum router.
/// 
/// ### 🔒 Gateway Orchestration
/// 1. **Middleware Stack**: Injects Request IDs, Rate Limits, and Auth Gates.
/// 2. **Static Assembly**: Routes `/v1` to the API and fallbacks to the React SPA 
///    for client-side routing.
/// 3. **Hardware Adaptation**: Conditionally compiles vector search routes 
///    based on if the `vector-memory` feature is active (ROUT-01).
pub fn create_router(app_state: Arc<AppState>) -> Router {
    // 1. Configure CORS
    let cors = middleware::cors::create_cors_layer();

    // 2. Build Protected API Routes
    let protected_routes = build_protected_v1_routes(app_state.clone());

    // 3. Build Engine Routes
    let engine_public = build_engine_public_routes();
    let engine_protected = build_engine_protected_routes(app_state.clone());

    // 4. Combine all /v1 routes and attach API-specific fallback
    let v1_routes = protected_routes
        .merge(engine_public)
        .merge(engine_protected)
        .fallback(not_found_handler);

    // 5. Resolve static file serving path.
    let static_dir = std::env::var("STATIC_DIR").unwrap_or_else(|_| "dist".to_string());

    let public_root_routes = Router::new()
        .route("/health", get(routes::health::health_check));

    let metrics_route = Router::new()
        .route("/metrics", get(routes::health::metrics_handler))
        .route_layer(axum::middleware::from_fn_with_state(
            app_state.clone(),
            middleware::auth::validate_token,
        ));

    let mut app = public_root_routes
        .merge(metrics_route)
        .nest("/v1", v1_routes)
        .with_state(app_state.clone())
        .layer(axum::extract::DefaultBodyLimit::max(256 * 1024))
        .layer(axum::middleware::from_fn_with_state(
            app_state.clone(),
            crate::middleware::boot::wait_for_system_ready,
        ))
        .layer(axum::middleware::from_fn(
            crate::middleware::auth_rate_limit::auth_brute_force_limiter,
        ))
        .layer(axum::middleware::from_fn(
            middleware::security_headers::inject_security_headers,
        ))
        .layer(axum::middleware::from_fn(
            middleware::request_id::inject_request_id,
        ))
        .layer(axum::middleware::from_fn(
            middleware::rate_limit::inject_rate_limit_headers,
        ))
        // TRAC-03: TraceLayer should be at the base to ensure all subsequent 
        // middleware have access to the request span.
        // Resiliency: Bypass span creation for high-frequency polling/telemetry routes
        // to prevent tracing-subscriber sharded slab registry desync/panic under concurrency load.
        .layer(tower_http::trace::TraceLayer::new_for_http().make_span_with(
            |request: &axum::http::Request<axum::body::Body>| {
                let path = request.uri().path();
                if path == "/v1/oversight/pending"
                    || path == "/v1/oversight/token-burn"
                    || path.starts_with("/v1/telemetry")
                    || path.starts_with("/v1/system/debug")
                    || path.starts_with("/v1/engine/ws")
                    || path.starts_with("/v1/engine/live-voice")
                    || path.starts_with("/v1/mcp/sse")
                    || path == "/health"
                    || path == "/metrics"
                    || path == "/v1/engine/health"
                {
                    tracing::Span::none()
                } else {
                    tracing::info_span!(
                        "http_request",
                        method = %request.method(),
                        uri = %request.uri(),
                        request_id = tracing::field::Empty,
                        trace_id = tracing::field::Empty,
                    )
                }
            },
        ))
        .layer(axum::middleware::from_fn(
            middleware::deprecation::deprecation_middleware,
        ))
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            std::time::Duration::from_secs(120),
        ))
        .layer(
            tower_http::compression::CompressionLayer::new()
                .br(true)
                .gzip(true)
                .zstd(true),
        )
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(|err: Box<dyn std::any::Any + Send + 'static>| {
            let details = if let Some(s) = err.downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = err.downcast_ref::<String>() {
                s.clone()
            } else {
                "Unhandled server panic".to_string()
            };
            tracing::error!("💥 [Router:CatchPanic] Unhandled handler panic: {}", details);
            AppError::InternalServerError(format!("Unhandled server panic: {}", details)).into_response()
        }))
        .layer(cors);

    // Static file serving with proper cache headers
    let static_path = std::path::Path::new(&static_dir);
    if static_path.exists() && static_path.is_dir() {
        tracing::info!("📦 Static file serving enabled from '{}'", static_dir);
        let serve_dir = ServeDir::new(&static_dir)
            .fallback(ServeFile::new(format!("{}/index.html", static_dir)));
        app = app.fallback_service(serve_dir);
    } else {
        tracing::info!(
            "📦 No '{}' directory found — static serving disabled (dev mode)",
            static_dir
        );
    }

    app
}

/// Routes requiring `NEURAL_TOKEN` authentication.
/// 
/// ### 🛡️ Sector Sovereignty
/// Wraps all core system management endpoints (Agents, Infra, Skills) in a 
/// mandatory Bearer token validation layer. 401/403 errors are handled by 
/// the `ProblemDetails` RFC 9457 error pipeline.
fn build_protected_v1_routes(app_state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .nest("/agents", build_agent_routes())
        .nest("/oversight", build_oversight_routes())
        .nest("/infra", build_infra_routes())
        .nest("/model-manager", build_model_manager_routes())
        .nest("/skills", build_skills_routes())
        .nest("/benchmarks", build_benchmark_routes())
        .nest("/continuity", build_continuity_routes())
        .nest("/docs", build_docs_routes())
        .nest("/system", build_system_routes())
        .nest("/governance", build_governance_routes())
        .nest("/sovereign", build_sovereign_routes())
        .nest("/intelligence", build_intelligence_routes())
        .nest("/knowledge", build_knowledge_routes())
        .nest("/iacp", build_iacp_routes())
        .nest("/a2a", build_a2a_routes())
        .nest("/cas", build_cas_routes())
        .nest("/missions", build_missions_routes())
        .route("/search/memory", build_search_memory_route())
        .route("/memory/search/bm25", get(routes::memory::bm25_search_handler))
        .route("/memory/search/hybrid", get(routes::memory::hybrid_rag_search_handler))
        .route("/env-schema", get(routes::env_schema::get_env_schema))
        .layer(axum::middleware::from_fn_with_state(
            app_state,
            middleware::auth::validate_token,
        ))
}

fn build_missions_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(routes::missions::get_missions_catalog))
        .route("/{id}/dossier", get(routes::missions::get_mission_dossier))
        .route("/{id}/pin", post(routes::missions::toggle_mission_pin))
        .route(
            "/{id}/worktrees",
            get(routes::missions::list_worktree_proposals),
        )
        .route(
            "/{id}/worktrees/{proposal_id}/merge",
            post(routes::missions::merge_worktree_proposal),
        )
        .route(
            "/{id}/worktrees/{proposal_id}/discard",
            post(routes::missions::discard_worktree_proposal),
        )
}

fn build_cas_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/history", get(routes::cas::get_cas_history_handler))
}

fn build_sovereign_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/missions/{id}/nodes/{leaf_id}/history",
            get(routes::sovereign_state::get_session_history),
        )
        .route(
            "/missions/{id}/nodes/{node_id}/revert",
            post(routes::sovereign_state::revert_to_node),
        )
        .route(
            "/missions/{id}/nodes/{node_id}/replay",
            post(routes::sovereign_state::replay_from_node),
        )
        .route(
            "/missions/{id}/leaves",
            get(routes::sovereign_state::get_mission_leaves),
        )
        .route(
            "/missions/{id}/nodes",
            post(routes::sovereign_state::append_session_node),
        )
}

fn build_intelligence_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/graph", get(routes::intelligence::get_code_graph))
        .route("/graph/rebuild", post(routes::intelligence::rebuild_code_graph))
        .route("/blast-radius", get(routes::intelligence::get_blast_radius))
        .route("/resolve", get(routes::intelligence::resolve_code_context))
        .route("/impacted-tests", get(routes::intelligence::get_impacted_tests))
}

fn build_governance_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/blueprints", get(routes::governance::list_blueprints))
        .route("/blueprints", post(routes::governance::save_blueprint))
        .route(
            "/blueprints/{id}",
            axum::routing::delete(routes::governance::delete_blueprint),
        )
        .route("/manifest", get(routes::governance::get_sovereign_manifest))
}

fn build_agent_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/graph", get(routes::agent::get_swarm_graph_handler))
        .route("/", get(routes::agent::get_agents))
        .route("/", post(routes::agent::create_agent))
        .route(
            "/{id}",
            get(routes::agent::get_agent)
                .put(routes::agent::update_agent)
                .delete(routes::agent::delete_agent),
        )
        .route("/{id}/tasks", post(routes::agent::send_task))
        .route("/{id}/reset", post(routes::agent::reset_agent))
        .route("/{id}/pause", post(routes::agent::pause_agent))
        .route("/{id}/resume", post(routes::agent::resume_agent))
        .route("/{id}/steer", post(routes::agent::steer_agent))
        .route("/{id}/mission", post(routes::agent::sync_mission))
        .route("/{id}/memories", build_agent_memory_route())
        .route(
            "/{id}/memories/{row_id}",
            build_agent_memory_delete_route(),
        )
        // ── Agentic Engine P0: Status Ledger ──────────────────────────────
        .route(
            "/{id}/status-ledger",
            get(routes::agentic_engine::get_status_ledger)
                .put(routes::agentic_engine::update_status_ledger),
        )
        // ── Agentic Engine P0: Task Claim Lock ────────────────────────────
        .route(
            "/{id}/tasks/{task_id}/claim",
            post(routes::agentic_engine::claim_task),
        )
        // ── Agentic Engine P0: Receipt Vocabulary ─────────────────────────
        .route(
            "/{id}/tasks/{task_id}/receipts",
            post(routes::agentic_engine::post_receipt),
        )
        // ── Agentic Engine P1: Context Packet ─────────────────────────────
        .route(
            "/{id}/context-packet",
            get(routes::agentic_engine::get_context_packet)
                .put(routes::agentic_engine::update_context_packet),
        )
        // ── Agentic Engine P1: Skill Subscriptions ───────────────────────
        .route(
            "/{id}/skills/subscribed",
            get(routes::agentic_engine::get_subscribed_skills),
        )
        .route(
            "/{id}/skills/{skill_id}/subscribe",
            post(routes::agentic_engine::subscribe_skill),
        )
        .route(
            "/{id}/skills/{skill_id}/approve",
            post(routes::agentic_engine::approve_skill),
        )
        // ── Agentic Engine Phase 3: Agent Maintenance Report ─────────────
        .route(
            "/{id}/maintenance-report",
            get(routes::agentic_engine::get_maintenance_report),
        )
}


fn build_oversight_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/{id}/decide", post(routes::oversight::decide_oversight))
        .route("/pending", get(routes::oversight::get_pending))
        .route("/ledger", get(routes::oversight::get_ledger))
        .route("/settings", get(routes::oversight::get_settings).put(routes::oversight::update_settings))
        // ── Agentic Engine Phase 3: Swarm Token Burn Aggregation ─────────
        .route("/token-burn", get(routes::oversight::get_token_burn))
        .route(
            "/security/quotas",
            get(routes::oversight::get_security_quotas),
        )
        .route(
            "/security/quotas/{id}",
            put(routes::oversight::update_agent_quota),
        )
        .route(
            "/security/missions/quotas",
            get(routes::oversight::get_mission_quotas),
        )
        .route(
            "/security/missions/{id}/quota",
            put(routes::oversight::update_mission_quota),
        )
        .route(
            "/security/audit-trail",
            get(routes::oversight::get_audit_trail),
        )
        .route("/security/health", get(routes::oversight::get_agent_health))
        .route(
            "/security/integrity",
            get(routes::oversight::get_integrity_status),
        )
        .route("/security/policies", get(routes::oversight::get_policies))
        .route("/security/policies", put(routes::oversight::update_policy))
        .route(
            "/security/policy-rules",
            get(routes::oversight::get_policy_rules).put(routes::oversight::upsert_policy_rule),
        )
        .route(
            "/security/policy-rules/{id}",
            axum::routing::delete(routes::oversight::delete_policy_rule),
        )
        .route(
            "/security/policies/simulate",
            post(routes::oversight::simulate_policy),
        )
        .route("/escalations", get(routes::oversight::list_escalations))
        .route(
            "/escalations/{id}/resolve",
            post(routes::oversight::resolve_escalation),
        )
}

fn build_infra_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/nodes", get(routes::nodes::get_nodes))
        .route("/nodes/discover", post(routes::nodes::discover_nodes))
}

fn build_model_manager_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/providers", get(routes::model_manager::get_providers))
        .route(
            "/providers/{id}",
            put(routes::model_manager::update_provider),
        )
        .route(
            "/providers/{id}",
            axum::routing::delete(routes::model_manager::delete_provider),
        )
        .route(
            "/providers/{id}/test",
            post(routes::model_manager::test_provider),
        )
        .route(
            "/providers/{id}/sync",
            post(routes::model_manager::sync_provider_models),
        )
        .route("/models", get(routes::model_manager::get_models))
        .route("/models/{id}", put(routes::model_manager::update_model))
        .route(
            "/models/{id}",
            axum::routing::delete(routes::model_manager::delete_model),
        )
        .route(
            "/model-store/catalog",
            get(routes::model_manager::get_model_catalog),
        )
        .route("/model-store/pull", post(routes::model_manager::pull_model))
}

fn build_skills_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(routes::skills::list_all_skills))
        .route("/manifests", get(routes::skills::list_manifests))
        .route("/manifests/{name}", get(routes::skills::get_manifest))
        .route("/mcp-tools", get(routes::mcp::list_mcp_tools))
        .route("/import", post(routes::skills::import_capability))
        .route("/promote", post(routes::skills::promote_artifact))
        .route("/register", post(routes::skills::register_capability))
        .route("/scan", post(routes::skills::scan_workspace_skills))
        .route("/proposals", get(routes::skills::list_capability_proposals))
        .route(
            "/proposals/{id}/resolve",
            post(routes::skills::resolve_capability_proposal),
        )
        .route(
            "/mcp-tools/{name}/execute",
            post(routes::mcp::execute_mcp_tool),
        )
        .route("/scripts/{name}", put(routes::skills::post_script))
        .route(
            "/scripts/{name}",
            axum::routing::delete(routes::skills::delete_script),
        )
        .route("/workflows/{name}", put(routes::skills::post_workflow))
        .route(
            "/workflows/{name}",
            axum::routing::delete(routes::skills::delete_workflow),
        )
        .route("/hooks/{name}", put(routes::skills::post_hook))
        .route(
            "/hooks/{name}",
            axum::routing::delete(routes::skills::delete_hook),
        )
        .layer(axum::extract::DefaultBodyLimit::max(2 * 1024 * 1024))
}

fn build_system_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/compute-profile", get(routes::system::get_compute_profile))
        .route("/debug/services", get(routes::system::debug_services))
        .route("/debug/queues", get(routes::system::debug_queues))
}

fn build_benchmark_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(routes::benchmarks::get_benchmarks))
        .route("/", post(routes::benchmarks::create_benchmark))
        .route("/readiness", post(routes::benchmarks::run_readiness_probe))
        .route(
            "/run/{id}",
            post(routes::benchmarks::trigger_benchmark),
        )
        .route("/{id}", get(routes::benchmarks::get_benchmark_history))
}

fn build_continuity_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/jobs", get(routes::continuity::list_jobs_handler))
        .route("/jobs", post(routes::continuity::create_job_handler))
        .route("/jobs/{id}", get(routes::continuity::get_job_handler))
        .route("/jobs/{id}", put(routes::continuity::update_job_handler))
        .route(
            "/jobs/{id}",
            axum::routing::delete(routes::continuity::delete_job_handler),
        )
        .route(
            "/jobs/{id}/runs",
            get(routes::continuity::list_job_runs_handler),
        )
        .route(
            "/workflows",
            get(routes::continuity::list_workflows_handler),
        )
        .route(
            "/workflows",
            post(routes::continuity::create_workflow_handler),
        )
        .route(
            "/workflows/{id}/steps",
            post(routes::continuity::add_workflow_step_handler),
        )
        .route(
            "/workflows/{id}",
            axum::routing::delete(routes::continuity::delete_workflow_handler),
        )
        .route(
            "/jobs/{id}/enable",
            post(routes::continuity::enable_job_handler),
        )
        .route(
            "/jobs/{id}/disable",
            post(routes::continuity::disable_job_handler),
        )
}

fn build_docs_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/knowledge", get(routes::docs::list_knowledge_docs))
        .route(
            "/knowledge/{category}/{name}",
            get(routes::docs::get_knowledge_doc),
        )
        .route(
            "/operations-manual",
            get(routes::docs::get_operations_manual),
        )
}

fn build_engine_public_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/engine/health", get(routes::health::health_check))
}

fn build_engine_protected_routes(app_state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/engine/ws", get(routes::ws::ws_handler))
        .route("/engine/live-voice", get(routes::ws::live_voice_handler))
        .route("/engine/deploy", post(routes::deploy::trigger_deploy))
        .route("/engine/pre-pr", post(routes::deploy::trigger_pre_pr))
        .route("/engine/kill", post(routes::engine_control::kill_agents))
        .route(
            "/engine/shutdown",
            post(routes::engine_control::shutdown_engine),
        )
        .route(
            "/engine/audio/capabilities",
            get(routes::audio::audio_capabilities),
        )
        .route(
            "/engine/transcribe",
            post(routes::audio::transcribe_audio)
                .layer(axum::extract::DefaultBodyLimit::max(26 * 1024 * 1024)),
        )
        .route("/engine/speak", post(routes::audio::text_to_speech))
        .route(
            "/engine/templates/install",
            post(routes::templates::install_template),
        )
        .route(
            "/engine/templates/installed",
            get(routes::templates::list_installed_templates),
        )
        .route(
            "/engine/templates/catalog",
            get(routes::templates::get_template_catalog),
        )
        .route(
            "/engine/templates/{id}",
            axum::routing::delete(routes::templates::uninstall_template),
        )
        .route("/api/pull", post(routes::model_manager::ollama_proxy_pull))
        // --- MCP Bridge Endpoints ---
        .route("/mcp/sse", get(crate::agent::mcp::transport::mcp_sse_handler))
        .route("/mcp/message", post(crate::agent::mcp::transport::mcp_message_handler))
        // ----------------------------
        .route_layer(axum::middleware::from_fn_with_state(
            app_state,
            middleware::auth::validate_token,
        ))
        .layer(axum::extract::DefaultBodyLimit::max(10 * 1024 * 1024))
}

// Memory feature gates
// These MethodRouters are conditionally compiled to prevent binary bloat 
// and runtime panics on low-power nodes without vector-database libraries.
fn build_agent_memory_route() -> axum::routing::MethodRouter<Arc<AppState>> {
    get(routes::memory::get_agent_memory).post(routes::memory::save_agent_memory)
}

fn build_agent_memory_delete_route() -> axum::routing::MethodRouter<Arc<AppState>> {
    axum::routing::delete(routes::memory::delete_agent_memory)
}

fn build_search_memory_route() -> axum::routing::MethodRouter<Arc<AppState>> {
    get(routes::memory::global_search)
}

fn build_knowledge_routes() -> Router<Arc<AppState>> {
    #[cfg(feature = "vector-memory")]
    let r = Router::new().route("/search", get(routes::knowledge::search_knowledge));
    #[cfg(not(feature = "vector-memory"))]
    let r = Router::new();

    r.route(
        "/",
        post(routes::knowledge::write_knowledge).get(routes::knowledge::list_knowledge),
    )
    .route(
        "/edges",
        post(routes::knowledge::add_knowledge_edge).get(routes::knowledge::list_knowledge_edges),
    )
    .route("/synthesize", post(routes::knowledge::synthesize_knowledge))
    .route("/{id}/confirm", post(routes::knowledge::confirm_knowledge))
    .route("/{id}/peers", get(routes::knowledge::get_knowledge_peers))
    .route(
        "/{id}",
        axum::routing::delete(routes::knowledge::delete_knowledge),
    )
}

fn build_iacp_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/negotiate", post(routes::iacp::negotiate_hire))
        .route("/hire", post(routes::iacp::execute_hire))
}

fn build_a2a_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/prepare", post(routes::a2a::prepare_transaction))
        .route("/commit", post(routes::a2a::commit_transaction))
        .route("/rollback", post(routes::a2a::rollback_transaction))
}

async fn not_found_handler() -> impl axum::response::IntoResponse {
    let (status, body) = crate::error::ProblemDetails::new(
        axum::http::StatusCode::NOT_FOUND,
        "Not Found",
        "The requested API endpoint does not exist or has been deprecated.".to_string(),
    );
    (status, body)
}



// Metadata: [router]
