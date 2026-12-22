//! @docs ARCHITECTURE:Agent
//!
//! ### AI Assist Note
//! **Model Manager Discovery & Model Store Pull**: Handles remote provider handshakes (`test_provider`),
//! IMR model synchronization (`sync_provider_models`), curated model store catalog queries, and
//! local/peer Ollama model pulls.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Upstream provider 401/403, Privacy Shield egress block, or Ollama pull timeout.
//! - **Telemetry Link**: Search `[discovery]` in tracing logs.

use super::transport::{
    anthropic_fallback_models, is_secure_local, is_trusted_pull_peer_url,
    validate_provider_transport_url, ProtocolRouter,
};
use crate::{
    agent::{
        capability_matrix::CapabilityMatrix,
        types::{ModelEntry, ProviderConfig},
    },
    error::AppError,
    state::AppState,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use std::sync::Arc;

#[tracing::instrument(skip(state, config), fields(provider_id = %id), name = "infra_providers::test")]
pub async fn test_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(config): Json<ProviderConfig>,
) -> Result<impl IntoResponse, AppError> {
    tracing::info!("🔍 [Test Trace] Initiating handshake for provider: {}", id);

    let stored_provider = state.registry.providers.get(&id).map(|p| p.clone());
    let supplied_key = config.api_key.filter(|k| !k.is_empty());
    let using_stored_key = supplied_key.is_none();
    let api_key = supplied_key
        .or_else(|| stored_provider.as_ref().and_then(|p| p.api_key.clone()))
        .unwrap_or_default();
    let stored_base = stored_provider
        .as_ref()
        .and_then(|p| p.base_url.as_deref())
        .unwrap_or("")
        .trim()
        .trim_end_matches('/');
    let requested_base = config
        .base_url
        .as_deref()
        .unwrap_or("")
        .trim()
        .trim_end_matches('/');
    let protocol = config.protocol.to_string().to_lowercase();

    if api_key.is_empty() {
        return Err(AppError::BadRequest(
            "Missing Secure API Key. handshakes require authentication.".to_string(),
        ));
    }

    // SEC-EXFIL: Never transmit a stored server-side API key to a caller-modified base_url.
    // When testing with a stored key and an omitted base_url, fall back to the stored provider's
    // configured base_url so self-hosted/custom keys are never redirected to a public default host.
    let effective_base_url = if using_stored_key {
        if !requested_base.is_empty() && !requested_base.eq_ignore_ascii_case(stored_base) {
            return Err(AppError::Forbidden(
                "Refusing to send stored provider credentials to a modified base_url. Supply an explicit api_key or update the provider configuration first.".to_string(),
            ));
        }
        if requested_base.is_empty() {
            stored_base
        } else {
            requested_base
        }
    } else {
        requested_base
    };

    let router = ProtocolRouter::from_protocol(&protocol);
    let url = router.build_models_url(&protocol, effective_base_url, false);

    // SEC-01: Prevent transmission of API keys over unencrypted HTTP for external endpoints.
    validate_provider_transport_url(&url, true)?;

    // SEC-PRIVACY: Respect cluster privacy_mode using parsed URL host validation (not raw prefix matching).
    if state
        .governance
        .privacy_mode
        .load(std::sync::atomic::Ordering::SeqCst)
        && !is_secure_local(&url)
    {
        return Err(AppError::Forbidden(
            "Privacy Mode is active: outbound external provider handshakes are blocked."
                .to_string(),
        ));
    }

    let request = state.resources.http_client.get(&url);
    let request = router.authenticate_request(request, &api_key);

    match request.send().await {
        Ok(res) => {
            if res.status().is_success() {
                tracing::info!("✅ [Test Trace] Handshake successful for {}", id);
                Ok((
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "status": "success",
                        "message": format!("Handshake successful: {} endpoint is reactive.", config.name)
                    })),
                ))
            } else {
                let err_text = res
                    .text()
                    .await
                    .unwrap_or_else(|_| "Unknown error".to_string());
                let safe_err = state.security.secret_redactor.redact(&err_text);
                tracing::warn!("❌ [Test Trace] Handshake failed for {}: {}", id, safe_err);
                Err(AppError::Unauthorized(format!(
                    "Handshake failed: {}",
                    safe_err
                )))
            }
        }
        Err(e) => {
            let safe_err = state.security.secret_redactor.redact(&format!("{}", e));
            tracing::error!("🚨 [Test Trace] Network error for {}: {}", id, safe_err);
            Err(AppError::InternalServerError(format!(
                "Network Error: {}",
                safe_err
            )))
        }
    }
}

