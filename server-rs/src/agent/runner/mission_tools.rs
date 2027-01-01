//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Mission Tools**: High-level task management and global project interaction.
//! Includes **Knowledge Search** (vector-based RAG), **Codebase Navigation**,
//! and **Skill Proposals**. Implements **Sovereignty Guard** (Oversight for
//! codebase writes) and **Breadcrumb Resolution** for ambiguous project paths.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[mission_tools]` in tracing logs.
//! - **Failure Path**: Sector RAG (LanceDB) connection error, codebase path
//!   validation failure (traversal block), or sensitive file (e.g. .env) access block.
//! - **Trace Scope**: `server-rs::agent::runner::mission_tools`

mod codebase;
mod lifecycle;
mod peer_vault;

pub(crate) use codebase::is_prohibited_secret_path;

use super::{AgentRunner, RunContext};
use crate::agent::runner::tools::error::ToolExecutionError;
use crate::error::AppError;

impl AgentRunner {
    /// Handles `propose_capability`: submits a new skill, workflow, or hook proposal to the oversight system.
    pub(crate) async fn handle_propose_capability(
        &self,
        ctx: &RunContext,
        fc: &crate::agent::types::ToolCall,
        ) -> Result<String, ToolExecutionError> {
        let cap_type_str = fc
            .args
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("skill");
        let name = fc
            .args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("unnamed");
        let description = fc
            .args
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or_default();

        let cap_type = match cap_type_str {
            "workflow" => crate::agent::types::SkillType::Workflow,
            "hook" => crate::agent::types::SkillType::Hook,
            _ => crate::agent::types::SkillType::Skill,
        };

        // Validation logic
        match cap_type {
            crate::agent::types::SkillType::Skill => {
                if fc.args.get("execution_command").is_none() || fc.args.get("schema").is_none() {
                    return Ok("(Proposal REJECTED: Skill proposals must include 'execution_command' and 'schema' arguments.)".to_string());
                }
            }
            crate::agent::types::SkillType::Workflow => {
                if fc.args.get("content").is_none() {
                    return Ok("(Proposal REJECTED: Workflow proposals must include a 'content' argument.)".to_string());
                }
            }
            crate::agent::types::SkillType::Hook => {
                if fc.args.get("hook_type").is_none() || fc.args.get("content").is_none() {
                    return Ok("(Proposal REJECTED: Hook proposals must include 'hook_type' and 'content' arguments.)".to_string());
                }
            }
        }

        let proposal_id = uuid::Uuid::new_v4().to_string();
        let payload_json = serde_json::to_string(&fc.args).unwrap_or_default();

        tracing::info!(
            "💡 [Cognitive Autonomy] Agent {} proposing a new capability: {} ({})",
            ctx.agent_id,
            name,
            cap_type_str
        );

        // Persist to the capability_proposals table for human review
        sqlx::query(
            "INSERT INTO capability_proposals (id, mission_id, agent_id, capability_type, name, description, payload, status) VALUES (?, ?, ?, ?, ?, ?, ?, 'pending')"
        )
        .bind(&proposal_id)
        .bind(&ctx.mission_id)
        .bind(&ctx.agent_id)
        .bind(cap_type_str)
        .bind(name)
        .bind(description)
        .bind(payload_json)
        .execute(&self.state.resources.pool)
        .await
        .map_err(AppError::Sqlx)?;

        self.broadcast_agent(
            ctx,
            &format!(
                "💡 Oversight: new capability proposal '{}' ({}) submitted for review.",
                name, cap_type_str
            ),
            "warning",
        );

        // Non-blocking response: The agent can proceed with other tasks while approval is pending.
        Ok(format!(
            "(CAPABILITY PROPOSAL SUBMITTED): The proposed {} '{}' has been queued for human oversight (Proposal ID: {}). You may continue your mission while the Governance Hub reviews this capability expansion.",
            cap_type_str, name, proposal_id
        ))
    }

