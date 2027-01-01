//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Audio Transmission (Voice Gateway)**: Orchestrates the high-fidelity
//! speech synthesis (TTS), transcription (STT), and live capability discovery
//! services for the Tadpole OS engine. Features **Multi-Engine Dispatch**:
//! browser-native Web Speech API, loopback local TTS/Whisper HTTP servers
//! (`LOCAL_TTS_URL` / `LOCAL_WHISPER_URL`), local Piper/Whisper ONNX hooks,
//! and cloud providers (OpenAI TTS, Groq Whisper). Enforces **Privacy Shield**
//! (`privacy_mode`) on all cloud audio paths, SSRF-safe loopback validation on
//! local endpoints, and SHA-256 scoped **Bunker Cache** keys (AUD-01).
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: 400 Bad Request on empty/oversized (>4096 chars or >25MB)
//!   payloads, 403 Forbidden when Privacy Shield blocks cloud engines or non-loopback
//!   local URLs are configured, 501 Not Implemented when provider keys or local
//!   backends are missing.
//! - **Telemetry Link**: Search for `[audio]` or `[BunkerCache]` in `tracing` logs.
//! - **Trace Scope**: `server-rs::routes::audio`

mod transport;
#[allow(unused_imports)]
pub(crate) use transport::{normalize_audio_upload_meta, validate_loopback_audio_url};
use transport::{
    is_privacy_mode_active, resolve_local_audio_endpoint, resolve_provider_key,
    synthesize_via_local_http, transcribe_via_local_http,
};

use crate::error::AppError;
use crate::state::AppState;