/// Dynamic synchronization of models from a provider's discovery endpoint.
/// Part of IMR-01.
#[tracing::instrument(skip(state), fields(provider_id = %id), name = "infra_providers::sync")]
pub async fn sync_provider_models(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    tracing::info!("🔄 [IMR] Synchronizing models for provider: {}", id);

    // Scope DashMap read guard so it is dropped before any network or disk .await
    let (api_key, base_url, provider_protocol, protocol) = {
        let provider = state
            .registry
            .providers
            .get(&id)
            .ok_or_else(|| AppError::NotFound(format!("Provider '{}' not found", id)))?;
        (
            provider.api_key.as_deref().unwrap_or("").to_string(),
            provider.base_url.as_deref().unwrap_or("").to_string(),
            provider.protocol,
            provider.protocol.to_string().to_lowercase(),
        )
    };

    // 1. Resolve URL and Authenticate via Router
    let router = ProtocolRouter::from_protocol(&protocol);
    let url = router.build_models_url(&protocol, &base_url, true);

    // SEC-01: Prevent transmission of API keys over unencrypted HTTP for external endpoints.
    validate_provider_transport_url(&url, !api_key.is_empty())?;

    // Privacy Shield: block external discovery egress when local-first privacy mode is active.
    if state
        .governance
        .privacy_mode
        .load(std::sync::atomic::Ordering::SeqCst)
        && !is_secure_local(&url)
    {
        return Err(AppError::Forbidden(
            "Privacy Shield Active: External provider model discovery is blocked in Local-First mode."
                .to_string(),
        ));
    }

    let request = state
        .resources
        .http_client
        .get(&url)
        .timeout(std::time::Duration::from_secs(10));
    let request = router.authenticate_request(request, &api_key);

    let discovered_ids = match request.send().await {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(body) = resp.json::<serde_json::Value>().await {
                let ids = router.parse_discovery_response(&body, &url);
                if ids.is_empty() && protocol == "anthropic" {
                    anthropic_fallback_models()
                } else {
                    ids
                }
            } else if protocol == "anthropic" {
                anthropic_fallback_models()
            } else {
                return Err(AppError::InternalServerError(
                    "Failed to parse discovery response.".to_string(),
                ));
            }
        }
        _ if protocol == "anthropic" => anthropic_fallback_models(),
        Ok(resp) => {
            return Err(AppError::Unauthorized(format!(
                "Discovery failed ({}): Provider rejected credentials or endpoint unreachable.",
                resp.status()
            )));
        }
        Err(e) => {
            let safe_err = state.security.secret_redactor.redact(&e.to_string());
            return Err(AppError::InternalServerError(format!(
                "Handshake failed during discovery: {}",
                safe_err
            )));
        }
    };

    let count = discovered_ids.len();
    let mut added = 0;
    let mut modified = false;

    // 3. Register and Enrich
    for model_id in discovered_ids {
        let entry_id = format!("{}:{}", id, model_id.replace('/', "-"));
        let capabilities = CapabilityMatrix::infer_capabilities(&model_id);

        if let Some(mut existing) = state.registry.models.get_mut(&entry_id) {
            existing.last_synced_at = Some(chrono::Utc::now());
            if existing.capabilities.source != "manual" {
                existing.capabilities = capabilities;
            }
            modified = true;
        } else {
            let entry = ModelEntry {
                id: model_id.clone(),
                name: model_id,
                provider_id: id.clone(),
                provider: Some(provider_protocol),
                modality: if capabilities.supports_vision {
                    crate::agent::types::Modality::Vision
                } else {
                    crate::agent::types::Modality::Llm
                },
                capabilities,
                last_synced_at: Some(chrono::Utc::now()),
                ..ModelEntry::default()
            };
            state.registry.models.insert(entry_id, entry);
            added += 1;
            modified = true;
        }
    }

    if modified {
        state.save_models().await;
    }

    tracing::info!(
        "🔄 [ModelManager] Synced provider '{}': {} discovered, {} added.",
        id,
        count,
        added
    );

    Ok(Json(serde_json::json!({
        "status": "ok",
        "provider_id": id,
        "discovered": count,
        "added": added
    })))
}

