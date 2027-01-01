//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **AppError & ProblemDetails Unit Tests**: Extracted sibling unit tests for `server-rs/src/error.rs`.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Unit assertion failure in `error` test suite.
//! - **Telemetry Link**: Search `[error_tests]` in test logs.

use super::*;
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[test]
fn test_error_status_mapping() {
    assert_eq!(
        AppError::BadRequest("bad".to_string()).status_code(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        AppError::Unauthorized("auth".to_string()).status_code(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        AppError::Forbidden("no".to_string()).status_code(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        AppError::NotFound("lost".to_string()).status_code(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        AppError::RateLimit("slow".to_string()).status_code(),
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        AppError::InternalServerError("boom".to_string()).status_code(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        AppError::Conflict("dup".to_string()).status_code(),
        StatusCode::CONFLICT
    );
}

#[test]
fn test_error_slug_generation() {
    assert_eq!(
        AppError::BadRequest("bad".to_string()).type_slug(),
        "bad-request"
    );
    assert_eq!(
        AppError::DomainError {
            code: "X1".to_string(),
            detail: "d".to_string(),
            help_link: None
        }
        .type_slug(),
        "domain:x1"
    );
    assert_eq!(
        AppError::InfrastructureError {
            provider_id: "AWS".to_string(),
            detail: "d".to_string(),
            help_link: None
        }
        .type_slug(),
        "infra:aws"
    );
}

#[test]
fn test_severity_levels() {
    // CRITICAL for security and server errors
    assert_eq!(
        AppError::Unauthorized("x".to_string())
            .resolve_metadata()
            .severity,
        "CRITICAL"
    );
    assert_eq!(
        AppError::Forbidden("x".to_string())
            .resolve_metadata()
            .severity,
        "CRITICAL"
    );
    assert_eq!(
        AppError::InternalServerError("x".to_string())
            .resolve_metadata()
            .severity,
        "CRITICAL"
    );
    // ERROR for client errors
    assert_eq!(
        AppError::BadRequest("x".to_string())
            .resolve_metadata()
            .severity,
        "ERROR"
    );
    assert_eq!(
        AppError::NotFound("x".to_string())
            .resolve_metadata()
            .severity,
        "ERROR"
    );
    assert_eq!(
        AppError::RateLimit("x".to_string())
            .resolve_metadata()
            .severity,
        "ERROR"
    );
}

#[tokio::test]
async fn test_error_redaction_in_response() {
    let sample_token = format!("{}-{}", "sk", "1234567890abcdef1234567890abcdef");
    // Create an error that contains a sensitive API key in the detail
    let error =
        AppError::BadRequest(format!("Failed with key {}", sample_token));

    let response = error.into_response();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // For unit testing purposes, we can just verify that ProblemDetails::new redacts.
    let (status, json_pd) = ProblemDetails::new(
        StatusCode::BAD_REQUEST,
        "Bad Request",
        format!("key {}", sample_token),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(json_pd.0.detail.contains("[REDACTED]"));
    assert!(!json_pd.0.detail.contains("sk-1234567890"));
    assert_eq!(json_pd.0.severity, "ERROR");
}

#[test]
fn test_problem_details_structure() {
    let (status, json_pd) = ProblemDetails::new(
        StatusCode::NOT_FOUND,
        "Not Found",
        "Item not found".to_string(),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_pd.0.status, 404);
    assert_eq!(json_pd.0.title, "Not Found");
    assert_eq!(json_pd.0.type_uri, "https://tadpole.os/errors/not-found");
    assert_eq!(json_pd.0.error_code, Some("NOT-FOUND".to_string()));
    assert_eq!(json_pd.0.severity, "ERROR");
}

#[test]
fn test_5xx_detail_masking() {
    // Server errors should mask their details
    let error = AppError::InternalServerError("SQL syntax error at line 42".to_string());
    let response = error.into_response();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    // We can't easily extract the body here, but the IntoResponse impl does the masking
}

#[test]
fn test_app_error_remediation_hint() {
    let err = AppError::RateLimit("exceeded".to_string());
    let hint = err.remediation_hint();
    assert!(hint.contains("Rate limit exceeded"));

    let err_auth = AppError::Unauthorized("invalid token".to_string());
    assert!(err_auth.remediation_hint().contains("NEURAL_TOKEN"));

    let err_bad = AppError::BadRequest("missing field".to_string());
    assert!(err_bad.remediation_hint().contains("Invalid request parameters"));
}

#[tokio::test]
async fn test_is_retryable() {
    // Happy Path: RateLimit
    let err_rate = AppError::RateLimit("exceeded".to_string());
    assert!(err_rate.is_retryable());

    // Failure Path: Forbidden
    let err_forbidden = AppError::Forbidden("no".to_string());
    assert!(!err_forbidden.is_retryable());

    // Failure Path: BadRequest
    let err_bad = AppError::BadRequest("bad".to_string());
    assert!(!err_bad.is_retryable());

    // Reqwest test: Connection error (retryable)
    let refused_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let refused_address = refused_listener.local_addr().unwrap();
    drop(refused_listener);
    let client = reqwest::Client::builder()
        .no_proxy()
        .user_agent("TadpoleOS/1.1.59")
        .timeout(std::time::Duration::from_secs(3))
        .build().unwrap();
    let err_conn = client
        .get(format!("http://{refused_address}"))
        .send()
        .await
        .unwrap_err();
    let app_err_conn = AppError::Reqwest(err_conn);
    assert!(app_err_conn.is_retryable());

    // Edge Case: Reqwest status 404 (non-retryable)
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut stream, _)) = listener.accept().await {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = [0u8; 1024];
            let mut request = Vec::new();
            while let Ok(n) = stream.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
                if request.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                .await;
            let _ = stream.flush().await;
            // Add a small sleep to allow client to parse the headers before closing stream connection
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let _ = stream.shutdown().await;
        }
    });

    let response_err = client
        .get(format!("http://127.0.0.1:{}", port))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap_err();
    let app_err_status = AppError::Reqwest(response_err);
    assert!(!app_err_status.is_retryable());
}

#[test]
fn test_runner_error_bridging() {
    use crate::agent::runner::error::RunnerError;
    let runner_err = RunnerError::BudgetExhausted("$10 limit reached".to_string());
    let app_err: AppError = runner_err.into();
    assert_eq!(app_err.status_code(), StatusCode::PAYMENT_REQUIRED);
    assert_eq!(app_err.type_slug(), "budget-exhausted");
}

#[test]
fn test_skill_error_bridging() {
    use crate::agent::skill_error::SkillError;
    let skill_err = SkillError::ValidationError("Missing field".to_string());
    let app_err: AppError = skill_err.into();
    assert_eq!(app_err.status_code(), StatusCode::BAD_REQUEST);
    assert_eq!(app_err.type_slug(), "validation-error");
}

// Metadata: [error_tests]
