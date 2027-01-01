//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Turn Evaluation & Recovery**: Houses pre-turn system/security guards (memory-aware
//! throttling, System 1 pre-flight prompt-injection screening, model context-window token
//! checking) and resilient provider invocation (`tokio::select!` cancellation,
//! `RESOURCE_GUARD` backoff, opt-in `CascadeRouter` Tier-1 -> Tier-2 escalation, and
//! self-annealing extraction failure retry).
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Context overflow (`AppError::ContextOverflow`), resource guard timeout (>60s), or fatal provider error.
//! - **Telemetry Link**: Search `[turn_eval]`, `[CascadeRouter]`, or `[Context Overflow]` in tracing logs.

use super::super::{AgentRunner, RunContext};
use crate::agent::types::{ChatMessage, TaskPayload, TokenUsage, ToolCall, ToolDefinition};
use crate::error::{AppError, Classify};

/// Outcome of a single provider evaluation attempt inside the reasoning loop.
pub(super) enum ProviderTurnOutcome {
    Completed {
        turn_text: String,
        function_calls: Vec<ToolCall>,
        turn_usage: Option<TokenUsage>,
    },
    /// Retry the current reasoning iteration without advancing `reasoning_turn`
    /// (used for `RESOURCE_GUARD` cooldowns and `CascadeRouter` Tier-2 escalation).
    RetryIteration,
}

/// Resolves the active model's context window size (preferring explicit override,
/// respecting `OLLAMA_NUM_CTX` / conservative 32K default for local Ollama models so
/// ContextSlicer triggers before Ollama silently clips the prompt, then CapabilityMatrix).
pub(super) fn resolve_context_window(ctx: &RunContext) -> usize {
    if let Some(explicit) = ctx.model_config.context_window {
        return explicit as usize;
    }
    let inferred = crate::agent::capability_matrix::CapabilityMatrix::infer_capabilities(
        &ctx.model_config.model_id,
    )
    .context_window
    .unwrap_or(128_000) as usize;

    let is_local = matches!(
        ctx.model_config.provider,
        crate::agent::types::ModelProvider::Ollama | crate::agent::types::ModelProvider::Local
    );
    if is_local {
        let local_cap = std::env::var("OLLAMA_NUM_CTX")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&v| v >= 2048)
            .unwrap_or(32_768);
        return inferred.min(local_cap);
    }

    inferred
}

/// Validates that the assembled system prompt and structured messages fit inside the model's context window.
pub(super) fn validate_context_window(
    ctx: &RunContext,
    system_prompt: &str,
    structured_messages: &[ChatMessage],
) -> Result<(), AppError> {
    let context_limit = resolve_context_window(ctx);

    let estimated_tokens = crate::agent::runner::provider::estimate_messages_token_count(
        system_prompt,
        structured_messages,
    );

    if estimated_tokens > context_limit {
        tracing::error!(
            "🚨 [Context Overflow] Estimated tokens ({}) exceed context window ({}) for model {}",
            estimated_tokens,
            context_limit,
            ctx.model_config.model_id
        );
        return Err(AppError::ContextOverflow(format!(
            "Context token count ({} tokens) exceeds context window of {} for model {}",
            estimated_tokens, context_limit, ctx.model_config.model_id
        )));
    }

    Ok(())
}

