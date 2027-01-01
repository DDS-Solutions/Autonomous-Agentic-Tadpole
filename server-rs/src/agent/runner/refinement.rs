//! @docs ARCHITECTURE:Evolution
//!
//! ### AI Assist Note
//! **Autonomous Refinement**: Analyzes tool execution failures and provides
//! proactive "Refinement Hints" to agents. Enables the self-healing swarm
//! by suggesting 'refactor_synthesized_skill' when dynamic tools break.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[refinement]` in tracing logs.
//! - **Trace Scope**: `server-rs::agent::runner::refinement`

use super::{AgentRunner, RunContext};
use crate::agent::types::ToolCall;

impl AgentRunner {
    /// Analyzes a tool execution result and appends evolution hints if failures are detected.
    pub(crate) fn handle_tool_failure_refinement(
        &self,
        _ctx: &RunContext,
        fc: &ToolCall,
        output_text: &mut String,
    ) {
        let is_error = output_text.contains("[TOOL_ERROR]")
            || output_text.contains("(TOOL FAILURE:")
            || output_text.contains("FAILED:")
            || output_text.contains("Exception:")
            || output_text.contains("SyntaxError:")
            || output_text.contains("Error:")
            || output_text.contains("ERROR:")
            || output_text.contains("Command failed with exit code");

        if !is_error {
            return;
        }

        // Check if it's a synthesized skill
        let snapshot = self.state.registry.skills.snapshot();
        let is_synthesized = snapshot.skills.get(&fc.name)
            .map(|s| s.category == "ai" || s.category == "agent_generated")
            .unwrap_or(false);

        if is_synthesized {
            let hint = format!(
                "\n\n🧬 [Evolution Hint]: The autonomously synthesized skill '{}' failed. \
                You can use 'refactor_synthesized_skill' to fix the Python logic or update the schema. \
                Use 'read_codebase_file' on 'execution/agent_generated/skills/{}.py' to debug the source.",
                fc.name, fc.name.to_lowercase().replace(' ', "_")
            );
            output_text.push_str(&hint);
            tracing::info!("🧬 [Evolution] Injected refinement hint for synthesized skill: {}", fc.name);
        } else if fc.name == "spawn_subagent" {
             let hint = "\n\n💡 [Swarm Hint]: If recruitment failed, ensure the agent ID exists or try a more general role (e.g., 'researcher', 'coder').";
             output_text.push_str(hint);
        }

        let lower = output_text.to_lowercase();
        let is_not_found = lower.contains("not found") || lower.contains("notfound");
        let is_permission_denied = lower.contains("forbidden") 
            || lower.contains("permission denied") 
            || lower.contains("unauthorized")
            || lower.contains("access denied");

        let retryable = !is_not_found && !is_permission_denied;

        // 🛡️ [Structured Tool Error Feedback] Two-tier actionable recovery for grounded single-refine passes
        if !output_text.contains("[STRUCTURED_ERROR_FEEDBACK]") {
            let suggested = if is_not_found {
                "Target resource was not found; verify path or identifier with discovery tools rather than retrying identically"
            } else if is_permission_denied {
                "Operation blocked by permissions or security policy; verify authority or request approval"
            } else if fc.name.contains("file") || fc.name.contains("read") {
                "Verify file path existence or inspect directory contents with list_files"
            } else if fc.name.contains("command") || fc.name.contains("exec") {
                "Check command syntax and arguments before retrying"
            } else {
                "Inspect tool parameters and retry once with corrected arguments"
            };
            let feedback = format!(
                "\n\n[STRUCTURED_ERROR_FEEDBACK]: {{\"retryable\": {}, \"suggested_action\": \"{}\"}}",
                retryable,
                suggested
            );
            output_text.push_str(&feedback);
        }
    }
}





#[cfg(test)]
mod tests {
    use crate::state::AppState;
    use crate::agent::runner::{AgentRunner, RunContext};
    use crate::agent::types::ToolCall;
    use crate::agent::script_skills::SkillDefinition;
    use std::sync::Arc;

    #[tokio::test]
    async fn test_refinement_no_error() {
        let state = Arc::new(AppState::new_minimal_mock().await);
        let runner = AgentRunner::new(state.clone());
        let ctx = RunContext::default();
        let fc = ToolCall {
            name: "test_tool".to_string(),
            args: serde_json::json!({}),
        };
        let mut output = "Everything is fine".to_string();
        
        runner.handle_tool_failure_refinement(&ctx, &fc, &mut output);
        assert_eq!(output, "Everything is fine");
    }

    #[tokio::test]
    async fn test_refinement_spawn_subagent_hint() {
        let state = Arc::new(AppState::new_minimal_mock().await);
        let runner = AgentRunner::new(state.clone());
        let ctx = RunContext::default();
        let fc = ToolCall {
            name: "spawn_subagent".to_string(),
            args: serde_json::json!({}),
        };
        let mut output = "Error: recruitment failed".to_string();
        
        runner.handle_tool_failure_refinement(&ctx, &fc, &mut output);
        assert!(output.contains("💡 [Swarm Hint]"));
    }

    #[tokio::test]
    async fn test_refinement_synthesized_skill_hint() {
        let state = Arc::new(AppState::new_minimal_mock().await);
        let runner = AgentRunner::new(state.clone());
        let ctx = RunContext::default();
        
        // Register a synthesized skill
        let skill = SkillDefinition {
            id: None,
            name: "my_dynamic_skill".to_string(),
            description: "A synthesized skill".to_string(),
            execution_command: "python skill.py".to_string(),
            schema: serde_json::json!({}),
            oversight_required: false,
            doc_url: None,
            tags: None,
            full_instructions: None,
            negative_constraints: None,
            verification_script: None,
            category: "agent_generated".to_string(),
        };
        // In minimal mock, we can just insert into the current state if we are testing logic
        // But for consistency with the new architecture, we should use save_agent_skill or similar
        // For unit tests, we'll just use the atomic registry's save_agent_skill which is now available.
        state.registry.skills.save_agent_skill(skill.clone()).await.unwrap();

        let fc = ToolCall {
            name: "my_dynamic_skill".to_string(),
            args: serde_json::json!({}),
        };
        let mut output = "SyntaxError: invalid syntax".to_string();
        
        runner.handle_tool_failure_refinement(&ctx, &fc, &mut output);
        assert!(output.contains("🧬 [Evolution Hint]"));
        assert!(output.contains("refactor_synthesized_skill"));
        assert!(output.contains("read_codebase_file"));
    }

    #[tokio::test]
    async fn test_refinement_recognizes_pipeline_tool_failure_and_suggests_list_files() {
        let state = Arc::new(AppState::new_minimal_mock().await);
        let runner = AgentRunner::new(state);
        let ctx = RunContext::default();
        let fc = ToolCall {
            name: "read_file".to_string(),
            args: serde_json::json!({"filename": "missing.rs"}),
        };
        let mut output = "(TOOL FAILURE: Invalid path | RECOVERY: Retry | REMEDIATION: check path)".to_string();

        runner.handle_tool_failure_refinement(&ctx, &fc, &mut output);
        assert!(output.contains("[STRUCTURED_ERROR_FEEDBACK]"));
        assert!(output.contains("list_files"));
        assert!(!output.contains("list_dir"));
    }
}

// Metadata: [refinement]
