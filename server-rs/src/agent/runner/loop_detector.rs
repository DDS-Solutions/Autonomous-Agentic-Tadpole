//! @docs ARCHITECTURE:Runner
//!
//! ### AI Context Alignment
//! - **Subsystem**: Sovereign Engine / Agent Runner / loop_detector
//!
//! ### ⚠️ Invariants & Non-Negotiables
//! - `[Structural]` Object keys deterministically sorted and JSON-escaped via `serde_json::to_string`; structurally distinct arguments yield distinct signatures.
//! - `[Structural]` Recursion capped at depth 32; overflow degrades to `"[DEPTH_EXCEEDED]"` marker without panic.
//! - `[Structural]` Sliding window holds last 16 signatures; periodicity detected for periods 1–4.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[loop_detector]` in system logs.
//! - **Local Errors**: none
//! - **Telemetry Targets**: none declared
//! - **Witness Tests**: `test_doom_loop_detector`, `test_normalize_json_depth_limit`, `test_normalize_json_special_chars`

use sha2::{Digest, Sha256};
use std::collections::VecDeque;

pub(crate) fn normalize_json(val: &serde_json::Value) -> String {
    normalize_json_inner(val, 0)
}

fn normalize_json_inner(val: &serde_json::Value, depth: usize) -> String {
    if depth > 32 {
        return "\"[DEPTH_EXCEEDED]\"".to_string();
    }
    match val {
        serde_json::Value::Object(map) => {
            let mut sorted_keys: Vec<_> = map.keys().collect();
            sorted_keys.sort();
            let mut parts = Vec::new();
            for key in sorted_keys {
                let normalized_val = normalize_json_inner(&map[key], depth + 1);
                let escaped_key =
                    serde_json::to_string(key).unwrap_or_else(|_| format!("\"{}\"", key));
                parts.push(format!("{}:{}", escaped_key, normalized_val));
            }
            format!("{{{}}}", parts.join(","))
        }
        serde_json::Value::Array(arr) => {
            let parts: Vec<_> = arr
                .iter()
                .map(|v| normalize_json_inner(v, depth + 1))
                .collect();
            format!("[{}]", parts.join(","))
        }
        _ => val.to_string(),
    }
}

/// Result of evaluating an agent's execution history for repetitive tool loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopCheckResult {
    /// Normal execution pattern, no repetition detected.
    Ok,
    /// Repetition warning (e.g. 2nd identical tool call with same arguments and output, or periodic cycle warning).
    /// Indicates the agent should receive a steering advisory to change approaches.
    Warning,
    /// Terminal loop threshold breached (e.g. 3rd identical call or periodic cycle).
    /// Agent execution must halt to prevent infinite resource drain.
    Terminal,
}

impl LoopCheckResult {
    #[allow(dead_code)]
    pub fn is_terminal(&self) -> bool {
        matches!(self, LoopCheckResult::Terminal)
    }

    pub fn is_warning(&self) -> bool {
        matches!(self, LoopCheckResult::Warning)
    }
}

/// Detects repetitive periodic tool execution loops (periods 1 to 4).
#[derive(Debug, Clone)]
pub struct DoomLoopDetector {
    signatures: VecDeque<String>,
}

impl Default for DoomLoopDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl DoomLoopDetector {
    pub fn new() -> Self {
        Self {
            signatures: VecDeque::new(),
        }
    }