use axum::{
    extract::{Multipart, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
#[cfg(feature = "neural-audio")]
use tracing::{error, info};

pub const MAX_TTS_TEXT_CHARS: usize = 4096;

#[derive(Debug, Serialize)]
pub struct AudioEngineCapability {
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AudioCapabilitiesResponse {
    pub privacy_mode: bool,
    pub tts: BTreeMap<String, AudioEngineCapability>,
    pub stt: BTreeMap<String, AudioEngineCapability>,
}


/// Reports live runtime audio capabilities (TTS & STT engines) for capability-driven UI.
pub async fn audio_capabilities(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let privacy_mode = is_privacy_mode_active(&state);
    let has_openai = resolve_provider_key(&state, &["openai"], "OPENAI_API_KEY").is_some();
    let has_groq = resolve_provider_key(&state, &["groq"], "GROQ_API_KEY").is_some();
    let has_google =
        resolve_provider_key(&state, &["google", "gemini"], "GOOGLE_API_KEY").is_some();

    let mut tts = BTreeMap::new();
    tts.insert(
        "browser".to_string(),
        AudioEngineCapability {
            available: true,
            reason: None,
        },
    );
    tts.insert(
        "openai".to_string(),
        AudioEngineCapability {
            available: !privacy_mode && has_openai,
            reason: if privacy_mode {
                Some("Disabled while Privacy Shield (Local-First) is active.".to_string())
            } else if !has_openai {
                Some(
                    "Configure an OpenAI API key in Provider Settings or OPENAI_API_KEY."
                        .to_string(),
                )
            } else {
                None
            },
        },
    );
    tts.insert(
        "gemini-live".to_string(),
        AudioEngineCapability {
            available: !privacy_mode && has_google,
            reason: if privacy_mode {
                Some("Disabled while Privacy Shield (Local-First) is active.".to_string())
            } else if !has_google {
                Some(
                    "Configure a Google/Gemini API key in Provider Settings or GOOGLE_API_KEY."
                        .to_string(),
                )
            } else {
                None
            },
        },
    );
    let local_tts_endpoint = resolve_local_audio_endpoint("LOCAL_TTS_URL", "/v1/audio/speech");
    let local_whisper_endpoint =
        resolve_local_audio_endpoint("LOCAL_WHISPER_URL", "/v1/audio/transcriptions");

    tts.insert(
        "piper".to_string(),
        match &local_tts_endpoint {
            Some(Ok(_)) => AudioEngineCapability {
                available: true,
                reason: None,
            },
            Some(Err(err)) => AudioEngineCapability {
                available: false,
                reason: Some(err.clone()),
            },
            None => AudioEngineCapability {
                available: false,
                reason: Some(if cfg!(feature = "neural-audio") {
                    "Set LOCAL_TTS_URL (e.g. http://127.0.0.1:8880) or configure local Piper ONNX weights.".to_string()
                } else {
                    "Set LOCAL_TTS_URL to a loopback TTS server (e.g. http://127.0.0.1:8880) or build with --features neural-audio.".to_string()
                }),
            },
        },
    );
    tts.insert(
        "groq".to_string(),
        AudioEngineCapability {
            available: false,
            reason: Some(
                "Groq TTS is not supported on this engine; use Browser, OpenAI, Local (Piper/Kokoro), or Gemini Live."
                    .to_string(),
            ),
        },
    );

    let mut stt = BTreeMap::new();
    stt.insert(
        "browser".to_string(),
        AudioEngineCapability {
            available: true,
            reason: None,
        },
    );
    stt.insert(
        "groq".to_string(),
        AudioEngineCapability {
            available: !privacy_mode && has_groq,
            reason: if privacy_mode {
                Some("Disabled while Privacy Shield (Local-First) is active.".to_string())
            } else if !has_groq {
                Some("Configure a Groq API key in Provider Settings or GROQ_API_KEY.".to_string())
            } else {
                None
            },
        },
    );
    stt.insert(
        "whisper".to_string(),
        match &local_whisper_endpoint {
            Some(Ok(_)) => AudioEngineCapability {
                available: true,
                reason: None,
            },
            Some(Err(err)) => AudioEngineCapability {
                available: false,
                reason: Some(err.clone()),
            },
            None => AudioEngineCapability {
                available: false,
                reason: Some(if cfg!(feature = "neural-audio") {
                    "Set LOCAL_WHISPER_URL (e.g. http://127.0.0.1:8001) or configure local Whisper ONNX weights.".to_string()
                } else {
                    "Set LOCAL_WHISPER_URL to a loopback Whisper server (e.g. http://127.0.0.1:8001) or build with --features neural-audio.".to_string()
                }),
            },
        },
    );

    Ok(Json(AudioCapabilitiesResponse {
        privacy_mode,
        tts,
        stt,
    }))
}

/// Parameters for the `text_to_speech` endpoint.
#[derive(Deserialize)]
pub struct SpeechRequest {
    /// The raw text to convert to audio.
    pub text: String,
    /// Targeted voice model (e.g., "alloy", "echo").
    pub voice: Option<String>,
    /// The engine to use: "browser", "piper" (local), or "openai"/"high-tier".
    pub engine: Option<String>,
}

/// Generates audio from text using the requested engine.
///
/// Handles browser fallback, loopback local TTS / Piper streaming,
/// and high-fidelity OpenAI synthesis.
pub async fn text_to_speech(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SpeechRequest>,
) -> Result<impl IntoResponse, AppError> {
    let trimmed = payload.text.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("Text is required".to_string()));
    }

    if payload.text.len() > MAX_TTS_TEXT_CHARS {
        return Err(AppError::BadRequest(format!(
            "Text exceeds maximum allowed length of {} characters",
            MAX_TTS_TEXT_CHARS
        )));
    }

    let engine = payload.engine.as_deref().unwrap_or("browser").trim();
    let voice = payload.voice.as_deref().unwrap_or("alloy");

    if engine == "browser" {
        return Ok((
            StatusCode::OK,
            Json(json!({
                "status": "browser_fallback",
                "message": "Use Web Speech API for this request"
            })),
        )
            .into_response());
    }

    if engine == "piper" || engine == "local" {
        if let Some(endpoint_res) =
            resolve_local_audio_endpoint("LOCAL_TTS_URL", "/v1/audio/speech")
        {
            let endpoint = endpoint_res.map_err(AppError::Forbidden)?;
            let local_model = std::env::var("LOCAL_TTS_MODEL")
                .ok()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| "kokoro".to_string());
            let (content_type, bytes) = synthesize_via_local_http(
                &state.resources.http_client,
                &endpoint,
                &local_model,
                voice,
                &payload.text,
                &state.security.secret_redactor,
            )
            .await?;
            return Ok((
                StatusCode::OK,
                [(header::CONTENT_TYPE, content_type)],
                bytes,
            )
                .into_response());
        }

        if engine == "local" {
            return Err(AppError::NotImplemented(
                "Local TTS requires LOCAL_TTS_URL (e.g. http://127.0.0.1:8880) pointing to a loopback TTS server."
                    .to_string(),
            ));
        }

        #[cfg(feature = "neural-audio")]
        {
            let cache_key =
                crate::agent::audio_cache::BunkerCache::scoped_key("piper", voice, &payload.text);
            if let Ok(Some(cached_audio)) = state.resources.audio_cache.get(&cache_key).await {
                info!("[BunkerCache] Zero-latency hit for scoped voice key");
                let tx = state.comms.audio_stream_tx.clone();
                if let Err(e) = tx.send(cached_audio) {
                    tracing::debug!("[audio] Audio stream receiver closed: {:?}", e);
                }
                return Ok((
                    StatusCode::OK,
                    Json(json!({
                        "status": "cached",
                        "message": "Serving from zero-latency Bunker Cache"
                    })),
                )
                    .into_response());
            }

            let tx = state.comms.audio_stream_tx.clone();
            let audio_engine = state.resources.get_audio_engine().await?;
            let cache = state.resources.audio_cache.clone();
            let text = payload.text.clone();

            tokio::spawn(async move {
                if let Err(e) = audio_engine.speak_stream(&text, tx, cache).await {
                    error!("Piper stream error: {}", e);
                }
            });

            return Ok((
                StatusCode::OK,
                Json(json!({
                    "status": "streaming",
                    "message": "Audio chunks are being broadcast over WebSocket"
                })),
            )
                .into_response());
        }

        #[cfg(not(feature = "neural-audio"))]
        {
            return Err(AppError::NotImplemented(
                "Local Piper TTS is not configured. Set LOCAL_TTS_URL (e.g. http://127.0.0.1:8880), build with --features neural-audio, or use 'browser'/'openai'."
                    .to_string(),
            ));
        }
    }

    if engine != "openai" && engine != "high-tier" {
        return Err(AppError::NotImplemented(format!(
            "TTS engine '{}' is not supported by /v1/engine/speak. Use 'browser', 'openai', or Live Voice WebSocket for 'gemini-live'.",
            engine
        )));
    }

    if is_privacy_mode_active(&state) {
        return Err(AppError::Forbidden(
            "Cloud TTS is disabled while Privacy Shield (Local-First) is active.".to_string(),
        ));
    }

    let api_key = match resolve_provider_key(&state, &["openai"], "OPENAI_API_KEY") {
        Some(k) => k,
        None => {
            return Err(AppError::NotImplemented(
                "High-tier TTS requires OpenAI API key configuration in provider settings or OPENAI_API_KEY environment variable.".to_string(),
            ));
        }
    };

    let model = "tts-1";
    let client = &state.resources.http_client;
    let res = client
        .post("https://api.openai.com/v1/audio/speech")
        .header(header::AUTHORIZATION, format!("Bearer {}", api_key))
        .json(&json!({
            "model": model,
            "input": payload.text,
            "voice": voice,
        }))
        .send()
        .await
        .map_err(|e| {
            AppError::InternalServerError(format!(
                "Network Error: {}",
                state.security.secret_redactor.redact(&e.to_string())
            ))
        })?;

    if res.status().is_success() {
        let bytes = res.bytes().await.map_err(|e| {
            AppError::InternalServerError(format!(
                "Failed to read TTS audio stream: {}",
                state.security.secret_redactor.redact(&e.to_string())
            ))
        })?;
        if bytes.is_empty() {
            return Err(AppError::InternalServerError(
                "TTS provider returned empty audio stream".to_string(),
            ));
        }
        Ok((
            StatusCode::OK,
            [(header::CONTENT_TYPE, "audio/mpeg")],
            bytes,
        )
            .into_response())
    } else {
        let err_text = res.text().await.unwrap_or_default();
        let safe_err = state.security.secret_redactor.redact(&err_text);
        Err(AppError::InternalServerError(format!(
            "TTS Provider Error: {}",
            safe_err
        )))
    }
}

