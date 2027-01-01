//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Audio Local HTTP Transport & Upload Validation**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `audio_transport`.
//! - **Telemetry Link**: Search `[audio_transport]` in tracing logs.

use axum::http::header;
use crate::error::AppError;
use crate::state::AppState;
use serde_json::json;

pub(super) fn resolve_provider_key(state: &AppState, provider_ids: &[&str], env_var: &str) -> Option<String> {
    for id in provider_ids {
        if let Some(provider) = state.registry.providers.get(*id) {
            if let Some(ref key) = provider.api_key {
                if !key.trim().is_empty() {
                    return Some(key.clone());
                }
            }
        }
    }
    std::env::var(env_var).ok().filter(|k| !k.trim().is_empty())
}

pub(super) fn is_privacy_mode_active(state: &AppState) -> bool {
    state
        .governance
        .privacy_mode
        .load(std::sync::atomic::Ordering::Acquire)
}

/// Validates and normalizes a local loopback audio server URL (SSRF-safe).
/// Only `http`/`https` targeting strict loopback hosts (`localhost`, `127.0.0.1`, `::1`) are allowed.
pub(crate) fn validate_loopback_audio_url(raw: &str, default_path: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Local audio URL is empty.".to_string());
    }

    let mut url = reqwest::Url::parse(trimmed)
        .map_err(|e| format!("Invalid local audio URL '{}': {}", trimmed, e))?;

    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(format!(
            "Local audio URL must use http or https scheme (got '{}').",
            url.scheme()
        ));
    }

    let is_loopback = match url.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };

    if !is_loopback {
        return Err(
            "Local audio URL must target a loopback address (localhost, 127.0.0.1, or ::1)."
                .to_string(),
        );
    }

    if url.path().is_empty() || url.path() == "/" {
        url.set_path(default_path);
    }

    Ok(url.to_string())
}

pub(super) fn resolve_local_audio_endpoint(
    env_var: &str,
    default_path: &str,
) -> Option<Result<String, String>> {
    let raw = std::env::var(env_var).ok()?;
    if raw.trim().is_empty() {
        return None;
    }
    Some(validate_loopback_audio_url(&raw, default_path))
}

pub(super) async fn synthesize_via_local_http(
    client: &reqwest::Client,
    endpoint: &str,
    model: &str,
    voice: &str,
    text: &str,
    redactor: &crate::secret_redactor::SecretRedactor,
) -> Result<(String, axum::body::Bytes), AppError> {
    let res = client
        .post(endpoint)
        .json(&json!({
            "model": model,
            "input": text,
            "voice": voice,
        }))
        .send()
        .await
        .map_err(|e| {
            AppError::InternalServerError(format!(
                "Local TTS server unreachable at {}: {}",
                endpoint,
                redactor.redact(&e.to_string())
            ))
        })?;

    if !res.status().is_success() {
        let err_text = res.text().await.unwrap_or_default();
        return Err(AppError::InternalServerError(format!(
            "Local TTS server error: {}",
            redactor.redact(&err_text)
        )));
    }

    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "audio/mpeg".to_string());

    let bytes = res.bytes().await.map_err(|e| {
        AppError::InternalServerError(format!(
            "Failed to read local TTS audio response: {}",
            redactor.redact(&e.to_string())
        ))
    })?;

    if bytes.is_empty() {
        return Err(AppError::InternalServerError(
            "Local TTS server returned empty audio stream".to_string(),
        ));
    }

    Ok((content_type, bytes))
}

pub(super) async fn transcribe_via_local_http(
    client: &reqwest::Client,
    endpoint: &str,
    model: &str,
    audio_data: Vec<u8>,
    filename: &str,
    mime_type: &str,
    redactor: &crate::secret_redactor::SecretRedactor,
) -> Result<String, AppError> {
    let part = reqwest::multipart::Part::bytes(audio_data)
        .file_name(filename.to_string())
        .mime_str(mime_type)
        .map_err(|e| AppError::BadRequest(format!("Invalid audio MIME type: {}", e)))?;

    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", model.to_string());

    let res = client
        .post(endpoint)
        .multipart(form)
        .send()
        .await
        .map_err(|e| {
            AppError::InternalServerError(format!(
                "Local Whisper server unreachable at {}: {}",
                endpoint,
                redactor.redact(&e.to_string())
            ))
        })?;

    if !res.status().is_success() {
        let err_text = res.text().await.unwrap_or_default();
        return Err(AppError::InternalServerError(format!(
            "Local Whisper server error: {}",
            redactor.redact(&err_text)
        )));
    }

    let body = res.text().await.map_err(|e| {
        AppError::InternalServerError(format!(
            "Failed to read local Whisper response: {}",
            redactor.redact(&e.to_string())
        ))
    })?;

    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&body) {
        if let Some(text) = parsed.get("text").and_then(|v| v.as_str()) {
            return Ok(text.to_string());
        }
    }

    Ok(body.trim().to_string())
}

/// Normalizes uploaded audio filename and MIME type so cloud and local decoders
/// receive an accurate container format (WebM, OGG, MP4/M4A, MP3, FLAC, or WAV).
pub(crate) fn normalize_audio_upload_meta(
    raw_filename: Option<&str>,
    raw_mime: Option<&str>,
) -> (String, String) {
    let sanitized_filename: Option<String> = raw_filename
        .map(|raw| {
            std::path::Path::new(raw)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
                .collect::<String>()
        })
        .filter(|s| !s.is_empty());

    let base_mime = raw_mime
        .and_then(|m| m.split(';').next())
        .map(|m| m.trim().to_ascii_lowercase())
        .filter(|m| !m.is_empty());

    let inferred_from_mime = match base_mime.as_deref() {
        Some("audio/webm") | Some("video/webm") => Some(("speech.webm", "audio/webm")),
        Some("audio/ogg") | Some("application/ogg") => Some(("speech.ogg", "audio/ogg")),
        Some("audio/mp4") | Some("audio/x-m4a") | Some("audio/m4a") => {
            Some(("speech.m4a", "audio/mp4"))
        }
        Some("audio/mpeg") | Some("audio/mp3") => Some(("speech.mp3", "audio/mpeg")),
        Some("audio/wav") | Some("audio/x-wav") | Some("audio/wave") => {
            Some(("speech.wav", "audio/wav"))
        }
        Some("audio/flac") => Some(("speech.flac", "audio/flac")),
        _ => None,
    };

    if let Some((default_name, canonical_mime)) = inferred_from_mime {
        let ext = default_name.rsplit('.').next().unwrap_or("webm");
        let name = match sanitized_filename.as_deref() {
            Some(existing) if existing.to_ascii_lowercase().ends_with(&format!(".{ext}")) => {
                existing.to_string()
            }
            _ => default_name.to_string(),
        };
        return (name, canonical_mime.to_string());
    }

    if let Some(name) = sanitized_filename {
        let lower = name.to_ascii_lowercase();
        let mime = if lower.ends_with(".webm") {
            "audio/webm"
        } else if lower.ends_with(".ogg") || lower.ends_with(".opus") {
            "audio/ogg"
        } else if lower.ends_with(".m4a") || lower.ends_with(".mp4") {
            "audio/mp4"
        } else if lower.ends_with(".mp3") {
            "audio/mpeg"
        } else if lower.ends_with(".flac") {
            "audio/flac"
        } else {
            "audio/wav"
        };
        return (name, mime.to_string());
    }

    ("speech.webm".to_string(), "audio/webm".to_string())
}

// Metadata: [audio_transport]