/// Returns a curated catalog of recommended models for the local swarm.
pub async fn get_model_catalog(
    State(_state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let catalog = serde_json::json!([
        {
            "id": "llama3.3:70b",
            "name": "Llama 3.3 (70B)",
            "provider": "ollama",
            "description": "Meta's flagship open model. Exceptional reasoning and coding.",
            "size": "42GB",
            "vram": "48GB",
            "tags": ["Flagship", "Reasoning", "Coding"]
        },
        {
            "id": "qwen2.5-coder:7b",
            "name": "Qwen 2.5 Coder (7B)",
            "provider": "ollama",
            "description": "Alibaba's specialized code synthesis and refactoring model.",
            "size": "4.7GB",
            "vram": "8GB",
            "tags": ["Coding", "Fast"]
        },
        {
            "id": "llama3:8b",
            "name": "Llama 3 (8B)",
            "provider": "ollama",
            "description": "Meta's balanced 8B model for lightweight local inference.",
            "size": "4.7GB",
            "vram": "8GB",
            "tags": ["General", "Logic"]
        },
        {
            "id": "phi3:latest",
            "name": "Phi-3 Mini",
            "provider": "ollama",
            "description": "Microsoft's high-performance 3.8B small language model.",
            "size": "2.3GB",
            "vram": "4GB",
            "tags": ["Fast", "Efficiency"]
        },
        {
            "id": "nomic-embed-text:latest",
            "name": "Nomic Embed",
            "provider": "ollama",
            "description": "High-fidelity text embeddings for RAG and Vector Memory.",
            "size": "274MB",
            "vram": "1GB",
            "tags": ["RAG", "Embeddings"]
        }
    ]);

    Ok(Json(catalog))
}

#[derive(serde::Deserialize)]
pub struct PullModelPayload {
    pub node_id: String,
    pub tag: String,
}

/// Proxies a model pull request to a specific swarm node.
pub async fn pull_model(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<PullModelPayload>,
) -> Result<impl IntoResponse, AppError> {
    tracing::info!(
        "📥 [ModelStore] Requesting pull of {} on node {}",
        payload.tag,
        payload.node_id
    );

    // 1. Locate the node and drop the DashMap read guard prior to network .await
    let (node_name, node_address) = {
        let node = state.registry.nodes.get(&payload.node_id).ok_or_else(|| {
            AppError::NotFound(format!("Node '{}' not found in swarm", payload.node_id))
        })?;
        (node.name.clone(), node.address.clone())
    };

    // 2. Prepare and validate the peer pull URL before attaching any credentials
    let trimmed_addr = node_address.trim().trim_end_matches('/');
    let ollama_url = if trimmed_addr.starts_with("http://") || trimmed_addr.starts_with("https://") {
        format!("{}/v1/api/pull", trimmed_addr)
    } else {
        format!("http://{}/v1/api/pull", trimmed_addr)
    };

    let trusted_peers = std::env::var("SWARM_TRUSTED_PEERS").ok();
    if !is_trusted_pull_peer_url(&ollama_url, trusted_peers.as_deref()) {
        return Err(AppError::Forbidden(format!(
            "Refusing to forward Admin pull credentials to untrusted peer node '{}' ({}). Only loopback peers or hosts explicitly allowlisted in SWARM_TRUSTED_PEERS are permitted.",
            node_name, node_address
        )));
    }

    let ollama_payload = serde_json::json!({
        "name": payload.tag,
        "stream": false
    });

    // 3. Dispatch using Admin-capable token (matches POST /v1/api/pull Admin scope under tiered RBAC)
    let peer_token = state
        .security
        .admin_token
        .as_deref()
        .unwrap_or(&state.security.deploy_token);

    let resp = state
        .resources
        .http_client
        .post(&ollama_url)
        .header("Authorization", format!("Bearer {}", peer_token))
        .json(&ollama_payload)
        .send()
        .await
        .map_err(|e| {
            AppError::InternalServerError(format!("Failed to reach Bunker node: {}", e))
        })?;

    if resp.status().is_success() {
        tracing::info!(
            "✅ [ModelStore] Successfully initiated pull on {}",
            node_name
        );
        Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "status": "success",
                "message": format!("Model {} is being pulled to {}", payload.tag, node_name)
            })),
        ))
    } else {
        let status = resp.status();
        let err = resp
            .text()
            .await
            .unwrap_or_else(|_| "Unknown error".to_string());
        tracing::error!(
            "❌ [ModelStore] Pull failed on {} ({}): {}",
            node_name,
            status,
            err
        );
        Err(AppError::InternalServerError(format!(
            "Bunker node '{}' reported error ({}): {}",
            node_name, status, err
        )))
    }
}

/// A lightweight proxy handler that forwards local model pull requests
/// from the Engine port (8000) to the local Ollama instance (11434).
/// This ensures a unified "Swarm Gateway" for all node operations.
pub async fn ollama_proxy_pull(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<serde_json::Value>,
) -> Result<impl IntoResponse, AppError> {
    let ollama_host =
        std::env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://127.0.0.1:11434".to_string());
    let ollama_url = format!("{}/api/pull", ollama_host);

    tracing::info!(
        "🔄 [ModelStore] Proxying pull request to local Ollama: {}",
        ollama_url
    );

    let resp = state
        .resources
        .http_client
        .post(&ollama_url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| {
            AppError::InternalServerError(format!("Failed to reach local Ollama: {}", e))
        })?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_else(|_| "{}".to_string());

    if status.is_success() {
        Ok((status, body))
    } else {
        tracing::error!(
            "❌ [ModelStore] Local Ollama pull failed ({}): {}",
            status,
            body
        );
        Err(AppError::InternalServerError(format!(
            "Ollama reported error: {}",
            body
        )))
    }
}


// Metadata: [discovery]
