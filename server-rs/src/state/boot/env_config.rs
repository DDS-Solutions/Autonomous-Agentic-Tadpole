//! @docs ARCHITECTURE:State
//!
//! ### AI Assist Note
//! **AppState Boot Auth & Governance Env Loading**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `boot_env_config`.
//! - **Telemetry Link**: Search `[boot_env_config]` in tracing logs.

use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize};
use std::sync::Arc;
use super::BootAuthTokens;
use crate::error::AppError;
use crate::state::hubs::gov::GovernanceHub;
use crate::state::AppState;

impl AppState {
    pub(crate) fn validate_boot_token(token: &str, var_name: &str) -> Result<(), AppError> {
        if cfg!(test) {
            return Ok(());
        }
        let lower = token.to_lowercase();
        if lower.contains("your-")
            || lower.contains("secret-token")
            || lower.contains("placeholder")
            || lower.contains("previous-token")
            || lower.contains("pending-token")
        {
            return Err(AppError::Unauthorized(format!(
                "🚨 FATAL: {} contains insecure placeholder value. Set a cryptographically secure token (openssl rand -hex 32).",
                var_name
            )));
        }
        if token.len() < 32 {
            return Err(AppError::Unauthorized(format!(
                "🚨 FATAL: {} is too short ({} chars). Cryptographic tokens must be at least 32 characters.",
                var_name,
                token.len()
            )));
        }
        Ok(())
    }

    pub(crate) fn load_auth_tokens_from_env() -> Result<BootAuthTokens, AppError> {
        tracing::info!("🔑 [Auth] Loading Neural Token...");
        let deploy_token = match std::env::var("NEURAL_ENGINE_ACCESS_TOKEN")
            .or_else(|_| std::env::var("NEURAL_TOKEN"))
        {
            Ok(token) => {
                let trimmed = token.trim().to_string();
                Self::validate_boot_token(&trimmed, "NEURAL_TOKEN")?;
                trimmed
            }
            Err(_) if cfg!(test) => "ci-test-token-placeholder".to_string(),
            Err(_) => {
                return Err(AppError::Unauthorized(
                    "🚨 FATAL: NEURAL_TOKEN or NEURAL_ENGINE_ACCESS_TOKEN environment variable MUST be set for the engine to start.".to_string(),
                ))
            }
        };

        let admin_token = match std::env::var("NEURAL_TOKEN_ADMIN")
            .ok()
            .map(|s| s.trim().to_string())
        {
            Some(t) if !t.is_empty() => {
                Self::validate_boot_token(&t, "NEURAL_TOKEN_ADMIN")?;
                Some(t)
            }
            _ => None,
        };

        let readonly_token = match std::env::var("NEURAL_TOKEN_READONLY")
            .ok()
            .map(|s| s.trim().to_string())
        {
            Some(t) if !t.is_empty() => {
                Self::validate_boot_token(&t, "NEURAL_TOKEN_READONLY")?;
                Some(t)
            }
            _ => None,
        };

        let deploy_token_old = match std::env::var("NEURAL_TOKEN_OLD")
            .ok()
            .map(|s| s.trim().to_string())
        {
            Some(t) if !t.is_empty() => {
                Self::validate_boot_token(&t, "NEURAL_TOKEN_OLD")?;
                Some(t)
            }
            _ => None,
        };

        let deploy_token_new = match std::env::var("NEURAL_TOKEN_NEW")
            .ok()
            .map(|s| s.trim().to_string())
        {
            Some(t) if !t.is_empty() => {
                Self::validate_boot_token(&t, "NEURAL_TOKEN_NEW")?;
                Some(t)
            }
            _ => None,
        };

        let token_rotated_at = std::env::var("NEURAL_TOKEN_ROTATED_AT")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());
        let token_grace_secs = std::env::var("NEURAL_TOKEN_GRACE_SECS")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());

        Ok(BootAuthTokens {
            deploy_token,
            admin_token,
            readonly_token,
            deploy_token_old,
            deploy_token_new,
            token_rotated_at,
            token_grace_secs,
        })
    }

    pub(crate) fn build_governance_from_env() -> Arc<GovernanceHub> {
        Arc::new(GovernanceHub {
            auto_approve_safe_skills: AtomicBool::new(
                std::env::var("AUTO_APPROVE_SAFE_SKILLS")
                    .map(|s| s == "true")
                    .unwrap_or(false),
            ),
            max_agents: AtomicU32::new(
                std::env::var("MAX_AGENTS")
                    .map(|s| s.parse().unwrap_or(50))
                    .unwrap_or(50),
            ),
            max_clusters: AtomicU32::new(
                std::env::var("MAX_CLUSTERS")
                    .map(|s| s.parse().unwrap_or(10))
                    .unwrap_or(10),
            ),
            max_swarm_depth: AtomicU32::new(
                std::env::var("MAX_SWARM_DEPTH")
                    .map(|s| s.parse().unwrap_or(5))
                    .unwrap_or(5),
            ),
            max_task_length: AtomicUsize::new(
                std::env::var("MAX_TASK_LENGTH")
                    .map(|s| s.parse().unwrap_or(32768))
                    .unwrap_or(32768),
            ),
            default_budget_usd: RwLock::new(
                std::env::var("DEFAULT_AGENT_BUDGET_USD")
                    .map(|s| s.parse().unwrap_or(1.0))
                    .unwrap_or(1.0),
            ),
            active_agents: AtomicU32::new(0),
            recruit_count: AtomicU32::new(0),
            tpm_accumulator: AtomicUsize::new(0),
            privacy_mode: AtomicBool::new(
                std::env::var("PRIVACY_MODE")
                    .map(|v| v.to_lowercase() == "true")
                    .unwrap_or(false),
            ),
            observed_max_depth: AtomicU32::new(0),
        })
    }
}

// Metadata: [boot_env_config]