    /// Executes a verification script for a skill.
    pub(crate) async fn run_verification_script(
        &self,
        script: &str,
        skill_name: &str,
        params: &serde_json::Value,
        output: &str,
        cwd: &std::path::Path,
    ) -> Result<String, AppError> {
        let shell = if cfg!(windows) { "powershell" } else { "sh" };
        let flag = if cfg!(windows) { "-Command" } else { "-c" };

        let mut cmd = tokio::process::Command::new(shell);
        cmd.kill_on_drop(true)
            .arg(flag)
            .arg(script);

        // Enforce strict environment isolation: do not leak parent API keys or secrets
        cmd.env_clear();
        cmd.env("SKILL_NAME", skill_name)
            .env("SKILL_PARAMS", params.to_string())
            .env("SKILL_OUTPUT", output);

        #[cfg(windows)]
        {
            if let Ok(val) = std::env::var("SystemRoot") {
                cmd.env("SystemRoot", val);
            }
            if let Ok(val) = std::env::var("COMSPEC") {
                cmd.env("COMSPEC", val);
            }
            if let Ok(val) = std::env::var("PATHEXT") {
                cmd.env("PATHEXT", val);
            }
            if let Ok(val) = std::env::var("PATH") {
                cmd.env("PATH", val);
            }
            if let Ok(val) = std::env::var("TEMP") {
                cmd.env("TEMP", val);
            }
        }
        #[cfg(not(windows))]
        {
            if let Ok(val) = std::env::var("PATH") {
                cmd.env("PATH", val);
            }
            if let Ok(val) = std::env::var("HOME") {
                cmd.env("HOME", val);
            }
        }

        cmd.current_dir(cwd)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let child = cmd
            .spawn()
            .map_err(|e| AppError::InternalServerError(format!("Failed to spawn verification script: {}", e)))?;

        let output = child.wait_with_output().await.map_err(|e: std::io::Error| AppError::Io(e))?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(AppError::InternalServerError(format!(
                "Verification script failed ({}): {}",
                output.status,
                err
            )))
        }
    }

    /// Executes a single hardcoded, allowlisted `VerificationCheckKind` inside `cwd`
    /// with strict environment isolation (no shell string interpolation, 120s timeout).
    pub(crate) async fn run_allowlisted_mandate_check(
        &self,
        check: crate::agent::types::VerificationCheckKind,
        cwd: &std::path::Path,
    ) -> (&'static str, bool, String) {
        use crate::agent::types::VerificationCheckKind;

        let (label, program, args): (&'static str, &str, &[&str]) = match check {
            VerificationCheckKind::CargoCheck => ("cargo_check", "cargo", &["check", "--workspace"]),
            VerificationCheckKind::NpmLint => {
                let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
                ("npm_lint", npm, &["run", "lint"])
            }
            VerificationCheckKind::NpmTest => {
                let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
                ("npm_test", npm, &["test"])
            }
            VerificationCheckKind::ParityGuard => {
                ("parity_guard", "python", &["execution/parity_guard.py"])
            }
            VerificationCheckKind::SecurityScan => {
                ("security_scan", "python", &["execution/security_scan.py"])
            }
        };

        let mut cmd = tokio::process::Command::new(program);
        cmd.kill_on_drop(true)
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        #[cfg(windows)]
        {
            for key in ["SystemRoot", "COMSPEC", "PATHEXT", "PATH", "TEMP", "TMP", "USERPROFILE", "CARGO_HOME", "RUSTUP_HOME"] {
                if let Ok(val) = std::env::var(key) {
                    cmd.env(key, val);
                }
            }
        }
        #[cfg(not(windows))]
        {
            for key in ["PATH", "HOME", "TMPDIR", "CARGO_HOME", "RUSTUP_HOME"] {
                if let Ok(val) = std::env::var(key) {
                    cmd.env(key, val);
                }
            }
        }

        let fut = async {
            let child = cmd.spawn().map_err(|e| format!("Failed to spawn '{}': {}", program, e))?;
            let out = child
                .wait_with_output()
                .await
                .map_err(|e| format!("Failed awaiting '{}': {}", program, e))?;
            if out.status.success() {
                Ok("Passed".to_string())
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let stdout = String::from_utf8_lossy(&out.stdout);
                let snippet = if !stderr.trim().is_empty() {
                    stderr.trim()
                } else {
                    stdout.trim()
                };
                let brief = self.safe_truncate(snippet, 300);
                Err(format!("Exited with {}: {}", out.status, brief))
            }
        };

        match tokio::time::timeout(std::time::Duration::from_secs(120), fut).await {
            Ok(Ok(summary)) => (label, true, summary),
            Ok(Err(summary)) => (label, false, summary),
            Err(_) => (label, false, "Timed out after 120s".to_string()),
        }
    }
}






// Metadata: [mission_tools]