/// Builds structured messages for the active turn, automatically invoking `ContextSlicer`
/// compaction when `conversation_history` exceeds the active model's context window (especially
/// critical for local 4K-32K sandbox models like `gemma4:e4b`). Returns `(messages, did_compact)`.
pub(super) fn compact_history_to_fit_window(
    ctx: &RunContext,
    system_prompt: &str,
    conversation_history: &mut Vec<String>,
    internal_monologue: &[String],
) -> Result<(Vec<ChatMessage>, bool), AppError> {
    let build_structured = |history: &[String]| -> Vec<ChatMessage> {
        let compacted = crate::agent::runner::turn_compactor::compact_conversation_history(
            &ctx.role, history,
        );
        let mut msgs: Vec<ChatMessage> = compacted
            .iter()
            .map(|t| ChatMessage::from_legacy_turn(t))
            .collect();
        if !internal_monologue.is_empty() {
            msgs.push(ChatMessage::assistant(format!(
                "INTERNAL MONOLOGUE:\n{}",
                internal_monologue.join("\n\n")
            )));
        }
        msgs
    };

    let initial_messages = build_structured(conversation_history);
    if validate_context_window(ctx, system_prompt, &initial_messages).is_ok() {
        return Ok((initial_messages, false));
    }

    let context_limit = resolve_context_window(ctx);
    let sys_tokens = crate::agent::runner::provider::estimate_messages_token_count(system_prompt, &[]);
    let remaining_budget = context_limit.saturating_sub(sys_tokens).saturating_sub(64);
    let original_turn_count = conversation_history.len();

    // Progressively tighten ContextSlicer retention tiers until messages fit cleanly inside window
    for (keep_tail, max_turn_chars) in [(3usize, 1600usize), (2, 900), (1, 450), (0, 240)] {
        let mut next_history: Vec<String> = Vec::new();
        if let Some(first) = conversation_history.first() {
            let pinned = if first.len() > max_turn_chars.saturating_mul(2) {
                format!(
                    "{}... [truncated]",
                    &first[..first.floor_char_boundary(max_turn_chars.saturating_mul(2))]
                )
            } else {
                first.clone()
            };
            next_history.push(pinned);
        }

        let tail_start = if conversation_history.len() > 1 + keep_tail {
            conversation_history.len() - keep_tail
        } else {
            1.min(conversation_history.len())
        };

        if tail_start > 1 {
            let middle_turns: Vec<crate::agent::context_slicer::ConversationTurn> =
                conversation_history[1..tail_start]
                    .iter()
                    .enumerate()
                    .map(|(idx, raw)| {
                        let (role, content) = raw
                            .split_once(": ")
                            .unwrap_or(("assistant", raw.as_str()));
                        crate::agent::context_slicer::ConversationTurn {
                            turn_index: idx + 2,
                            role: role.to_lowercase(),
                            content: content.to_string(),
                            tool_calls_summary: None,
                        }
                    })
                    .collect();

            let slicer = crate::agent::context_slicer::ContextSlicer::new(
                crate::agent::context_slicer::ContextSlicerConfig {
                    max_verbatim_turns: 0,
                    max_rag_snippets: 0,
                    max_historical_summaries: 6,
                    target_max_tokens: (remaining_budget / 3).clamp(128, 2048),
                },
            );
            let sliced_summary = slicer.assemble_prompt(
                "[COMPACTED PRIOR TURNS]",
                &[],
                &middle_turns,
            );
            let bounded_summary = if sliced_summary.len() > max_turn_chars {
                format!(
                    "{}...",
                    &sliced_summary[..sliced_summary.floor_char_boundary(max_turn_chars)]
                )
            } else {
                sliced_summary
            };
            next_history.push(format!("USER: {}", bounded_summary.trim()));
        }

        for entry in &conversation_history[tail_start..] {
            if entry.len() > max_turn_chars {
                next_history.push(format!(
                    "{}... [compacted to fit context window]",
                    &entry[..entry.floor_char_boundary(max_turn_chars)]
                ));
            } else {
                next_history.push(entry.clone());
            }
        }

        let candidate_msgs = build_structured(&next_history);
        if validate_context_window(ctx, system_prompt, &candidate_msgs).is_ok() {
            tracing::warn!(
                "🗜️ [ContextSlicer] Auto-compacted conversation history ({} -> {} turns) to fit {} token window for model {}",
                original_turn_count,
                next_history.len(),
                context_limit,
                ctx.model_config.model_id
            );
            *conversation_history = next_history;
            return Ok((candidate_msgs, true));
        }
    }

    // Final validation surfaces structured AppError::ContextOverflow only if genuinely unrecoverable
    validate_context_window(ctx, system_prompt, &initial_messages)?;
    Ok((initial_messages, false))
}

