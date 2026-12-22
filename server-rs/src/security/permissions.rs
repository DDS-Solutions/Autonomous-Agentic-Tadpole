//! Sovereign Permission System - Granular Tool Authorization & Policy-as-Code
//!
//! Provides a strict authorization layer ensuring the user retains final
//! control over destructive, sensitive, or high-cost tool executions.
//!
//! @docs ARCHITECTURE:SecurityModel
//!
//! ### AI Assist Note
//! **Sovereign Permission System**: Orchestrates the granular
//! **Tool Authorization** layer for the Tadpole OS engine. Evaluates
//! prioritized declarative `policy_rules` (path globs, cost thresholds,
//! dual-control requirements) layered over `permission_policies` and
//! fail-closed `Prompt` defaults (PERM-01).
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[permissions]` in tracing logs.
//! - **Failure Path**: Permission denial for unrecognized tools,
//!   UI-blocking during waiting-for-approval states, or
//!   misconfiguration of the internal tool whitelist.
//! - **Trace Scope**: `server-rs::security::permissions`

use serde::{Deserialize, Serialize};
use sqlx::Row;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Copy)]
pub enum PermissionMode {
    /// Tool is always allowed (e.g., read-only safe commands).
    Allow,
    /// Tool is always denied (e.g., restricted system access).
    Deny,
    /// Tool execution is paused until the user provides explicit approval.
    Prompt,
}

impl std::str::FromStr for PermissionMode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "allow" => Ok(PermissionMode::Allow),
            "deny" => Ok(PermissionMode::Deny),
            "prompt" | "dual_control" => Ok(PermissionMode::Prompt),
            _ => Err(anyhow::anyhow!("Invalid permission mode: {}", s)),
        }
    }
}

impl std::fmt::Display for PermissionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PermissionMode::Allow => write!(f, "Allow"),
            PermissionMode::Deny => write!(f, "Deny"),
            PermissionMode::Prompt => write!(f, "Prompt"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct PermissionDecision {
    pub mode: PermissionMode,
    pub reason: Option<String>,
}

/// Declarative Policy-as-Code rule stored in `policy_rules`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRuleRecord {
    pub id: String,
    pub priority: i64,
    pub tool_pattern: String,
    pub path_glob: Option<String>,
    pub agent_id: Option<String>,
    /// One of: `allow`, `prompt`, `dual_control`, `deny`.
    pub action: String,
    pub require_admin: bool,
    pub require_aletheia: bool,
    pub max_cost_usd: Option<f64>,
    pub enabled: bool,
    pub description: Option<String>,
    pub updated_at: Option<String>,
}

/// Input context for evaluating `PermissionPolicy::evaluate` (live or dry-run simulation).
#[derive(Debug, Clone, Default)]
pub struct PolicyEvalContext {
    pub tool_name: String,
    pub path: Option<String>,
    pub agent_id: Option<String>,
    pub estimated_cost_usd: Option<f64>,
    pub privacy_mode: bool,
}

/// Deterministic evaluation outcome from `PermissionPolicy::evaluate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyEvalResult {
    pub matched_rule_id: Option<String>,
    /// Effective action string (`allow`, `prompt`, `dual_control`, `deny`).
    pub effective_action: String,
    pub mode: PermissionMode,
    pub require_admin: bool,
    pub require_aletheia: bool,
    pub reason: String,
}

pub trait PermissionPrompter: Send + Sync {
    /// Prompts the user for a decision on a pending tool execution.
    /// This may be implemented via a Tauri modal or a CLI prompt.
    fn prompt_user(&self, tool_name: &str, arguments: &str) -> anyhow::Result<PermissionMode>;
}

/// Lexically normalizes a forward/backslash path by collapsing empty and `.` segments
/// and resolving interior `..` segments. Returns `None` if traversal escapes root.
pub fn normalize_lexical_path(raw: &str) -> Option<String> {
    let replaced = raw.trim().replace('\\', "/");
    let mut stack: Vec<&str> = Vec::new();
    for seg in replaced.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            stack.pop()?;
        } else {
            stack.push(seg);
        }
    }
    Some(stack.join("/"))
}

