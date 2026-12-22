//! @docs ARCHITECTURE:Agent
//!
//! ### AI Assist Note
//! **Model Manager Unit & Security Regression Tests**: Verifies transport URL guards,
//! privacy mode isolation, stored API key exfiltration prevention, and trusted peer pull auth.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[model_manager_tests]` in cargo test logs.

use super::*;
use super::transport::{anthropic_fallback_models, ProtocolRouter};


#[test]
fn test_model_manager_router_and_transport_happy_failure_and_edge() {
    // (a) Happy Path: ProtocolRouter URL construction, discovery parsing, and HTTPS/local transport validation
    let google_router = ProtocolRouter::from_protocol("google");
    assert_eq!(
        google_router.build_models_url("google", "", true),
        "https://generativelanguage.googleapis.com/v1/models"
    );
    let google_body = serde_json::json!({
        "models": [
            {"name": "models/gemini-2.5-pro"},
            {"name": "models/gemini-2.5-flash"}
        ]
    });
    assert_eq!(
        google_router.parse_discovery_response(
            &google_body,
            "https://generativelanguage.googleapis.com/v1/models"
        ),
        vec!["gemini-2.5-pro".to_string(), "gemini-2.5-flash".to_string()]
    );

    let ollama_router = ProtocolRouter::from_protocol("ollama");
    assert_eq!(
        ollama_router.build_models_url("ollama", "http://127.0.0.1:11434", true),
        "http://127.0.0.1:11434/api/tags"
    );
    assert!(validate_provider_transport_url("https://api.openai.com/v1/models", true).is_ok());
    assert!(validate_provider_transport_url("http://127.0.0.1:11434/api/tags", true).is_ok());
    assert!(
        validate_provider_transport_url("http://192.168.1.50:11434/api/tags", true).is_ok()
    );

    // (b) Failure Path (Input Validation & SEC-01): External unencrypted HTTP with API key and malformed URLs
    let insecure_err = validate_provider_transport_url("http://api.openai.com/v1/models", true)
        .expect_err("External HTTP with API key must be blocked by SEC-01");
    assert!(
        matches!(insecure_err, AppError::BadRequest(msg) if msg.contains("Insecure transmission blocked"))
    );

    let malformed_err = validate_provider_transport_url("not a valid url", true)
        .expect_err("Malformed URL must return BadRequest");
    assert!(
        matches!(malformed_err, AppError::BadRequest(msg) if msg.contains("Malformed provider URL"))
    );

    // (c) Edge Case Path: Trailing slashes, cloud vs. local 0.0 pricing normalization, and Anthropic fallback list
    let openai_router = ProtocolRouter::from_protocol("openai");
    assert_eq!(
        openai_router.build_models_url("openai", "https://custom.endpoint.io/v1///", false),
        "https://custom.endpoint.io/v1/models"
    );
    assert_eq!(anthropic_fallback_models().len(), 4);

    let mut cloud_entry = ModelEntry {
        provider_id: "openai".to_string(),
        input_cost_per_m: Some(0.0),
        output_cost_per_m: Some(0.0),
        ..ModelEntry::default()
    };
    enrich_and_normalize_model_entry(&mut cloud_entry, "gpt-4o");
    assert_eq!(cloud_entry.input_cost_per_m, None);
    assert_eq!(cloud_entry.output_cost_per_m, None);

    let mut local_entry = ModelEntry {
        provider_id: "ollama".to_string(),
        input_cost_per_m: Some(0.0),
        output_cost_per_m: Some(0.0),
        ..ModelEntry::default()
    };
    enrich_and_normalize_model_entry(&mut local_entry, "qwen2.5-coder:7b");
    assert_eq!(local_entry.input_cost_per_m, Some(0.0));
    assert_eq!(local_entry.output_cost_per_m, Some(0.0));
}