    /// Clears all recorded signatures (used when operator explicitly resets loop detection).
    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.signatures.clear();
    }

    /// Clears recorded signatures for a specific `(agent_id, tool_name)` pair after
    /// operator HITL circuit-breaker approval so the approved call is not immediately aborted.
    pub fn clear_agent_tool(&mut self, agent_id: &str, tool_name: &str) {
        let prefix = format!("{}:{}:", agent_id, tool_name);
        self.signatures.retain(|sig| !sig.starts_with(&prefix));
    }

    /// Records a tool execution and checks whether a periodic repetition loop is occurring.
    pub fn check(
        &mut self,
        agent_id: &str,
        tool_name: &str,
        arguments: &str,
        output: &str,
    ) -> LoopCheckResult {
        let normalized_args = match serde_json::from_str::<serde_json::Value>(arguments) {
            Ok(val) => normalize_json(&val),
            Err(_) => arguments.trim().to_string(),
        };

        let mut hasher = Sha256::new();
        hasher.update(output.as_bytes());
        let output_hash = hex::encode(hasher.finalize());

        let sig = format!(
            "{}:{}:{}:{}",
            agent_id,
            tool_name,
            normalized_args,
            &output_hash[..16]
        );
        self.signatures.push_back(sig);

        if self.signatures.len() > 16 {
            self.signatures.pop_front();
        }

        self.evaluate_loop()
    }

    #[allow(dead_code)]
    pub fn has_loop(&self) -> bool {
        self.evaluate_loop().is_terminal()
    }

    fn evaluate_loop(&self) -> LoopCheckResult {
        let n = self.signatures.len();

        // 1. Check for Terminal loop:
        // Any period 1..=4 with 3 full repetitions (e.g. A->A->A, or A->B->A->B->A->B)
        for period in 1..=4 {
            let needed = period * 3;
            if n < needed {
                continue;
            }

            let start_idx = n - needed;
            let mut is_loop = true;
            for i in 0..needed {
                if self.signatures[start_idx + i] != self.signatures[start_idx + (i % period)] {
                    is_loop = false;
                    break;
                }
            }
            if is_loop {
                return LoopCheckResult::Terminal;
            }
        }

        // 2. Check for Warning loop:
        // Any period 1..=4 with 2 full repetitions (e.g. A->A, or A->B->A->B)
        for period in 1..=4 {
            let needed = period * 2;
            if n < needed {
                continue;
            }

            let start_idx = n - needed;
            let mut is_loop = true;
            for i in 0..needed {
                if self.signatures[start_idx + i] != self.signatures[start_idx + (i % period)] {
                    is_loop = false;
                    break;
                }
            }
            if is_loop {
                return LoopCheckResult::Warning;
            }
        }

        LoopCheckResult::Ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_doom_loop_detector() {
        let mut detector = DoomLoopDetector::new();
        let agent = "test-agent";

        // Period 1 loop: tool called 3 times with same args and same output
        assert_eq!(detector.check(agent, "toolA", "{}", "out1"), LoopCheckResult::Ok);
        assert_eq!(detector.check(agent, "toolA", "{}", "out1"), LoopCheckResult::Warning);
        assert_eq!(detector.check(agent, "toolA", "{}", "out1"), LoopCheckResult::Terminal);
        assert!(detector.has_loop());

        // Reset
        let mut detector2 = DoomLoopDetector::new();
        // Period 2 loop: toolA -> toolB -> toolA -> toolB
        assert_eq!(detector2.check(agent, "toolA", "{}", "outA"), LoopCheckResult::Ok);
        assert_eq!(detector2.check(agent, "toolB", "{}", "outB"), LoopCheckResult::Ok);
        assert_eq!(detector2.check(agent, "toolA", "{}", "outA"), LoopCheckResult::Ok);
        assert_eq!(detector2.check(agent, "toolB", "{}", "outB"), LoopCheckResult::Warning);
        assert_eq!(detector2.check(agent, "toolA", "{}", "outA"), LoopCheckResult::Warning);
        assert_eq!(detector2.check(agent, "toolB", "{}", "outB"), LoopCheckResult::Terminal);
        assert!(detector2.has_loop());
    }

    #[test]
    fn test_normalize_json_depth_limit() {
        let mut deep = serde_json::json!("leaf");
        for _ in 0..40 {
            deep = serde_json::json!({ "child": deep });
        }
        let normalized = normalize_json(&deep);
        assert!(normalized.contains("[DEPTH_EXCEEDED]"));
    }

    #[test]
    fn test_doom_loop_clear_agent_tool_allows_post_approval_progress() {
        let mut detector = DoomLoopDetector::new();
        assert_eq!(detector.check("agent-1", "read_file", "{}", "same"), LoopCheckResult::Ok);
        assert_eq!(detector.check("agent-1", "read_file", "{}", "same"), LoopCheckResult::Warning);

        // Operator approves at attempt 3 -> clear this tool's loop history
        detector.clear_agent_tool("agent-1", "read_file");
        assert_eq!(detector.check("agent-1", "read_file", "{}", "same"), LoopCheckResult::Ok);
    }

    #[test]
    fn test_normalize_json_special_chars() {
        let json = serde_json::json!({ "key with \"quotes\"": "value" });
        let normalized = normalize_json(&json);
        assert!(normalized.contains(r#""key with \"quotes\"""#));
    }
}
// Metadata: [loop_detector]
