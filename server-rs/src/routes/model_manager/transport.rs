//! @docs ARCHITECTURE:Agent
//!
//! ### AI Assist Note
//! **Model Manager Transport & Protocol Router**: Validates provider endpoints (SSRF/TLS guards),
//! normalizes model capability entries, constructs protocol-specific discovery URLs, and maintains
//! the Anthropic fallback model catalog.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Rejected HTTP remote endpoints (SEC-01) or untrusted peer pull targets.
//! - **Telemetry Link**: Search `[transport]` in tracing logs.

use crate::{
    agent::{capability_matrix::CapabilityMatrix, types::ModelEntry},
    error::AppError,
};

pub(super) const ANTHROPIC_FALLBACK_MODELS: &[&str] = &[
    "claude-sonnet-4-6",
    "claude-opus-4-6",
    "claude-haiku-4-5-20251001",
    "claude-3-7-sonnet-20250219",
];

pub(super) fn anthropic_fallback_models() -> Vec<String> {
    ANTHROPIC_FALLBACK_MODELS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

pub fn get_ollama_host() -> String {
    std::env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://127.0.0.1:11434".to_string())
}

pub fn is_secure_local(url_str: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url_str) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    if let Some(host) = parsed.host_str() {
        let stripped = host.trim_start_matches('[').trim_end_matches(']');
        if stripped.eq_ignore_ascii_case("localhost")
            || stripped == "127.0.0.1"
            || stripped == "::1"
            || stripped.eq_ignore_ascii_case("host.docker.internal")
        {
            return true;
        }
        if let Ok(ip) = stripped.parse::<std::net::IpAddr>() {
            return match ip {
                std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
                std::net::IpAddr::V6(v6) => v6.is_loopback(),
            };
        }
    }
    false
}

/// SEC-01: Validates a provider endpoint URL and blocks transmission of credentials over unencrypted HTTP
/// to external (non-loopback/non-RFC1918) hosts unless `TADPOLE_ALLOW_LOCAL_HTTP` is explicitly set.
pub fn validate_provider_transport_url(url: &str, enforce_tls_guard: bool) -> Result<(), AppError> {
    let parsed_url = reqwest::Url::parse(url)
        .map_err(|e| AppError::BadRequest(format!("Malformed provider URL: {}", e)))?;
    if !enforce_tls_guard {
        return Ok(());
    }
    let secure_local = is_secure_local(url);
    let allow_insecure = std::env::var("TADPOLE_ALLOW_LOCAL_HTTP").is_ok();

    if parsed_url.scheme() == "http" && !secure_local && !allow_insecure {
        return Err(AppError::BadRequest(
            "Insecure transmission blocked: API keys cannot be sent over HTTP to external providers. Use HTTPS."
                .to_string(),
        ));
    }
    Ok(())
}