/// Canonical glob matcher supporting `*`, `**`, and `?` over lexically normalized paths/names.
/// Uses the existing `regex` dependency without introducing external crates.
pub fn glob_matches(pattern: &str, value: &str) -> bool {
    let pat_norm = pattern.trim().replace('\\', "/");
    let pat = pat_norm.trim_start_matches("./");
    if pat == "*" || pat == "**" {
        return true;
    }
    let Some(val) = normalize_lexical_path(value) else {
        return false;
    };
    let val = val.as_str();

    let mut regex_str = String::with_capacity(pat.len() * 2 + 4);
    regex_str.push('^');
    let chars: Vec<char> = pat.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '*' {
            if i + 1 < chars.len() && chars[i + 1] == '*' {
                if i + 2 < chars.len() && chars[i + 2] == '/' {
                    regex_str.push_str("(?:.*/)?");
                    i += 3;
                } else {
                    regex_str.push_str(".*");
                    i += 2;
                }
            } else {
                regex_str.push_str("[^/]*");
                i += 1;
            }
        } else if chars[i] == '?' {
            regex_str.push_str("[^/]");
            i += 1;
        } else {
            regex_str.push_str(&regex::escape(&chars[i].to_string()));
            i += 1;
        }
    }
    regex_str.push('$');

    regex::RegexBuilder::new(&regex_str)
        .case_insensitive(cfg!(windows))
        .build()
        .map(|re| re.is_match(val))
        .unwrap_or(false)
}

pub struct PermissionPolicy {
    pool: sqlx::SqlitePool,
    cache: dashmap::DashMap<String, PermissionMode>,
    rules_cache: parking_lot::RwLock<Vec<PolicyRuleRecord>>,
}

impl PermissionPolicy {
    pub fn new(pool: sqlx::SqlitePool) -> Self {
        Self {
            pool,
            cache: dashmap::DashMap::new(),
            rules_cache: parking_lot::RwLock::new(Vec::new()),
        }
    }