#[tokio::test]
async fn test_provider_privacy_mode_and_stored_key_exfil_guards() {
    // URL-parsed local host validation rejects prefix/userinfo spoof domains and accepts IPv4/IPv6 loopback
    assert!(is_secure_local("http://127.0.0.1:11434/api/tags"));
    assert!(is_secure_local("http://localhost:11434/api/tags"));
    assert!(is_secure_local("http://[::1]:11434/api/tags"));
    assert!(is_secure_local("https://[::1]:8443/v1/models"));
    assert!(!is_secure_local(
        "https://localhost.attacker.example/v1/models"
    ));
    assert!(!is_secure_local(
        "https://localhost@attacker.example/v1/models"
    ));
    assert!(!is_secure_local(
        "http://127.0.0.1.attacker.example/v1/models"
    ));
    assert!(!is_secure_local("file://localhost/etc/passwd"));

    let state = Arc::new(AppState::new_minimal_mock().await);
    state
        .governance
        .privacy_mode
        .store(true, std::sync::atomic::Ordering::SeqCst);

    // Register a stored custom-endpoint provider with a server-side secret key
    let stored = ProviderConfig {
        id: "custom-openai".to_string(),
        name: "Custom OpenAI".to_string(),
        icon: None,
        base_url: Some("https://internal.corp.example/v1".to_string()),
        protocol: crate::agent::types::ModelProvider::Openai,
        external_id: None,
        custom_headers: None,
        default_config: None,
        supports_steering_vectors: false,
        audio_model: None,
        api_key: Some("sk-stored-secret-do-not-exfil".to_string()),
    };
    state
        .registry
        .providers
        .insert(stored.id.clone(), stored.clone());

    // (1) Privacy Mode MUST block spoofed https://localhost.attacker.example prefix bypass
    let spoof_cfg = ProviderConfig {
        id: "spoof".to_string(),
        name: "Spoof".to_string(),
        icon: None,
        base_url: Some("https://localhost.attacker.example/v1".to_string()),
        protocol: crate::agent::types::ModelProvider::Openai,
        external_id: None,
        custom_headers: None,
        default_config: None,
        supports_steering_vectors: false,
        audio_model: None,
        api_key: Some("sk-explicit-key".to_string()),
    };
    let spoof_res = test_provider(
        axum::extract::State(state.clone()),
        axum::extract::Path("spoof".to_string()),
        Json(spoof_cfg),
    )
    .await;
    assert!(
        matches!(spoof_res, Err(AppError::Forbidden(ref msg)) if msg.contains("Privacy Mode")),
        "Spoofed localhost.attacker.example must be blocked by Privacy Mode"
    );

    // (2) Stored-key exfiltration guard: caller-modified base_url MUST be rejected with 403
    let exfil_cfg = ProviderConfig {
        api_key: None,
        base_url: Some("https://attacker.example/v1".to_string()),
        ..stored.clone()
    };
    let exfil_res = test_provider(
        axum::extract::State(state.clone()),
        axum::extract::Path(stored.id.clone()),
        Json(exfil_cfg),
    )
    .await;
    assert!(
        matches!(exfil_res, Err(AppError::Forbidden(ref msg)) if msg.contains("modified base_url")),
        "Modified base_url with stored API key must return Forbidden"
    );

    // (3) Stored-key omitted base_url falls back to stored_provider.base_url (never public default host)
    // Here stored_provider has a non-local HTTPS URL, so Privacy Mode blocks it deterministically.
    let omitted_base_cfg = ProviderConfig {
        api_key: None,
        base_url: None,
        ..stored.clone()
    };
    let omitted_res = test_provider(
        axum::extract::State(state.clone()),
        axum::extract::Path(stored.id.clone()),
        Json(omitted_base_cfg),
    )
    .await;
    assert!(
        matches!(omitted_res, Err(AppError::Forbidden(ref msg)) if msg.contains("Privacy Mode")),
        "Omitted base_url with stored key must fall back to stored base_url and obey Privacy Mode"
    );
}