/// Enriches a `ModelEntry` with inferred capabilities and normalizes cloud pricing safeguards.
pub(crate) fn enrich_and_normalize_model_entry(entry: &mut ModelEntry, id: &str) {
    entry.id = id.to_string();
    if let Some(cw) = entry.context_window {
        entry.capabilities.context_window = Some(cw);
    } else if entry.capabilities.context_window.unwrap_or(0) == 0 {
        entry.capabilities = CapabilityMatrix::infer_capabilities(id);
    }

    // Safeguard: Normalize 0.0 custom pricing on cloud models to None
    // so catalog pricing is preserved and paid models are never inadvertently zeroed out.
    let lower_id = id.to_ascii_lowercase();
    let is_local_provider = entry.provider_id.eq_ignore_ascii_case("ollama")
        || entry.provider_id.eq_ignore_ascii_case("local")
        || lower_id.starts_with("ollama")
        || lower_id.starts_with("local/");
    if !is_local_provider {
        if entry.input_cost_per_m == Some(0.0) {
            entry.input_cost_per_m = None;
        }
        if entry.output_cost_per_m == Some(0.0) {
            entry.output_cost_per_m = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProtocolRouter {
    Anthropic,
    Google,
    OpenAI,
    Ollama,
}

impl ProtocolRouter {
    pub(super) fn from_protocol(protocol: &str) -> Self {
        match protocol {
            "anthropic" => Self::Anthropic,
            "google" | "gemini" => Self::Google,
            "ollama" => Self::Ollama,
            _ => Self::OpenAI, // Default for standard open-compatible endpoints
        }
    }

    pub(super) fn build_models_url(&self, protocol: &str, base_url: &str, is_sync: bool) -> String {
        match self {
            Self::Anthropic => format!(
                "{}/v1/models",
                if base_url.is_empty() {
                    "https://api.anthropic.com"
                } else {
                    base_url.trim_end_matches('/')
                }
            ),
            Self::Google => {
                let base = if base_url.is_empty() {
                    "https://generativelanguage.googleapis.com".to_string()
                } else {
                    base_url.trim_end_matches('/').to_string()
                };
                if is_sync {
                    format!("{}/v1/models", base)
                } else {
                    let mut b = base;
                    if !b.contains("/v1") && !b.contains("/beta") {
                        b.push_str("/v1");
                    }
                    format!("{}/models", b)
                }
            }
            Self::Ollama => {
                let base = if base_url.is_empty() {
                    get_ollama_host()
                } else {
                    base_url.trim_end_matches('/').to_string()
                };
                let base = if !base.contains("/api") && !base.contains("/v1") {
                    format!("{}/api", base)
                } else {
                    base
                };
                if is_sync && !base.contains("/v1") {
                    format!("{}/tags", base)
                } else {
                    format!("{}/models", base)
                }
            }
            Self::OpenAI => format!(
                "{}/models",
                if base_url.is_empty() {
                    match protocol {
                        "groq" => "https://api.groq.com/openai/v1",
                        _ => "https://api.openai.com/v1",
                    }
                } else {
                    base_url.trim_end_matches('/')
                }
            ),
        }
    }

    pub(super) fn authenticate_request(
        &self,
        req: reqwest::RequestBuilder,
        api_key: &str,
    ) -> reqwest::RequestBuilder {
        match self {
            Self::Google => req.header("x-goog-api-key", api_key),
            Self::Anthropic => req
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01"),
            Self::Ollama => {
                if !api_key.is_empty() {
                    req.header("Authorization", format!("Bearer {}", api_key))
                } else {
                    req
                }
            }
            Self::OpenAI => req.header("Authorization", format!("Bearer {}", api_key)),
        }
    }

    pub(super) fn parse_discovery_response(&self, body: &serde_json::Value, url: &str) -> Vec<String> {
        let mut discovered_ids = Vec::new();
        match self {
            Self::Ollama if url.contains("/tags") => {
                if let Some(models) = body.get("models").and_then(|m| m.as_array()) {
                    for m in models {
                        if let Some(name) = m.get("name").and_then(|n| n.as_str()) {
                            discovered_ids.push(name.to_string());
                        }
                    }
                }
            }
            Self::Google => {
                if let Some(models) = body.get("models").and_then(|m| m.as_array()) {
                    for m in models {
                        if let Some(name) = m.get("name").and_then(|n| n.as_str()) {
                            discovered_ids.push(name.replace("models/", ""));
                        }
                    }
                }
            }
            _ => {
                // OpenAI standard
                if let Some(data) = body.get("data").and_then(|d| d.as_array()) {
                    for m in data {
                        if let Some(id) = m.get("id").and_then(|i| i.as_str()) {
                            discovered_ids.push(id.to_string());
                        }
                    }
                }
            }
        }
        discovered_ids
    }
}

/// Validates that a peer node URL is permitted to receive forwarded Admin pull credentials.
/// Only loopback targets or hosts explicitly allowlisted in `SWARM_TRUSTED_PEERS` are trusted.
pub fn is_trusted_pull_peer_url(url_str: &str, trusted_peers_csv: Option<&str>) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url_str) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(raw_host) = parsed.host_str() else {
        return false;
    };
    let stripped_host = raw_host.trim_start_matches('[').trim_end_matches(']');

    if stripped_host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = stripped_host.parse::<std::net::IpAddr>() {
        if ip.is_loopback() {
            return true;
        }
    }

    let Some(csv) = trusted_peers_csv else {
        return false;
    };
    let host_port = match parsed.port() {
        Some(port) => format!("{}:{}", raw_host, port),
        None => raw_host.to_string(),
    };
    let host_port_stripped = match parsed.port() {
        Some(port) => format!("{}:{}", stripped_host, port),
        None => stripped_host.to_string(),
    };
    let explicitly_trusted = csv
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|entry| {
            let normalized = entry
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .trim_end_matches('/');
            normalized.eq_ignore_ascii_case(raw_host)
                || normalized.eq_ignore_ascii_case(stripped_host)
                || normalized.eq_ignore_ascii_case(&host_port)
                || normalized.eq_ignore_ascii_case(&host_port_stripped)
        });

    if !explicitly_trusted {
        return false;
    }

    parsed.scheme() == "https" || is_secure_local(url_str)
}


// Metadata: [transport]
