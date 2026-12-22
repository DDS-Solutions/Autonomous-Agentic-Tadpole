//! @docs ARCHITECTURE:Agent
//!
//! ### AI Assist Note
//! **Model Manager (LLM Orchestrator)**: Orchestrates the AI provider
//! configurations and model lifecycle for the Tadpole OS engine.
//! Features **IMR-01 (Intelligent Model Registry)**: provides automated
//! discovery and synchronization of models from remote providers (Ollama,
//! OpenAI, Groq, etc.).
//! Features **Provider Handshake Validation**: provides a
//! connectivity test mechanism (`test_provider`) to verify API keys
//! and endpoint reactivity across diverse protocols.
//! Implements **Secure Secret Redaction**: ensures that `api_key`
//! values are stripped from frontend responses while maintaining
//! functional status indicators (`has_api_key`).
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: 401 Unauthorized during provider handshakes
//!   due to malformed keys, 400 Bad Request for insecure HTTP
//!   transmissions to external endpoints (SEC-01), or dependency
//!   orphaning if models are not decommissioned alongside providers.
//! - **Telemetry Link**: Search `[model_manager]` in tracing logs.
//! - **Trace Scope**: `server-rs::routes::model_manager`

use crate::{
    agent::{
        capability_matrix::CapabilityMatrix,
        types::{ModelEntry, ProviderConfig, Validatable},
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

mod discovery;
#[cfg(test)]
mod tests;
mod transport;

pub use discovery::{
    get_model_catalog, ollama_proxy_pull, pull_model, sync_provider_models, test_provider,
    PullModelPayload,
};
pub use transport::{
    get_ollama_host, is_secure_local, is_trusted_pull_peer_url, validate_provider_transport_url,
};
pub(crate) use transport::enrich_and_normalize_model_entry;

#[derive(serde::Serialize)]
pub struct ProviderResponse {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub base_url: Option<String>,
    pub protocol: crate::agent::types::ModelProvider,
    pub external_id: Option<String>,
    pub supports_steering_vectors: bool,
    pub audio_model: Option<String>,
    pub api_key: Option<String>,
    pub has_api_key: bool,
}

impl From<&ProviderConfig> for ProviderResponse {
    fn from(config: &ProviderConfig) -> Self {
        let has_key = config
            .api_key
            .as_ref()
            .is_some_and(|s| !s.trim().is_empty());
        Self {
            id: config.id.clone(),
            name: config.name.clone(),
            icon: config.icon.clone(),
            base_url: config.base_url.clone(),
            protocol: config.protocol,
            external_id: config.external_id.clone(),
            supports_steering_vectors: config.supports_steering_vectors,
            audio_model: config.audio_model.clone(),
            api_key: None,
            has_api_key: has_key,
        }
    }
}

#[tracing::instrument(skip(state), name = "infra_providers::list")]
pub async fn get_providers(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let sanitized: Vec<ProviderResponse> = state
        .registry
        .providers
        .iter()
        .map(|kv| ProviderResponse::from(kv.value()))
        .collect();
    Ok(Json(sanitized))
}

/// Updates or creates a provider configuration.
#[tracing::instrument(skip(state, config), fields(provider_id = %id), name = "infra_providers::update")]
pub async fn update_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(config): Json<ProviderConfig>,
) -> Result<impl IntoResponse, AppError> {
    if let Err(e) = config.validate() {
        return Err(AppError::BadRequest(e));
    }
    state.registry.providers.insert(id.clone(), config);
    state.save_providers().await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "status": "updated", "id": id })),
    ))
}

/// Deletes a provider configuration.
#[tracing::instrument(skip(state), fields(provider_id = %id), name = "infra_providers::delete")]
pub async fn delete_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    tracing::info!("🗑️ [infra-trace] Deleting provider: {}", id);
    let removed = state.registry.providers.remove(&id);
    if removed.is_some() {
        tracing::info!("✅ [infra-trace] Successfully removed provider: {}", id);

        // Also remove all models associated with this provider
        let initial_count = state.registry.models.len();
        state
            .registry
            .models
            .retain(|_, model| model.provider_id != id);
        let removed_count = initial_count - state.registry.models.len();
        if removed_count > 0 {
            tracing::info!(
                "🗑️ [infra-trace] Decommissioned {} associated models for provider: {}",
                removed_count,
                id
            );
        }

        // Save both registries
        state.save_providers().await;
        state.save_models().await;

        Ok((
            StatusCode::OK,
            Json(serde_json::json!({ "status": "deleted", "id": id })),
        ))
    } else {
        tracing::warn!("⚠️ [infra-trace] Provider not found for deletion: {}", id);
        Err(AppError::NotFound(format!("Provider '{}' not found", id)))
    }
}

/// Returns all available agent models.
#[tracing::instrument(skip(state), name = "infra_models::list")]
pub async fn get_models(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, AppError> {
    let models: Vec<ModelEntry> = state
        .registry
        .models
        .iter()
        .map(|kv| {
            let mut entry = kv.value().clone();
            if entry.capabilities.context_window.unwrap_or(0) == 0 {
                entry.capabilities = CapabilityMatrix::infer_capabilities(&entry.id);
            }
            if entry.context_window.is_none() {
                entry.context_window = entry.capabilities.context_window;
            }
            entry
        })
        .collect();
    Ok(Json(models))
}

/// Updates or creates a model entry.
#[tracing::instrument(skip(state, entry), fields(model_id = %id), name = "infra_models::update")]
pub async fn update_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(mut entry): Json<ModelEntry>,
) -> Result<impl IntoResponse, AppError> {
    if let Err(e) = entry.validate() {
        return Err(AppError::BadRequest(e));
    }

    // Verify provider existence for swarm consistency
    if !state.registry.providers.contains_key(&entry.provider_id) {
        return Err(AppError::BadRequest(format!(
            "Provider '{}' is not registered in the neural infrastructure.",
            entry.provider_id
        )));
    }

    enrich_and_normalize_model_entry(&mut entry, &id);

    tracing::info!(
        "🔄 [infra-trace] Model updated: id={}, context_window={:?}, input_cost_per_m={:?}, output_cost_per_m={:?}",
        id, entry.context_window, entry.input_cost_per_m, entry.output_cost_per_m
    );

    state.registry.models.insert(id.clone(), entry);
    state.save_models().await;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "status": "updated", "id": id })),
    ))
}

/// Deletes a model from the registry.
#[tracing::instrument(skip(state), fields(model_id = %id), name = "infra_models::delete")]
pub async fn delete_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    tracing::info!("🗑️ [infra-trace] Deleting model: {}", id);
    let removed = state.registry.models.remove(&id);
    if removed.is_some() {
        tracing::info!("✅ [infra-trace] Successfully removed model: {}", id);
        state.save_models().await;
        Ok((
            StatusCode::OK,
            Json(serde_json::json!({ "status": "deleted", "id": id })),
        ))
    } else {
        tracing::warn!("⚠️ [infra-trace] Model not found for deletion: {}", id);
        Err(AppError::NotFound(format!("Model '{}' not found", id)))
    }
}


// Metadata: [model_manager]