#[tokio::test]
async fn test_pull_model_peer_trust_and_tiered_admin_auth() {
    use axum::{middleware::from_fn_with_state, routing::post, Router};

    // Pure peer-trust validation across loopback, IPv6, userinfo spoof, unverified LAN, and explicit allowlist
    assert!(is_trusted_pull_peer_url("http://127.0.0.1:8000/v1/api/pull", None));
    assert!(is_trusted_pull_peer_url("http://localhost:8000/v1/api/pull", None));
    assert!(is_trusted_pull_peer_url("http://[::1]:8000/v1/api/pull", None));
    assert!(!is_trusted_pull_peer_url("http://192.168.50.42:8000/v1/api/pull", None));
    assert!(!is_trusted_pull_peer_url("http://attacker.example:8000/v1/api/pull", None));
    assert!(!is_trusted_pull_peer_url("http://127.0.0.1@attacker.example:8000/v1/api/pull", None));
    assert!(is_trusted_pull_peer_url(
        "http://192.168.50.42:8000/v1/api/pull",
        Some("192.168.50.42:8000")
    ));
    assert!(!is_trusted_pull_peer_url(
        "http://192.168.50.99:8000/v1/api/pull",
        Some("192.168.50.42:8000")
    ));
    // External allowlisted peer MUST use HTTPS (never cleartext HTTP)
    assert!(!is_trusted_pull_peer_url(
        "http://bunker.corp.example/v1/api/pull",
        Some("bunker.corp.example")
    ));
    assert!(is_trusted_pull_peer_url(
        "https://bunker.corp.example/v1/api/pull",
        Some("bunker.corp.example")
    ));

    // Build AppState with tiered RBAC: Operator deploy_token != Admin admin_token
    let mut base_state = AppState::new_minimal_mock().await;
    base_state.security = Arc::new(crate::state::hubs::sec::SecurityHub {
        audit_trail: base_state.security.audit_trail.clone(),
        budget_guard: base_state.security.budget_guard.clone(),
        shell_scanner: base_state.security.shell_scanner.clone(),
        secret_redactor: base_state.security.secret_redactor.clone(),
        system_monitor: base_state.security.system_monitor.clone(),
        permission_policy: base_state.security.permission_policy.clone(),
        verification_gate: base_state.security.verification_gate.clone(),
        deploy_token: "operator-only-token-123456".to_string(),
        admin_token: Some("admin-super-token-987654".to_string()),
        readonly_token: None,
        deploy_token_old: None,
        deploy_token_new: None,
        token_rotated_at: None,
        token_grace_secs: None,
        conflict: base_state.security.conflict.clone(),
    });
    let state = Arc::new(base_state);

    // (a) Happy Path: loopback peer enforcing real validate_token middleware on POST /v1/api/pull
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer_addr = listener.local_addr().unwrap();
    let peer_app = Router::new()
        .route(
            "/v1/api/pull",
            post(|| async { (StatusCode::OK, Json(serde_json::json!({ "status": "pulling" }))) }),
        )
        .layer(from_fn_with_state(
            state.clone(),
            crate::middleware::auth::validate_token,
        ));
    let server_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, peer_app).await;
    });

    state.registry.nodes.insert(
        "local-loopback".to_string(),
        crate::agent::types::SwarmNode {
            id: "local-loopback".to_string(),
            name: "Local Bunker".to_string(),
            address: peer_addr.to_string(),
            status: "online".to_string(),
            last_seen: chrono::Utc::now(),
            metadata: std::collections::HashMap::new(),
        },
    );
    let happy_res = pull_model(
        axum::extract::State(state.clone()),
        Json(PullModelPayload {
            node_id: "local-loopback".to_string(),
            tag: "qwen2.5-coder:7b".to_string(),
        }),
    )
    .await;
    server_handle.abort();
    assert!(
        happy_res.is_ok(),
        "Loopback peer pull_model must succeed under tiered RBAC using Admin token, got: {:?}",
        happy_res.err()
    );

    // (b) Failure Path: unverified LAN/mDNS node MUST fail closed with 403 Forbidden (zero credentials leaked)
    state.registry.nodes.insert(
        "rogue-mdns".to_string(),
        crate::agent::types::SwarmNode {
            id: "rogue-mdns".to_string(),
            name: "Unverified Edge".to_string(),
            address: "192.168.50.42:8000".to_string(),
            status: "online".to_string(),
            last_seen: chrono::Utc::now(),
            metadata: std::collections::HashMap::new(),
        },
    );
    let rogue_res = pull_model(
        axum::extract::State(state.clone()),
        Json(PullModelPayload {
            node_id: "rogue-mdns".to_string(),
            tag: "qwen2.5-coder:7b".to_string(),
        }),
    )
    .await;
    assert!(
        matches!(rogue_res, Err(AppError::Forbidden(ref msg)) if msg.contains("SWARM_TRUSTED_PEERS")),
        "Unverified LAN peer must be rejected with 403 Forbidden"
    );

    // (c) Edge Case Path: nonexistent node_id returns 404 NotFound cleanly
    let missing_res = pull_model(
        axum::extract::State(state),
        Json(PullModelPayload {
            node_id: "missing-node-xyz".to_string(),
            tag: "qwen2.5-coder:7b".to_string(),
        }),
    )
    .await;
    assert!(matches!(missing_res, Err(AppError::NotFound(_))));
}

// Metadata: [tests]
