//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **Audio Routes Unit Tests**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `audio_routes_tests`.
//! - **Telemetry Link**: Search `[audio_routes_tests]` in tracing logs.


use super::*;
use axum::body::Body;
use axum::http::Request;
use axum::routing::{get, post};
use axum::Router;
use std::sync::atomic::Ordering;
use tower::util::ServiceExt;

#[test]
fn test_validate_loopback_audio_url_allows_loopback_and_blocks_remote() {
    assert_eq!(
        validate_loopback_audio_url("http://127.0.0.1:8880", "/v1/audio/speech").unwrap(),
        "http://127.0.0.1:8880/v1/audio/speech"
    );
    assert_eq!(
        validate_loopback_audio_url("http://localhost:8001/custom", "/v1/audio/transcriptions")
            .unwrap(),
        "http://localhost:8001/custom"
    );
    assert!(validate_loopback_audio_url("http://[::1]:8001", "/v1/audio/speech").is_ok());

    // SSRF guard: reject remote hosts, cloud metadata IPs, and non-HTTP schemes
    assert!(validate_loopback_audio_url("http://169.254.169.254/latest", "/v1").is_err());
    assert!(validate_loopback_audio_url("https://evil.example.com/tts", "/v1").is_err());
    assert!(validate_loopback_audio_url("file:///etc/passwd", "/v1").is_err());
    assert!(validate_loopback_audio_url("   ", "/v1").is_err());
}

#[test]
fn test_normalize_audio_upload_meta() {
    assert_eq!(
        normalize_audio_upload_meta(Some("clip.webm"), Some("audio/webm;codecs=opus")),
        ("clip.webm".to_string(), "audio/webm".to_string())
    );
    assert_eq!(
        normalize_audio_upload_meta(Some("../../evil.wav"), Some("audio/ogg")),
        ("speech.ogg".to_string(), "audio/ogg".to_string())
    );
    assert_eq!(
        normalize_audio_upload_meta(Some("memo.m4a"), None),
        ("memo.m4a".to_string(), "audio/mp4".to_string())
    );
    assert_eq!(
        normalize_audio_upload_meta(None, None),
        ("speech.webm".to_string(), "audio/webm".to_string())
    );
}

#[tokio::test]
async fn test_speak_missing_and_oversized_text() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let app: Router = Router::new()
        .route("/", post(text_to_speech))
        .with_state(state);

    let empty_req = Request::builder()
        .method("POST")
        .uri("/")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_string(&json!({ "text": "   " })).unwrap()))
        .unwrap();
    assert_eq!(app.clone().oneshot(empty_req).await.unwrap().status(), StatusCode::BAD_REQUEST);

    let oversized_req = Request::builder()
        .method("POST")
        .uri("/")
        .header("Content-Type", "application/json")
        .body(Body::from(
            serde_json::to_string(&json!({ "text": "a".repeat(MAX_TTS_TEXT_CHARS + 1) }))
                .unwrap(),
        ))
        .unwrap();
    assert_eq!(app.oneshot(oversized_req).await.unwrap().status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_speak_browser_fallback() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    let app: Router = Router::new()
        .route("/", post(text_to_speech))
        .with_state(state);

    let req = Request::builder()
        .method("POST")
        .uri("/")
        .header("Content-Type", "application/json")
        .body(Body::from(
            serde_json::to_string(&json!({
                "text": "Hello",
                "engine": "browser"
            }))
            .unwrap(),
        ))
        .unwrap();

    let response = app.oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["status"], "browser_fallback");
}

#[tokio::test]
async fn test_speak_privacy_shield_blocks_openai() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    state.governance.privacy_mode.store(true, Ordering::Release);

    let app: Router = Router::new()
        .route("/", post(text_to_speech))
        .with_state(state);

    let req = Request::builder()
        .method("POST")
        .uri("/")
        .header("Content-Type", "application/json")
        .body(Body::from(
            serde_json::to_string(&json!({
                "text": "Hello",
                "engine": "openai"
            }))
            .unwrap(),
        ))
        .unwrap();

    let response = app.oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_audio_capabilities_reflects_privacy_mode() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    state.governance.privacy_mode.store(true, Ordering::Release);

    let app: Router = Router::new()
        .route("/capabilities", get(audio_capabilities))
        .with_state(state);

    let req = Request::builder()
        .method("GET")
        .uri("/capabilities")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(response.into_body(), 8192)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["privacy_mode"], true);
    assert_eq!(body["tts"]["browser"]["available"], true);
    assert_eq!(body["tts"]["openai"]["available"], false);
    assert_eq!(body["tts"]["gemini-live"]["available"], false);
    assert_eq!(body["stt"]["browser"]["available"], true);
    assert_eq!(body["stt"]["groq"]["available"], false);
}

#[tokio::test]
async fn test_transcribe_missing_audio_and_privacy_block() {
    let state = Arc::new(AppState::new_minimal_mock().await);
    state.governance.privacy_mode.store(true, Ordering::Release);

    let app: Router = Router::new()
        .route("/", post(transcribe_audio))
        .with_state(state);

    let missing_req = Request::builder()
        .method("POST")
        .uri("/")
        .header("Content-Type", "multipart/form-data; boundary=X")
        .body(Body::from("--X--"))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(missing_req).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );

    let boundary = "BOUNDARY123";
    let multipart_body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"engine\"\r\n\r\ngroq\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.webm\"\r\nContent-Type: audio/webm\r\n\r\nFAKEAUDIO\r\n--{b}--\r\n",
        b = boundary
    );
    let blocked_req = Request::builder()
        .method("POST")
        .uri("/")
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={}", boundary),
        )
        .body(Body::from(multipart_body))
        .unwrap();
    assert_eq!(
        app.oneshot(blocked_req).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
}

// Metadata: [audio_routes_tests]