/// Standardized audio transcription endpoint.
///
/// Accepts a multipart form with an audio `file` and optional `engine` (`groq` | `whisper`),
/// forwarding accurate container MIME/filename metadata to the configured STT engine.
pub async fn transcribe_audio(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, AppError> {
    let mut audio_data = Vec::new();
    let mut raw_filename: Option<String> = None;
    let mut raw_mime: Option<String> = None;
    let mut requested_engine: Option<String> = None;

    loop {
        match multipart.next_field().await {
            Ok(Some(field)) => {
                let name = field.name().unwrap_or_default().to_string();
                if name == "file" {
                    raw_filename = field.file_name().map(str::to_string);
                    raw_mime = field.content_type().map(str::to_string);
                    let mut bytes_acc = Vec::new();
                    let mut field = field;
                    while let Some(chunk) = field
                        .chunk()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("Failed to read chunk: {}", e)))?
                    {
                        if bytes_acc.len() + chunk.len() > 25 * 1024 * 1024 {
                            return Err(AppError::BadRequest(
                                "Audio file size exceeds limit of 25MB".to_string(),
                            ));
                        }
                        bytes_acc.extend_from_slice(&chunk);
                    }
                    audio_data = bytes_acc;
                } else if name == "engine" {
                    if let Ok(val) = field.text().await {
                        let trimmed = val.trim().to_ascii_lowercase();
                        if !trimmed.is_empty() {
                            requested_engine = Some(trimmed);
                        }
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                return Err(AppError::BadRequest(format!(
                    "Malformed multipart payload: {}",
                    e
                )));
            }
        }
    }

    if audio_data.is_empty() {
        return Err(AppError::BadRequest("No audio file provided".to_string()));
    }

    let local_whisper_endpoint =
        resolve_local_audio_endpoint("LOCAL_WHISPER_URL", "/v1/audio/transcriptions");

    let engine = match requested_engine.as_deref() {
        Some(explicit) => explicit,
        None if is_privacy_mode_active(&state) && matches!(local_whisper_endpoint, Some(Ok(_))) => {
            "whisper"
        }
        None => "groq",
    };

    if engine == "local" || engine == "whisper" {
        if let Some(endpoint_res) = local_whisper_endpoint {
            let endpoint = endpoint_res.map_err(AppError::Forbidden)?;
            let local_model = std::env::var("LOCAL_WHISPER_MODEL")
                .ok()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| "whisper-1".to_string());
            let (filename, mime_type) =
                normalize_audio_upload_meta(raw_filename.as_deref(), raw_mime.as_deref());
            let text = transcribe_via_local_http(
                &state.resources.http_client,
                &endpoint,
                &local_model,
                audio_data,
                &filename,
                &mime_type,
                &state.security.secret_redactor,
            )
            .await?;
            return Ok(Json(json!({
                "status": "success",
                "text": text
            })));
        }

        #[cfg(feature = "neural-audio")]
        {
            let audio_engine = state.resources.get_audio_engine().await?;
            match audio_engine.listen(audio_data).await {
                Ok(text) => {
                    return Ok(Json(json!({
                        "status": "success",
                        "text": text
                    })))
                }
                Err(e) => {
                    return Err(AppError::NotImplemented(format!(
                        "Local Whisper unavailable: {}",
                        e
                    )))
                }
            }
        }

        #[cfg(not(feature = "neural-audio"))]
        {
            return Err(AppError::NotImplemented(
                "Local Whisper transcription is not configured. Set LOCAL_WHISPER_URL (e.g. http://127.0.0.1:8001), select Groq STT, or build with --features neural-audio.".to_string()
            ));
        }
    }

    if engine != "groq" {
        return Err(AppError::BadRequest(format!(
            "Unsupported STT engine '{}'. Supported values: 'groq', 'whisper'.",
            engine
        )));
    }

    if is_privacy_mode_active(&state) {
        return Err(AppError::Forbidden(
            "Cloud STT transcription is disabled while Privacy Shield (Local-First) is active."
                .to_string(),
        ));
    }

    let api_key = resolve_provider_key(&state, &["groq"], "GROQ_API_KEY").ok_or_else(|| {
        AppError::NotImplemented(
            "Groq STT requires a Groq API key in Provider Settings or GROQ_API_KEY environment variable."
                .to_string(),
        )
    })?;

    let model_id = state
        .registry
        .providers
        .get("groq")
        .and_then(|p| p.audio_model.clone())
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "whisper-large-v3".to_string());

    let (filename, mime_type) =
        normalize_audio_upload_meta(raw_filename.as_deref(), raw_mime.as_deref());

    let config = crate::agent::types::ModelConfig {
        provider: crate::agent::types::ModelProvider::Groq,
        model_id,
        api_key: Some(api_key.clone()),
        ..Default::default()
    };

    let client = (*state.resources.http_client).clone();
    let provider = crate::agent::groq::GroqProvider::new(client, api_key, config);

    let text = provider
        .transcribe(audio_data, &filename, &mime_type)
        .await
        .map_err(|e| AppError::InternalServerError(e.to_string()))?;

    Ok(Json(json!({
        "status": "success",
        "text": text
    })))
}


#[cfg(test)]
mod tests;

// Metadata: [audio]
