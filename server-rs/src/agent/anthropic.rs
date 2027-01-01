//! @docs ARCHITECTURE:Agent
//!
//! ### AI Assist Note
//! **Anthropic Claude 3.5 Bridge**: Implements the `LlmProvider` trait for
//! Anthropic's Messages API. Optimized for **Complex Tool Orchestration**:
//! maps the engine's generic `ToolCall` protocol to Anthropic's `tool_use`
//! blocks. Features **Structured Context Padding**: automatically separates
//! the system prompt into the dedicated top-level `system` field required
//! by Claude 3.5 Sonnet (LLM-03).
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[anthropic]` in tracing logs.
//! - **Failure Path**: API version mismatches (requires `anthropic-version` header),
//!   400 Bad Request on `input_schema` validation, or tool call duplication.
//! - **Trace Scope**: `server-rs::agent::anthropic`

use crate::agent::types::{ChatMessage, ModelConfig, TokenUsage, ToolCall, ToolDefinition};
use crate::agent::provider_trait::LlmProvider;
use crate::error::AppError;
use async_trait::async_trait;
use reqwest::{header, Client};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub(crate) struct AnthropicCacheControl {
    r#type: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct AnthropicMessage {
    role: String,
    content: Vec<AnthropicContentBlock>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum AnthropicContentBlock {
    Text {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cache_control: Option<AnthropicCacheControl>,
    },
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cache_control: Option<AnthropicCacheControl>,
    },
}

#[derive(Debug, Serialize)]
struct AnthropicSystemBlock {
    r#type: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_control: Option<AnthropicCacheControl>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
#[allow(dead_code)]
enum AnthropicSystemPrompt {
    Text(String),
    Structured(Vec<AnthropicSystemBlock>),
}

#[derive(Debug, Serialize)]
struct AnthropicTool {
    name: String,
    description: String,
    input_schema: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct AnthropicRequest {
    model: String,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<AnthropicSystemPrompt>,
    messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<AnthropicTool>>,
}

#[derive(Debug, Deserialize)]
struct AnthropicResponseContentBlock {
    #[serde(rename = "type")]
    block_type: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    _id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    input: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct AnthropicUsage {
    input_tokens: u32,
    output_tokens: u32,
}

#[derive(Debug, Deserialize)]
struct AnthropicResponse {
    content: Vec<AnthropicResponseContentBlock>,
    usage: AnthropicUsage,
}

pub struct AnthropicProvider {
    client: Client,
    config: ModelConfig,
    api_key: String,
}

impl AnthropicProvider {
    pub fn new(client: Client, api_key: String, config: ModelConfig) -> Self {
        Self {
            client,
            config,
            api_key,
        }
    }

    /// Converts engine `ChatMessage` history into Anthropic Messages API turns:
    /// - Only emits `tool_result` blocks when `tool_call_id` matches an active `tool_use`
    ///   in the immediately preceding assistant message; unpaired/legacy `"legacy"` observations
    ///   are serialized as plain `user` text blocks so turn 2+ never HTTP-400s.
    /// - Coalesces consecutive same-role messages to satisfy Anthropic's strict alternating-role schema.
    pub(crate) fn format_anthropic_messages(messages: &[ChatMessage]) -> Vec<AnthropicMessage> {
        let mut anthropic_messages: Vec<AnthropicMessage> = Vec::new();
        let mut pending_tool_use_ids: std::collections::HashSet<String> =
            std::collections::HashSet::new();

        let push_blocks = |out: &mut Vec<AnthropicMessage>,
                           role: &str,
                           blocks: Vec<AnthropicContentBlock>| {
            if blocks.is_empty() {
                return;
            }
            if let Some(last) = out.last_mut() {
                if last.role == role {
                    last.content.extend(blocks);
                    return;
                }
            }
            out.push(AnthropicMessage {
                role: role.to_string(),
                content: blocks,
            });
        };

        let flush_pending_tool_results = |out: &mut Vec<AnthropicMessage>,
                                          pending: &mut std::collections::HashSet<String>| {
            if pending.is_empty() {
                return;
            }
            let mut sorted_ids: Vec<String> = pending.drain().collect();
            sorted_ids.sort();
            let missing_results: Vec<AnthropicContentBlock> = sorted_ids
                .into_iter()
                .map(|id| AnthropicContentBlock::ToolResult {
                    tool_use_id: id,
                    content: "(No tool result recorded)".to_string(),
                    cache_control: None,
                })
                .collect();
            push_blocks(out, "user", missing_results);
        };

        for msg in messages {
            match msg {
                ChatMessage::System { .. } => {
                    // System messages are handled in request.system
                }
                ChatMessage::User { content, cache_control } => {
                    flush_pending_tool_results(&mut anthropic_messages, &mut pending_tool_use_ids);
                    push_blocks(
                        &mut anthropic_messages,
                        "user",
                        vec![AnthropicContentBlock::Text {
                            text: content.clone(),
                            cache_control: if *cache_control {
                                Some(AnthropicCacheControl {
                                    r#type: "ephemeral".to_string(),
                                })
                            } else {
                                None
                            },
                        }],
                    );
                }
                ChatMessage::Assistant { content, tool_calls } => {
                    flush_pending_tool_results(&mut anthropic_messages, &mut pending_tool_use_ids);
                    let mut blocks = Vec::new();
                    if !content.is_empty() {
                        blocks.push(AnthropicContentBlock::Text {
                            text: content.clone(),
                            cache_control: None,
                        });
                    }
                    if let Some(tcs) = tool_calls {
                        for (idx, tc) in tcs.iter().enumerate() {
                            let id = format!("call_{}", idx);
                            pending_tool_use_ids.insert(id.clone());
                            blocks.push(AnthropicContentBlock::ToolUse {
                                id,
                                name: tc.name.clone(),
                                input: tc.args.clone(),
                            });
                        }
                    }
                    if blocks.is_empty() {
                        blocks.push(AnthropicContentBlock::Text {
                            text: "Acknowledged.".to_string(),
                            cache_control: None,
                        });
                    }
                    push_blocks(&mut anthropic_messages, "assistant", blocks);
                }
                ChatMessage::Tool { tool_call_id, name, content } => {
                    let is_paired = !tool_call_id.trim().is_empty()
                        && tool_call_id != "legacy"
                        && pending_tool_use_ids.remove(tool_call_id);
                    let block = if is_paired {
                        AnthropicContentBlock::ToolResult {
                            tool_use_id: tool_call_id.clone(),
                            content: content.clone(),
                            cache_control: None,
                        }
                    } else {
                        let obs_text = if name == "observation"
                            || name.is_empty()
                            || (content.starts_with("Tool ") && content.contains(" Result: "))
                        {
                            format!("OBSERVATION: {}", content)
                        } else {
                            format!("OBSERVATION: Tool {} Result: {}", name, content)
                        };
                        AnthropicContentBlock::Text {
                            text: obs_text,
                            cache_control: None,
                        }
                    };
                    push_blocks(&mut anthropic_messages, "user", vec![block]);
                }
            }
        }

        // Anthropic requires conversations to start with a `user` message and every `tool_use`
        // block in an assistant message to be matched by a `tool_result` in the next user message.
        if !pending_tool_use_ids.is_empty() {
            let mut missing_results = Vec::new();
            let mut sorted_ids: Vec<String> = pending_tool_use_ids.into_iter().collect();
            sorted_ids.sort();
            for id in sorted_ids {
                missing_results.push(AnthropicContentBlock::ToolResult {
                    tool_use_id: id,
                    content: "(No tool result recorded)".to_string(),
                    cache_control: None,
                });
            }
            push_blocks(&mut anthropic_messages, "user", missing_results);
        }

        if anthropic_messages.first().is_some_and(|m| m.role != "user") {
            anthropic_messages.insert(
                0,
                AnthropicMessage {
                    role: "user".to_string(),
                    content: vec![AnthropicContentBlock::Text {
                        text: "Proceed with the assigned task.".to_string(),
                        cache_control: None,
                    }],
                },
            );
        }

        anthropic_messages
    }

    pub async fn generate_messages(
        &self,
        system_prompt: &str,
        messages: &[ChatMessage],
        tools: Option<Vec<ToolDefinition>>,
    ) -> Result<(String, Vec<ToolCall>, Option<TokenUsage>), AppError> {
        let url = self.config.base_url.as_deref().unwrap_or("https://api.anthropic.com/v1/messages");

        // Map generic tools to Anthropic input_schema
        let anthropic_tools = tools.as_ref().map(|ts| {
            ts.iter()
                .flat_map(|t| {
                    t.function_declarations.iter().map(|f| AnthropicTool {
                        name: f.name.clone(),
                        description: f.description.clone(),
                        input_schema: f.parameters.clone(),
                    })
                })
                .collect::<Vec<AnthropicTool>>()
        });

        let anthropic_messages = Self::format_anthropic_messages(messages);

        // Add prompt caching breakpoint on the system prompt for cost and latency optimization
        let system = if system_prompt.trim().is_empty() {
            None
        } else {
            Some(AnthropicSystemPrompt::Structured(vec![AnthropicSystemBlock {
                r#type: "text".to_string(),
                text: system_prompt.to_string(),
                cache_control: Some(AnthropicCacheControl {
                    r#type: "ephemeral".to_string(),
                }),
            }]))
        };

        let request_body = AnthropicRequest {
            model: self.config.model_id.clone(),
            max_tokens: self.config.max_tokens.unwrap_or(4096),
            system,
            messages: anthropic_messages,
            temperature: self.config.temperature,
            tools: if anthropic_tools.as_ref().is_none_or(|t| t.is_empty()) { None } else { anthropic_tools },
        };

        let res = self.client.post(url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header(header::CONTENT_TYPE, "application/json")
            .json(&request_body)
            .send()
            .await?;

        if !res.status().is_success() {
            let status = res.status();
            let error_text = res.text().await?;
            
            match status.as_u16() {
                429 => return Err(AppError::RateLimit(error_text)),
                400 => return Err(AppError::BadRequest(error_text)),
                401 | 403 => return Err(AppError::Unauthorized(error_text)),
                _ => return Err(AppError::InfrastructureError {
                    provider_id: "anthropic".to_string(),
                    detail: error_text,
                    help_link: None,
                }),
            }
        }

        let parsed: AnthropicResponse = res.json().await.map_err(|e| AppError::InternalServerError(e.to_string()))?;

        let mut output_text = String::new();
        let mut function_calls = Vec::new();

        for block in parsed.content {
            match block.block_type.as_str() {
                "text" => {
                    if let Some(t) = block.text {
                        output_text.push_str(&t);
                    }
                }
                "tool_use" => {
                    if let (Some(name), Some(args)) = (block.name, block.input) {
                        function_calls.push(ToolCall { name, args });
                    }
                }
                _ => {}
            }
        }

        let token_usage = Some(TokenUsage {
            input_tokens: parsed.usage.input_tokens,
            output_tokens: parsed.usage.output_tokens,
            total_tokens: parsed.usage.input_tokens + parsed.usage.output_tokens,
        });

        Ok((output_text, function_calls, token_usage))
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    async fn generate(
        &self,
        system_prompt: &str,
        user_message: &str,
        tools: Option<Vec<ToolDefinition>>,
    ) -> Result<(String, Vec<ToolCall>, Option<TokenUsage>), AppError> {
        self.generate_messages(system_prompt, &[ChatMessage::user(user_message)], tools).await
    }

    async fn generate_messages(
        &self,
        system_prompt: &str,
        messages: &[ChatMessage],
        tools: Option<Vec<ToolDefinition>>,
    ) -> Result<(String, Vec<ToolCall>, Option<TokenUsage>), AppError> {
        self.generate_messages(system_prompt, messages, tools).await
    }

    async fn embed(&self, _text: &str) -> Result<Vec<f32>, AppError> {
        Err(AppError::NotImplemented("Anthropic does not support native embeddings at this time.".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legacy_tool_observation_serialized_as_user_text_never_orphaned_tool_result() {
        let messages = vec![
            ChatMessage::user("Audit README.md"),
            ChatMessage::assistant("ASSISTANT: Invoking tool 'read_file'"),
            ChatMessage::tool("legacy", "read_file", "# README content"),
            ChatMessage::user("Now summarize"),
        ];

        let formatted = AnthropicProvider::format_anthropic_messages(&messages);
        // Must strictly alternate: user -> assistant -> user (coalesced observation + follow-up)
        assert_eq!(formatted.len(), 3);
        assert_eq!(formatted[0].role, "user");
        assert_eq!(formatted[1].role, "assistant");
        assert_eq!(formatted[2].role, "user");
        assert_eq!(formatted[2].content.len(), 2);
        match &formatted[2].content[0] {
            AnthropicContentBlock::Text { text, .. } => {
                assert!(text.contains("OBSERVATION: Tool read_file Result: # README content"));
            }
            other => panic!("Expected Text block for legacy observation, got {:?}", other),
        }
    }

    #[test]
    fn test_paired_tool_use_and_tool_result_preserves_native_blocks() {
        let messages = vec![
            ChatMessage::user("Read file"),
            ChatMessage::Assistant {
                content: String::new(),
                tool_calls: Some(vec![ToolCall {
                    name: "read_file".to_string(),
                    args: serde_json::json!({"filename": "README.md"}),
                }]),
            },
            ChatMessage::tool("call_0", "read_file", "ok"),
        ];

        let formatted = AnthropicProvider::format_anthropic_messages(&messages);
        assert_eq!(formatted.len(), 3);
        assert!(matches!(
            &formatted[1].content[0],
            AnthropicContentBlock::ToolUse { id, name, .. } if id == "call_0" && name == "read_file"
        ));
        assert!(matches!(
            &formatted[2].content[0],
            AnthropicContentBlock::ToolResult { tool_use_id, content, .. } if tool_use_id == "call_0" && content == "ok"
        ));
    }
}





// Metadata: [anthropic]