    /// Loads all `policy_rules` rows ordered by `priority ASC, id ASC`.
    pub async fn load_policy_rules(&self) -> anyhow::Result<Vec<PolicyRuleRecord>> {
        let rows = sqlx::query(
            "SELECT id, priority, tool_pattern, path_glob, agent_id, action, \
             require_admin, require_aletheia, max_cost_usd, enabled, description, updated_at \
             FROM policy_rules ORDER BY priority ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        let mut rules = Vec::with_capacity(rows.len());
        for row in rows {
            rules.push(PolicyRuleRecord {
                id: row.try_get("id")?,
                priority: row.try_get("priority")?,
                tool_pattern: row.try_get("tool_pattern")?,
                path_glob: row
                    .try_get::<Option<String>, _>("path_glob")?
                    .filter(|s| !s.trim().is_empty()),
                agent_id: row
                    .try_get::<Option<String>, _>("agent_id")?
                    .filter(|s| !s.trim().is_empty()),
                action: row.try_get("action")?,
                require_admin: row.try_get::<i64, _>("require_admin")? != 0,
                require_aletheia: row.try_get::<i64, _>("require_aletheia")? != 0,
                max_cost_usd: row.try_get("max_cost_usd")?,
                enabled: row.try_get::<i64, _>("enabled")? != 0,
                description: row.try_get("description")?,
                updated_at: row.try_get("updated_at")?,
            });
        }
        Ok(rules)
    }

    /// Reloads both `permission_policies` and `policy_rules` caches from SQLite.
    pub async fn refresh_cache(&self) -> anyhow::Result<()> {
        let rows: Vec<(String, Option<String>, String)> =
            sqlx::query_as("SELECT tool_name, agent_id, mode FROM permission_policies")
                .fetch_all(&self.pool)
                .await?;

        let mut new_entries = Vec::with_capacity(rows.len());
        for (name, agent_id, mode_str) in rows {
            if let Ok(mode) = mode_str.parse::<PermissionMode>() {
                let normalized_agent = agent_id
                    .map(|id| id.trim().to_string())
                    .filter(|id| !id.is_empty());
                let key = normalized_agent
                    .map(|id| format!("{}:{}", id, name))
                    .unwrap_or(name);
                new_entries.push((key, mode));
            }
        }

        let new_keys: std::collections::HashSet<String> =
            new_entries.iter().map(|(k, _)| k.clone()).collect();
        self.cache.retain(|k, _| new_keys.contains(k));
        for (k, v) in new_entries {
            self.cache.insert(k, v);
        }

        // Refresh policy_rules cache (graceful fallback if table not yet migrated in mock tests)
        if let Ok(rules) = self.load_policy_rules().await {
            *self.rules_cache.write() = rules;
        }

        tracing::info!(
            "✅ [Security] Permission cache refreshed ({} tool policies, {} policy rules).",
            self.cache.len(),
            self.rules_cache.read().len()
        );
        Ok(())
    }

    /// Evaluates declarative policy rules, privacy mode, and tool permissions deterministically.
    /// Safe for both live enforcement and zero-side-effect dry-run simulation.
    pub async fn evaluate(&self, ctx: &PolicyEvalContext) -> PolicyEvalResult {
        let tool = ctx.tool_name.trim();
        let agent = ctx.agent_id.as_deref().unwrap_or("").trim();

        // 1. Privacy Mode hard-deny for outbound network tools
        if ctx.privacy_mode
            && matches!(
                tool,
                "fetch_url" | "web_search" | "http_request" | "curl_request"
            )
        {
            return PolicyEvalResult {
                matched_rule_id: Some("builtin-privacy-mode".to_string()),
                effective_action: "deny".to_string(),
                mode: PermissionMode::Deny,
                require_admin: false,
                require_aletheia: false,
                reason: format!("Privacy Mode prohibits outbound network tool '{}'", tool),
            };
        }

        // 2. Evaluate enabled declarative policy_rules in ascending priority order
        let mut rules_snapshot = self.rules_cache.read().clone();
        if rules_snapshot.is_empty() {
            if let Ok(loaded) = self.load_policy_rules().await {
                if !loaded.is_empty() {
                    *self.rules_cache.write() = loaded.clone();
                    rules_snapshot = loaded;
                }
            }
        }

        for rule in rules_snapshot.into_iter().filter(|r| r.enabled) {
            if !glob_matches(&rule.tool_pattern, tool) {
                continue;
            }
            if let Some(ref req_agent) = rule.agent_id {
                if agent.is_empty() || !glob_matches(req_agent, agent) {
                    continue;
                }
            }
            if let Some(ref path_glob) = rule.path_glob {
                let Some(ref target_path) = ctx.path else {
                    continue;
                };
                if !glob_matches(path_glob, target_path) {
                    continue;
                }
            }
            if let Some(threshold) = rule.max_cost_usd {
                let est = ctx.estimated_cost_usd.unwrap_or(0.0);
                if est < threshold {
                    continue;
                }
            }

            let action = rule.action.to_lowercase();
            let mode = match action.as_str() {
                "allow" => PermissionMode::Allow,
                "deny" => PermissionMode::Deny,
                _ => PermissionMode::Prompt,
            };
            let is_dual = action == "dual_control" || rule.require_admin;
            let reason = rule.description.clone().unwrap_or_else(|| {
                format!(
                    "Matched policy rule '{}' (action: {}, priority: {})",
                    rule.id, action, rule.priority
                )
            });

            return PolicyEvalResult {
                matched_rule_id: Some(rule.id),
                effective_action: action,
                mode,
                require_admin: is_dual,
                require_aletheia: rule.require_aletheia || is_dual,
                reason,
            };
        }

        // 3. Fall back to legacy permission_policies table -> fail-closed Prompt
        let mode = self.get_mode(tool, agent).await;
        let action = match mode {
            PermissionMode::Allow => "allow",
            PermissionMode::Deny => "deny",
            PermissionMode::Prompt => "prompt",
        };
        PolicyEvalResult {
            matched_rule_id: None,
            effective_action: action.to_string(),
            mode,
            require_admin: false,
            require_aletheia: false,
            reason: format!(
                "Resolved via tool permission policy for '{}' (mode: {})",
                tool, action
            ),
        }
    }

    /// Determines the permission mode for a tool, considering agent-specific overrides.
    /// Checks the cache first, falling back to database query if missing.
    #[tracing::instrument(skip(self), fields(tool = tool_name, agent = agent_id), name = "security::get_permission_mode")]
    pub async fn get_mode(&self, tool_name: &str, agent_id: &str) -> PermissionMode {
        // 1. Try Cache (Agent-Specific)
        if !agent_id.is_empty() {
            let cache_key = format!("{}:{}", agent_id, tool_name);
            if let Some(mode) = self.cache.get(&cache_key) {
                return *mode;
            }
        }

        // 2. Try Cache (Global)
        if let Some(mode) = self.cache.get(tool_name) {
            return *mode;
        }

        // 3. Try DB (Agent-Specific)
        if !agent_id.is_empty() {
            let cache_key = format!("{}:{}", agent_id, tool_name);
            let res: Result<(String,), sqlx::Error> = sqlx::query_as(
                "SELECT mode FROM permission_policies WHERE tool_name = ? AND agent_id = ?",
            )
            .bind(tool_name)
            .bind(agent_id)
            .fetch_one(&self.pool)
            .await;

            if let Ok((mode_str,)) = res {
                if let Ok(mode) = mode_str.parse::<PermissionMode>() {
                    self.cache.insert(cache_key, mode);
                    return mode;
                }
            }
        }

        // 4. Try DB (Global: agent_id IS NULL or empty sentinel)
        let res: Result<(String,), sqlx::Error> = sqlx::query_as(
            "SELECT mode FROM permission_policies WHERE tool_name = ? AND (agent_id IS NULL OR agent_id = '') ORDER BY id DESC LIMIT 1",
        )
        .bind(tool_name)
        .fetch_one(&self.pool)
        .await;

        if let Ok((mode_str,)) = res {
            if let Ok(mode) = mode_str.parse::<PermissionMode>() {
                self.cache.insert(tool_name.to_string(), mode);
                return mode;
            }
        }

        // 5. Default fallback for safety (fail-closed)
        PermissionMode::Prompt
    }

    /// Returns true if an explicit rule exists in the in-memory `permission_policies` cache
    /// for either `(agent_id, tool_name)` or global `tool_name`.
    pub fn has_explicit_policy(&self, tool_name: &str, agent_id: &str) -> bool {
        if !agent_id.is_empty() {
            let cache_key = format!("{}:{}", agent_id, tool_name);
            if self.cache.contains_key(&cache_key) {
                return true;
            }
        }
        self.cache.contains_key(tool_name)
    }

    /// Sets a global tool permission mode in both the in-memory cache and SQLite.
    #[allow(dead_code)]
    pub async fn set_mode(&self, tool_name: &str, mode: PermissionMode) {
        self.cache.insert(tool_name.to_string(), mode);
        let mode_str = match mode {
            PermissionMode::Allow => "allow",
            PermissionMode::Deny => "deny",
            PermissionMode::Prompt => "prompt",
        };
        let _ = sqlx::query(
            "DELETE FROM permission_policies WHERE tool_name = ? AND (agent_id IS NULL OR agent_id = '')",
        )
        .bind(tool_name)
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "INSERT INTO permission_policies (tool_name, agent_id, mode, updated_at) VALUES (?, NULL, ?, CURRENT_TIMESTAMP)",
        )
        .bind(tool_name)
        .bind(mode_str)
        .execute(&self.pool)
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glob_matches_paths_and_wildcards() {
        assert!(glob_matches("*", "write_file"));
        assert!(glob_matches("server-rs/src/security/**", "server-rs/src/security/permissions.rs"));
        assert!(glob_matches("server-rs/src/security/**", "server-rs\\src\\security\\nested\\file.rs"));
        assert!(glob_matches("server-rs/src/middleware/auth.rs", "./server-rs/src/middleware/auth.rs"));
        assert!(glob_matches("server-rs/src/middleware/auth.rs", "server-rs/src/routes/../middleware/auth.rs"));
        assert!(glob_matches("server-rs/src/middleware/auth.rs", "server-rs/src/middleware/./auth.rs"));
        assert!(glob_matches("server-rs/src/security/**", "server-rs/src//security/permissions.rs"));
        assert!(!glob_matches("server-rs/src/security/**", "src/pages/Settings.tsx"));
        assert!(glob_matches("write_*", "write_file"));
        assert!(!glob_matches("write_*", "read_file"));
    }
}

// Metadata: [permissions]