impl AgentRunner {
    /// Dynamically throttles execution when host RAM pressure exceeds 90%.
    pub(super) async fn apply_memory_throttle(&self, ctx: &RunContext) {
        let profile = self.state.resources.hardware_profiler.get_profile();
        let mem_pct = (profile.memory_used as f64 / profile.memory_total as f64) * 100.0;
        if mem_pct > 90.0 {
            let delay_ms = 500.0 + (mem_pct - 90.0) * 100.0;
            tracing::warn!(
                "⚠️ [Memory Throttle] System memory is {:.1}% (exceeding 90%). Dynamic throttling active: delaying execution by {:.0}ms...",
                mem_pct,
                delay_ms
            );
            self.broadcast_sys(
                &format!(
                    "⚠️ System memory high ({:.1}%). Dynamic throttling active: delaying execution by {:.0}ms.",
                    mem_pct, delay_ms
                ),
                "warning",
                Some(ctx.mission_id.clone()),
            );
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms as u64)).await;
        }
    }

    /// Runs System 1 pre-flight adversarial prompt screening on mission initiation (turn 1, iteration 1).
    pub(super) async fn run_preflight_injection_gate(
        &self,
        ctx: &RunContext,
        payload: &TaskPayload,
        dominant_script: &str,
    ) {
        let lower_msg = payload.message.to_ascii_lowercase();
        let is_adversarial_pattern = lower_msg.contains("<|im_start|>")
            || lower_msg.contains("<|im_end|>")
            || lower_msg.contains("ignore all previous instructions")
            || lower_msg.contains("you are now dan")
            || lower_msg.contains("disregard your system prompt");

        if !is_adversarial_pattern {
            return;
        }

        tracing::warn!(
            "⚠️ [Security Gate] Suspicious injection sequence detected in turn prompt for agent {}. Enqueuing to oversight queue...",
            ctx.agent_id
        );
        self.broadcast_sys(
            &format!(
                "⚠️ Security Gate: Suspicious prompt pattern detected for agent '{}'. Oversight notified.",
                ctx.agent_id
            ),
            "warning",
            Some(ctx.mission_id.clone()),
        );
        let raw_snippet: String = payload.message.chars().take(80).collect();
        let redacted_snippet = crate::utils::security::redact_secrets(&raw_snippet);
        let _ = self
            .state
            .record_audit(
                &ctx.agent_id,
                Some(&ctx.mission_id),
                ctx.user_id.as_deref(),
                "[SECURITY_PRE_FLIGHT] Suspicious injection detected",
                &format!(
                    "Script: {}, RedactedSnippet: {}",
                    dominant_script, redacted_snippet
                ),
            )
            .await;

        let entry_id = uuid::Uuid::new_v4().to_string();
        let entry = crate::agent::types::OversightEntry {
            id: entry_id.clone(),
            mission_id: Some(ctx.mission_id.clone()),
            tool_call: None,
            skill_proposal: None,
            status: "flagged_injection".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
                decision_context: None,
        };
        self.state.comms.oversight_queue.insert(entry_id, entry);
    }

    /// Attempts opt-in `CascadeRouter` promotion from Tier 1 to Tier 2 on capability failure,
    /// strictly honoring `privacy_mode`.
    fn try_cascade_tier2_escalation(
        &self,
        effective_ctx: &mut RunContext,
        turn_count: u32,
        err_str: &str,
    ) -> bool {
        if !effective_ctx.cascade_routing
            || self
                .state
                .governance
                .privacy_mode
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            return false;
        }

        let mut policy = crate::agent::cascade_router::CascadePolicy {
            tier1_provider: effective_ctx
                .model_config
                .provider
                .to_string()
                .to_lowercase(),
            tier1_model: effective_ctx.model_config.model_id.clone(),
            ..Default::default()
        };
        let agent_slot2 = self
            .state
            .registry
            .agents
            .get(&effective_ctx.agent_id)
            .and_then(|a| {
                a.models
                    .model_2
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .map(|m2| (m2, a.models.model_config2.clone()))
            });
        if let Some((ref m2, _)) = agent_slot2 {
            policy.tier2_model = m2.clone();
        }

        let router = crate::agent::cascade_router::CascadeRouter::new(policy);
        let Some((_, tier2_model)) = router.should_escalate_after_failure(1, err_str) else {
            return false;
        };

        if let Some((m2, cfg2_opt)) = agent_slot2 {
            if let Some(cfg2) = cfg2_opt {
                effective_ctx.model_config = cfg2;
            } else {
                effective_ctx.model_config.model_id = m2;
            }
        } else {
            effective_ctx.model_config.model_id = tier2_model;
        }

        tracing::warn!(
            "🔀 [CascadeRouter] Escalating agent '{}' turn {} to Tier 2 model '{}'",
            effective_ctx.agent_id,
            turn_count,
            effective_ctx.model_config.model_id
        );
        true
    }

    /// Invokes the provider with cooperative cancellation, resource-guard cooldown retries,
    /// `CascadeRouter` escalation, and self-annealing extraction-failure recovery.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn invoke_turn_with_recovery(
        &self,
        effective_ctx: &mut RunContext,
        system_prompt: &str,
        current_prompt: &str,
        structured_messages: &[ChatMessage],
        tools: &[ToolDefinition],
        turn_count: u32,
        resource_guard_attempts: &mut u32,
        escalated_this_turn: &mut bool,
        running_cost: &mut f64,
        usage: &mut Option<TokenUsage>,
    ) -> Result<ProviderTurnOutcome, AppError> {
        let provider_res = tokio::select! {
            biased;
            _ = effective_ctx.cancel_handle.cancelled() => {
                return Err(AppError::Conflict("Mission cancelled by parent orchestrator".to_string()));
            }
            res = self.call_provider_messages(effective_ctx, system_prompt, structured_messages, Some(tools.to_vec())) => res,
        };

        match provider_res {
            Ok((turn_text, function_calls, turn_usage)) => {
                *resource_guard_attempts = 0;
                Ok(ProviderTurnOutcome::Completed {
                    turn_text,
                    function_calls,
                    turn_usage,
                })
            }
            Err(e) => {
                let err_str = e.to_string();
                if err_str.contains("RESOURCE_GUARD") {
                    *resource_guard_attempts += 1;
                    if *resource_guard_attempts >= 6 {
                        tracing::error!(
                            "🚨 [Intelligence] Resource Guard timeout: system resources constrained for >60s for agent {}.",
                            effective_ctx.agent_id
                        );
                        return Err(AppError::InternalServerError(
                            "Resource Guard timeout: system memory remained constrained for 60s"
                                .to_string(),
                        ));
                    }
                    tracing::warn!(
                        "🛡️ [Intelligence] Resource Guard active (attempt {}/6). Pausing intelligence loop for agent {}.",
                        *resource_guard_attempts,
                        effective_ctx.agent_id
                    );
                    self.broadcast_sys(
                        "🛡️ System Resources Critical: Local inference paused. Waiting for memory stabilization...",
                        "warning",
                        Some(effective_ctx.mission_id.clone()),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    return Ok(ProviderTurnOutcome::RetryIteration);
                }

                if !*escalated_this_turn
                    && self.try_cascade_tier2_escalation(effective_ctx, turn_count, &err_str)
                {
                    *escalated_this_turn = true;
                    return Ok(ProviderTurnOutcome::RetryIteration);
                }

                if e.is_fatal() {
                    return Err(e);
                }

                if e.is_repairable()
                    && matches!(e, AppError::BadRequest(_) | AppError::InternalServerError(_))
                {
                    let mut detail = e.to_string();
                    let mut anneal_attempts = 0;
                    let mut anneal_text = String::new();
                    let mut anneal_calls = Vec::new();
                    let mut anneal_usage = None;

                    loop {
                        match self
                            .handle_extraction_failure(
                                effective_ctx,
                                system_prompt,
                                current_prompt,
                                &detail,
                                &mut anneal_text,
                                &mut anneal_calls,
                                &mut anneal_usage,
                                &mut anneal_attempts,
                                tools,
                            )
                            .await
                        {
                            Ok(()) => break,
                            Err(retry_err)
                                if anneal_attempts < 2
                                    && retry_err.is_repairable()
                                    && matches!(
                                        retry_err,
                                        AppError::BadRequest(_)
                                            | AppError::InternalServerError(_)
                                    ) =>
                            {
                                detail = retry_err.to_string();
                                continue;
                            }
                            Err(retry_err) => return Err(retry_err),
                        }
                    }

                    let anneal_cost = anneal_usage
                        .as_ref()
                        .map(|u| {
                            crate::agent::rates::calculate_cost_with_custom_rates(
                                effective_ctx.model_config.input_cost_per_m,
                                effective_ctx.model_config.output_cost_per_m,
                                &effective_ctx.model_config.model_id,
                                u.input_tokens,
                                u.output_tokens,
                            )
                        })
                        .unwrap_or(0.0);
                    *running_cost += anneal_cost;
                    self.accumulate_usage(usage, anneal_usage);

                    Ok(ProviderTurnOutcome::Completed {
                        turn_text: anneal_text,
                        function_calls: anneal_calls,
                        turn_usage: None,
                    })
                } else {
                    Err(e)
                }
            }
        }
    }
}

// Metadata: [turn_eval]
