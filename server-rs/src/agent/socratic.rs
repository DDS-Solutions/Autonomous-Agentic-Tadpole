//! @docs ARCHITECTURE:Agent
//! @docs OPERATIONS_MANUAL:SwarmManagement
//!
//! ### AI Assist Note
//! **Socratic Context Auto-Injection**: Deterministic compilation and injection of the
//! 4-Pillar Socratic Context Envelope (Scope, Performance Threshold, Architecture Mode, Pre-Cleared Failure Policies)
//! to enable 0-turn Socratic Gate passes in autonomous multi-agent swarms.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Malformed envelope payload or missing contract fields.
//! - **Telemetry Link**: Search `[socratic]` in tracing logs.
//! - **Trace Scope**: `server-rs::agent::socratic`

use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub const ENVELOPE_VERSION: &str = "1.0";
pub const STATUS_PRE_CLEARED: &str = "PRE_CLEARED_GATE_PASS";

/// Strongly-typed Blast Radius level with explicit descriptive scope.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, specta::Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum BlastRadiusLevel {
    /// Level 1: Read-Only operations, zero filesystem or database mutation.
    Level1ReadOnly,
    /// Level 2: Workspace-local mutations permitted (source files, artifacts).
    #[default]
    Level2WorkspaceLocal,
    /// Level 3: System-wide changes, database schema DDL, or external network operations.
    Level3SystemWide,
}

impl BlastRadiusLevel {
    pub fn as_u8(&self) -> u8 {
        match self {
            Self::Level1ReadOnly => 1,
            Self::Level2WorkspaceLocal => 2,
            Self::Level3SystemWide => 3,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::Level1ReadOnly => "Level 1 (Read-Only / Zero Mutation)",
            Self::Level2WorkspaceLocal => "Level 2 (Workspace-Local Mutation)",
            Self::Level3SystemWide => "Level 3 (System-Wide / High Blast Radius)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ScopeContract {
    pub target_paths: Vec<String>,
    pub blast_radius_level: u8,
    pub blast_radius_description: String,
    pub mutation_allowed: bool,
    pub database_mutation_allowed: bool,
    pub mission_vector: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceThreshold {
    pub budget_usd_cap: f64,
    pub budget_cents_cap: u64,
    pub max_swarm_depth: u32,
    pub target_turn_latency_ms: u32,
    pub active_model_slot: u8,
    pub timeout_seconds: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ArchitectureMode {
    pub mode_name: String,
    pub privacy_shield_enforced: bool,
    pub standards_compliance: Vec<String>,
    pub assigned_persona: String,
}

/// Profile classification to dynamically assign failure policies.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PolicyProfile {
    Standard,
    AuditSecurity,
    LocalAirGap,
}

/// Configurable defaults for Socratic Envelope compilation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SocraticDefaults {
    pub default_paths: Vec<String>,
    pub default_failure_modes: Vec<String>,
    pub audit_failure_modes: Vec<String>,
    pub airgap_failure_modes: Vec<String>,
    pub default_compliance: Vec<String>,
}

impl Default for SocraticDefaults {
    fn default() -> Self {
        Self {
            default_paths: vec!["src/".to_string(), "server-rs/src/".to_string()],
            default_failure_modes: vec![
                "Circuit Breaker: Halt after 3 non-convergent iterations as Logic-Blocker (Directive #3).".to_string(),
                "Air-Gap Shield: Local Ollama fallback strictly enforced if cloud providers blocked (PRIVACY_MODE).".to_string(),
                "Tool Execution Rule: Check execution/ for existing tools before writing ad-hoc scripts (Layer 1/2/3).".to_string(),
                "Verification Gate: Require automated validation pass (parity_guard / vitest) before state commit.".to_string(),
            ],
            audit_failure_modes: vec![
                "Zero Trust Gate: Enforce parameter isolation and local sandbox boundary on all tool invocations.".to_string(),
                "Circuit Breaker: Halt after 3 non-convergent iterations as Logic-Blocker (Directive #3).".to_string(),
                "Verification Gate: Full parity guard and AI context validation mandatory before state commit.".to_string(),
                "Secret Redaction: Redact sensitive tokens and environment variables from telemetry streams.".to_string(),
            ],
            airgap_failure_modes: vec![
                "Air-Gap Mandate: 100% local model routing; all outbound cloud requests prohibited.".to_string(),
                "Circuit Breaker: Halt after 3 non-convergent iterations as Logic-Blocker (Directive #3).".to_string(),
                "Local Inference Resilience: Allocate 300s TTL for complex reasoning tasks on local hardware.".to_string(),
            ],
            default_compliance: vec![
                "Zero Trust".to_string(),
                "L1/L2/L3 agentskills.io".to_string(),
                "DESIGN.md".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SocraticContextEnvelope {
    pub envelope_version: String,
    pub status: String,
    pub target_agent_id: String,
    pub target_agent_name: String,
    pub target_agent_role: String,
    pub scope_contract: ScopeContract,
    pub performance_threshold: PerformanceThreshold,
    pub architecture_mode: ArchitectureMode,
    pub pre_cleared_failure_modes: Vec<String>,
}

impl SocraticContextEnvelope {
    /// Compiles a Socratic Context Envelope with custom configuration defaults and profile selection.
    #[allow(clippy::too_many_arguments)]
    pub fn compile_with_config(
        agent_id: &str,
        agent_name: &str,
        agent_role: &str,
        mission_vector: &str,
        target_paths: Option<Vec<String>>,
        blast_level: BlastRadiusLevel,
        budget_usd_cap: Option<f64>,
        active_slot: Option<u8>,
        is_privacy_mode: bool,
        config: &SocraticDefaults,
    ) -> Self {
        let slot = active_slot.unwrap_or(2);
        let latency_target = if slot == 2 { 1500 } else { 10000 };
        let paths = target_paths.unwrap_or_else(|| config.default_paths.clone());

        let role_lower = agent_role.to_lowercase();
        let vector_lower = mission_vector.to_lowercase();
        let is_security_or_audit = vector_lower.contains("audit")
            || vector_lower.contains("security")
            || role_lower.contains("security")
            || role_lower.contains("auditor")
            || role_lower.contains("qa");

        let (mode_name, failure_modes) = if is_security_or_audit {
            (
                "Nexus Engineer Mode (Zero Trust Auditor + Principal QA)".to_string(),
                config.audit_failure_modes.clone(),
            )
        } else if is_privacy_mode {
            (
                "Sovereign Air-Gap Mode (100% Local Privacy Shield)".to_string(),
                config.airgap_failure_modes.clone(),
            )
        } else {
            (
                "Sovereign 3-Layer Architecture (Directives -> Orchestration -> Execution)".to_string(),
                config.default_failure_modes.clone(),
            )
        };

        let budget_usd = budget_usd_cap.unwrap_or(1.0);
        let budget_cents = (budget_usd * 100.0).round().max(0.0) as u64;

        Self {
            envelope_version: ENVELOPE_VERSION.to_string(),
            status: STATUS_PRE_CLEARED.to_string(),
            target_agent_id: agent_id.to_string(),
            target_agent_name: agent_name.to_string(),
            target_agent_role: agent_role.to_string(),
            scope_contract: ScopeContract {
                target_paths: paths,
                blast_radius_level: blast_level.as_u8(),
                blast_radius_description: blast_level.description().to_string(),
                mutation_allowed: blast_level != BlastRadiusLevel::Level1ReadOnly,
                database_mutation_allowed: blast_level == BlastRadiusLevel::Level3SystemWide,
                mission_vector: mission_vector.to_string(),
            },
            performance_threshold: PerformanceThreshold {
                budget_usd_cap: budget_usd,
                budget_cents_cap: budget_cents,
                max_swarm_depth: 5,
                target_turn_latency_ms: latency_target,
                active_model_slot: slot,
                timeout_seconds: if is_privacy_mode { 300 } else { 120 },
            },
            architecture_mode: ArchitectureMode {
                mode_name,
                privacy_shield_enforced: is_privacy_mode,
                standards_compliance: config.default_compliance.clone(),
                assigned_persona: agent_role.to_string(),
            },
            pre_cleared_failure_modes: failure_modes,
        }
    }

    /// Compiles a standard deterministic Socratic Context Envelope using global system defaults.
    #[allow(clippy::too_many_arguments)]
    pub fn compile(
        agent_id: &str,
        agent_name: &str,
        agent_role: &str,
        mission_vector: &str,
        target_paths: Option<Vec<String>>,
        budget_cap: Option<f64>,
        active_slot: Option<u8>,
        is_privacy_mode: bool,
    ) -> Self {
        let defaults = SocraticDefaults::default();
        Self::compile_with_config(
            agent_id,
            agent_name,
            agent_role,
            mission_vector,
            target_paths,
            BlastRadiusLevel::Level2WorkspaceLocal,
            budget_cap,
            active_slot,
            is_privacy_mode,
            &defaults,
        )
    }

    /// Formats the Socratic Context Envelope as markdown for prompt pre-injection.
    pub fn to_markdown(&self) -> String {
        let paths = self.scope_contract.target_paths.join(", ");
        let mut md = String::with_capacity(1024);
        md.push_str("<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED -->\n");
        md.push_str("### 🛡️ Pre-Injected Socratic Context Contract (Zero-Stall Gate Pass)\n");
        md.push_str(&format!(
            "*Target Node: `{}` (`{}`) | Mission: {}*\n\n",
            self.target_agent_name, self.target_agent_role, self.scope_contract.mission_vector
        ));
        md.push_str(&format!(
            "1. 🎯 **[SCOPE_CONTRACT]**\n\
               - **Target Paths**: `{}`\n\
               - **Blast Radius**: `{}` (Mutations: {})\n\
               - **Database Mutation**: {}\n\n",
            paths,
            self.scope_contract.blast_radius_description,
            if self.scope_contract.mutation_allowed { "Allowed" } else { "Read-Only" },
            if self.scope_contract.database_mutation_allowed { "Allowed" } else { "Blocked (Read-Only Registry)" },
        ));
        md.push_str(&format!(
            "2. ⚡ **[PERFORMANCE_THRESHOLD]**\n\
               - **Fiscal Budget Cap**: `${:.2} USD` ({}¢)\n\
               - **Max Swarm Depth**: `Depth <= {}` | **Turn Latency Target**: `< {}ms` (Slot {})\n\
               - **Execution Timeout**: `{}s`\n\n",
            self.performance_threshold.budget_usd_cap,
            self.performance_threshold.budget_cents_cap,
            self.performance_threshold.max_swarm_depth,
            self.performance_threshold.target_turn_latency_ms,
            self.performance_threshold.active_model_slot,
            self.performance_threshold.timeout_seconds,
        ));
        md.push_str(&format!(
            "3. 🏛️ **[ARCHITECTURE_MODE]**\n\
               - **Active Mode**: `{}`\n\
               - **Privacy Shield**: `{}`\n\
               - **Governance Compliance**: {}\n\n",
            self.architecture_mode.mode_name,
            if self.architecture_mode.privacy_shield_enforced { "ENFORCED (100% Local Air-Gap)" } else { "Standard" },
            self.architecture_mode.standards_compliance.join(", "),
        ));
        md.push_str("4. ⚖️ **[PRE-CLEARED FAILURE POLICIES & TRADE-OFFS]**\n");
        for policy in &self.pre_cleared_failure_modes {
            md.push_str(&format!("   - {}\n", policy));
        }
        md.push_str("<!-- /SOCRATIC_GATE_ENVELOPE -->\n\n");
        md
    }

    /// Auto-injects the Socratic markdown header into the initial prompt text if not already present.
    pub fn inject_into_prompt<'a>(&self, prompt: &'a str) -> Cow<'a, str> {
        if prompt.contains("SOCRATIC_GATE_ENVELOPE") {
            Cow::Borrowed(prompt)
        } else {
            Cow::Owned(format!("{}{}", self.to_markdown(), prompt))
        }
    }
}

/// Strips paired `SOCRATIC_GATE_ENVELOPE` blocks and any closed or unclosed HTML comments in O(n)
/// time, then extracts a clean single-line mission title truncated to `max_chars`.
pub fn extract_mission_title(raw: &str, max_chars: usize) -> String {
    let lower = raw.to_ascii_lowercase();
    let mut after_comments = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    let mut no_more_closing_envelopes = false;

    while cursor < raw.len() {
        let Some(rel_start) = lower[cursor..].find("<!--") else {
            after_comments.push_str(&raw[cursor..]);
            break;
        };
        let start = cursor + rel_start;
        after_comments.push_str(&raw[cursor..start]);
        after_comments.push(' ');

        let after_open = lower[start + 4..].trim_start();
        if !no_more_closing_envelopes && after_open.starts_with("socratic_gate_envelope") {
            let mut scan = start + 4;
            let mut matched_close_end = None;
            while scan < raw.len() {
                let Some(rel_next) = lower[scan..].find("<!--") else {
                    break;
                };
                let next_comment = scan + rel_next;
                if lower[next_comment + 4..]
                    .trim_start()
                    .starts_with("/socratic_gate_envelope")
                {
                    if let Some(rel_end) = lower[next_comment + 4..].find("-->") {
                        matched_close_end = Some(next_comment + 4 + rel_end + 3);
                    }
                    break;
                }
                scan = next_comment + 4;
            }
            if let Some(close_end) = matched_close_end {
                cursor = close_end;
                continue;
            }
            no_more_closing_envelopes = true;
        }

        if let Some(rel_end) = lower[start + 4..].find("-->") {
            cursor = start + 4 + rel_end + 3;
        } else {
            break;
        }
    }

    for raw_line in after_comments.lines() {
        let trimmed = raw_line
            .trim()
            .trim_start_matches(['#', '>', '*', '-', ' ', '\t']);
        if trimmed.is_empty() {
            continue;
        }
        let cleaned_line = strip_mission_objective_prefix(trimmed);
        let collapsed: String = cleaned_line
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let Some(first_alnum) = collapsed
            .char_indices()
            .find(|(_, c)| c.is_alphanumeric())
            .map(|(idx, _)| idx)
        else {
            continue;
        };
        if collapsed[first_alnum..]
            .to_ascii_lowercase()
            .starts_with("pre-injected socratic context contract")
        {
            continue;
        }
        if max_chars == 0 {
            return String::from("Untitled Sovereign Mission");
        }
        let mut chars = collapsed.chars();
        let snippet: String = chars.by_ref().take(max_chars).collect();
        return if chars.next().is_some() {
            format!("{}...", snippet.trim_end())
        } else {
            snippet
        };
    }

    String::from("Untitled Sovereign Mission")
}

fn strip_mission_objective_prefix(line: &str) -> &str {
    let Some(idx) = line
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(i, _)| i)
    else {
        return line;
    };
    let rest = &line[idx..];
    let lower = rest.to_ascii_lowercase();
    if let Some(after_mission) = lower.strip_prefix("mission") {
        let ws_len = after_mission.len() - after_mission.trim_start().len();
        if ws_len > 0 && after_mission[ws_len..].starts_with("objective:") {
            let prefix_byte_len = "mission".len() + ws_len + "objective:".len();
            return rest[prefix_byte_len..].trim_start();
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_socratic_envelope_compilation() {
        let envelope = SocraticContextEnvelope::compile(
            "99",
            "Agent 99 (QA-99)",
            "quality-auditor",
            "System Audit",
            Some(vec!["src/".to_string()]),
            Some(1.50),
            Some(2),
            true,
        );

        assert_eq!(envelope.target_agent_id, "99");
        assert_eq!(envelope.performance_threshold.active_model_slot, 2);
        assert_eq!(envelope.performance_threshold.target_turn_latency_ms, 1500);
        assert_eq!(envelope.performance_threshold.budget_cents_cap, 150);
        assert!(envelope.architecture_mode.privacy_shield_enforced);
        assert!(envelope.architecture_mode.mode_name.contains("Nexus Engineer Mode"));
        assert_eq!(envelope.scope_contract.blast_radius_level, 2);
        assert!(envelope.scope_contract.blast_radius_description.contains("Workspace-Local"));

        let md = envelope.to_markdown();
        assert!(md.contains("SOCRATIC_GATE_ENVELOPE: PRE-CLEARED"));
        assert!(md.contains("Target Node: `Agent 99 (QA-99)`"));
        assert!(md.contains("Turn Latency Target"));
        assert!(md.contains("1500ms"));
        assert!(md.contains("150¢"));
    }

    #[test]
    fn test_socratic_envelope_injection() {
        let envelope = SocraticContextEnvelope::compile(
            "system_architect",
            "System Architect",
            "architect",
            "Feature Blueprint",
            None,
            None,
            None,
            false,
        );

        let base_prompt = "Build the new telemetry widget.";
        let injected = envelope.inject_into_prompt(base_prompt);

        assert!(injected.starts_with("<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED -->"));
        assert!(injected.ends_with("Build the new telemetry widget."));

        // Idempotence: do not inject twice
        let injected_twice = envelope.inject_into_prompt(&injected);
        assert_eq!(injected, injected_twice);
    }

    #[test]
    fn test_socratic_blast_radius_levels() {
        let defaults = SocraticDefaults::default();
        let read_only_envelope = SocraticContextEnvelope::compile_with_config(
            "scout",
            "Explorer Scout",
            "researcher",
            "Code Recon",
            None,
            BlastRadiusLevel::Level1ReadOnly,
            Some(0.50),
            Some(2),
            false,
            &defaults,
        );

        assert_eq!(read_only_envelope.scope_contract.blast_radius_level, 1);
        assert!(!read_only_envelope.scope_contract.mutation_allowed);
        assert!(!read_only_envelope.scope_contract.database_mutation_allowed);
        assert!(read_only_envelope.scope_contract.blast_radius_description.contains("Read-Only"));
    }

    #[test]
    fn test_extract_mission_title_strips_socratic_envelope_and_comments() {
        let envelope = SocraticContextEnvelope::compile(
            "alpha",
            "Alpha",
            "commander",
            "Security Audit",
            None,
            None,
            None,
            false,
        );
        let injected = envelope.inject_into_prompt("### 🛡️ MISSION OBJECTIVE: Harden auth routes\nDEPARTMENT: Security");
        assert_eq!(extract_mission_title(&injected, 80), "Harden auth routes");

        // Unclosed comment and truncated boilerplate fall back cleanly
        assert_eq!(
            extract_mission_title("<!-- SOCRATIC_GATE_ENVELOPE: P...", 80),
            "Untitled Sovereign Mission"
        );
        assert_eq!(
            extract_mission_title("<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED -->\n### 🛡️...", 80),
            "Untitled Sovereign Mission"
        );

        // Truncates cleanly only when exceeding max_chars
        assert_eq!(extract_mission_title("Short title", 50), "Short title");
        assert_eq!(
            extract_mission_title("A very long mission title that should be truncated cleanly", 20),
            "A very long mission..."
        );

        // Adversarial repeated comment input runs in linear time
        let flood = "<!--".repeat(10_000);
        assert_eq!(extract_mission_title(&flood, 80), "Untitled Sovereign Mission");
    }
}

// Metadata: [socratic]
