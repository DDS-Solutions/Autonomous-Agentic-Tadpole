/**
 * @docs ARCHITECTURE:Contracts
 * 
 * ### AI Assist Note
 * **Auto-Generated Contracts**: Authoritative TypeScript types mirrored from Rust structs via Specta.
 * This file ensures frontend-backend type parity. Do not edit manually.
 * 
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Type mismatch if Rust structs drift without triggering a re-generation.
 * - **Telemetry Link**: Not tracked (Static generated types). Search `[generated]` in observability traces.
 */

export type EngineAgent = { identity: AgentIdentity; models: AgentModels; economics: AgentEconomics; health: AgentHealth; capabilities: AgentCapabilities; state: AgentState; metadata: Partial<{ [key in string]: JsonValue }>; created_at: string | null; requires_oversight: boolean; voice_id: string | null; voice_engine: string | null; stt_engine: string | null; connector_configs: ConnectorConfig[]; version: number; runner_policy: RunnerPolicy }

export type AgentIdentity = { id: string; name: string; role: string; department: string; description: string; category: string; themeColor: string | null }

export type AgentModels = { modelId: string | null; model: ModelConfig; model2: string | null; model3: string | null; modelConfig2: ModelConfig | null; modelConfig3: ModelConfig | null; activeModelSlot: number | null }

export type AgentEconomics = { budgetUsd: number; costUsd: number; tokensUsed: number; tokenUsage: TokenUsage }

export type AgentHealth = { status: string; failureCount: number; lastFailureAt: string | null; heartbeatAt: string | null }

export type AgentCapabilities = { skills: string[]; workflows: string[]; mcpTools: string[]; skillManifest: SkillManifest | null }

export type AgentState = { activeMission: JsonValue | null; currentTask: string | null; workingMemory: JsonValue; currentReasoningTurn: number }

export type ModelConfig = { modelId?: string; provider?: ModelProvider; systemPrompt?: string | null; baseUrl?: string | null; temperature?: number | null; maxTokens?: number | null; topP?: number | null; externalId?: string | null; rpm?: number | null; rpd?: number | null; tpm?: number | null; tpd?: number | null; skills?: string[] | null; workflows?: string[] | null; mcpTools?: string[] | null; steeringVectors?: string[] | null; reasoningDepth?: number | null; actThreshold?: number | null; maxTurns?: number | null; connectorConfigs?: ConnectorConfig[] | null; extraParameters?: Partial<{ [key in string]: JsonValue }> | null; contextWindow?: number | null; inputCostPerM?: number | null; outputCostPerM?: number | null }

export type ConnectorConfig = { type: string; uri: string }

export type TokenUsage = { inputTokens?: number; outputTokens?: number; totalTokens?: number }

/**
 * ### 📡 Protocol: ModelProvider
 * Defines the set of supported LLM backend protocols for the Tadpole OS engine.
 */
export type ModelProvider = "openai" | "anthropic" | "google" | "gemini" | "ollama" | "groq" | "mistral" | "perplexity" | "fireworks" | "together" | "deepseek" | "xai" | "inception" | "openrouter" | "cerebras" | "sambanova" | "meta" | "alibaba" | "local"

export type RunnerPolicy = { maxConcurrent: number; resumeBlockedFirst: boolean; preflightChecks: string[]; smeAutoWorkflow?: boolean; cascadeRouting?: boolean }

export type RoleBlueprint = { id: string; name: string; department: string; description: string; skills?: string; workflows?: string; mcpTools?: string; requiresOversight?: boolean; modelId?: string | null; createdAt?: string | null }

export type AgentConfigUpdate = { name: string | null; role: string | null; department: string | null; provider: ModelProvider | null; modelId: string | null; modelConfig?: ModelConfig | null; model2?: string | null; model3?: string | null; apiKey: string | null; systemPrompt: string | null; temperature: number | null; baseUrl: string | null; reasoningDepth: number | null; actThreshold: number | null; themeColor: string | null; budgetUsd: number | null; externalId: string | null; skills: string[] | null; workflows: string[] | null; mcpTools: string[] | null; activeModelSlot: number | null; modelConfig2?: ModelConfig | null; modelConfig3?: ModelConfig | null; voiceId: string | null; voiceEngine: string | null; sttEngine: string | null; category: string | null; requiresOversight: boolean | null; connectorConfigs: ConnectorConfig[] | null; inputTokens: number | null; outputTokens: number | null; totalTokens: number | null; tokensUsed: number | null; createdAt: string | null; lastPulse: string | null; currentTask: string | null; metadata: Partial<{ [key in string]: JsonValue }> | null; tokenUsage: TokenUsage | null }

export type SkillManifest = { schema_version: string; name: string; display_name: string | null; description: string; version: string; author: string | null; permissions?: Permission[]; toolset_group: string | null; danger_level: DangerLevel; requires_oversight?: boolean; parameters?: Partial<{ [key in string]: SkillParameter }>; hooks: SkillHooks | null; category?: string }

export type DangerLevel = "low" | "medium" | "high" | "critical"

export type Permission = "network:outbound" | "filesystem:read" | "filesystem:write" | "shell:execute" | "budget:spend" | { unknown: string }

export type SkillParameter = { type: string; required: boolean | null; default: JsonValue | null }

export type SkillHooks = { before_execute: string | null; after_execute: string | null }

export type MissionStatus = "pending" | "active" | "completed" | "failed" | "paused" | "suspended" | "dropped"

/**
 * Three-tier execution authority mode for Neural Chat Command and Voice Standups.
 * - `Chat`: Lightweight conversational brainstorming (zero tools, no mission record).
 * - `Plan`: Read-only codebase/knowledge research (read-only tools only, no mutations, no mission record).
 * - `Swarm`: Full tracked Mission lifecycle with planning, delegation, and Oversight Gate.
 */
export type ExecutionMode = "chat" | "plan" | "swarm"

/**
 * ### Protocol: ExecutionPlane
 * Represents the dual-plane sovereign execution hierarchy governing swarm autonomy.
 * - Plane 1 (EngineMaintenance): Recursively operates, diagnoses, fixes, and improves the codebase.
 * - Plane 2 (SmbDigitalTwin): Company-agnostic SMB business twin runtime governed by FR-11 permission firewall.
 */
export type ExecutionPlane = "engine-maintenance" | "smb-digital-twin"

/**
 * ### 📜 Protocol: AcceptMode
 * Governs operational side-effect permissions:
 * - Auto: Fully autonomous mutation within Mandate boundaries.
 * - Observe: Shadow execution mode. Plans, simulates blast radius, and writes audit receipts without mutating external systems.
 */
export type AcceptMode = "auto" | "observe"

/**
 * ### 📜 Protocol: Mandate
 * Closed allowlist of deterministic verification gates enforceable by a `Mandate`.
 * Arbitrary shell strings are strictly prohibited.
 */
export type VerificationCheckKind = "cargo_check" | "npm_lint" | "npm_test" | "parity_guard" | "security_scan"

/**
 * Immutable execution envelope decoupling caller authorization ("who may ask")
 * from runtime execution scope ("what may run").
 * Strictly bounds Plane 1 (EngineMaintenance) and Plane 2 (SmbDigitalTwin) execution.
 */
export type Mandate = { executionPlane: ExecutionPlane; acceptMode: AcceptMode; allowedTools?: string[] | null; pathBoundary?: string | null; budgetUsd: number; deliveryTarget?: string | null; requiredChecks?: VerificationCheckKind[] | null }

/**
 * Scope of an Overlord approval decision.
 */
export type ApprovalScope = "once" | "mission"

export type TaskPayload = { message: string; cluster_id: string | null; department: string | null; provider: ModelProvider | null; model_id: string | null; api_key: string | null; base_url: string | null; rpm: number | null; tpm: number | null; rpd: number | null; tpd: number | null; budget_usd: number | null; context_window?: number | null; input_cost_per_m?: number | null; output_cost_per_m?: number | null; swarm_depth: number | null; swarm_lineage: string[] | null; external_id: string | null; safe_mode: boolean | null; execution_mode?: ExecutionMode | null; analysis: boolean | null; traceparent: string | null; user_id?: string | null; context_files?: string[] | null; recent_findings?: string | null; structured_output?: boolean | null; primary_goal?: string | null; enabled_skills?: string[] | null; auto_resume?: boolean | null; execution_plane?: ExecutionPlane | null; accept_mode?: AcceptMode | null; mandate?: Mandate | null; workflow_id?: string | null; cascade_routing?: boolean | null; root_mission_id?: string | null; isolated_worktree?: boolean | null }

/**
 * A single execution record for a `ScheduledJob`.
 */
export type ScheduledJobRun = { id: string; job_id: string; mission_id: string | null; started_at: string; completed_at: string | null; status: JobRunStatus; cost_usd: number; output_summary: string | null }

export type JobRunStatus = "running" | "completed" | "failed" | "budget_exceeded" | "skipped" | "dropped"

/**
 * A node in the knowledge graph representing a code symbol
 * (function, struct, trait, interface, etc.).
 */
export type SymbolNode = { name: string; path: string; kind: string; signature: string; start_line: number; end_line: number; tokens: number }

export type TokenBurnReport = { source: string; totalTokensIn: number; totalTokensOut: number; totalCostUsd: number; providers: ProviderTokenBurn[]; agents: AgentTokenBurn[]; recentBurns: RecentTokenBurn[] }

export type ProviderTokenBurn = { providerId: string; tokensIn: number; tokensOut: number; costUsd: number }

export type AgentTokenBurn = { agentId: string; agentName: string; tokensIn: number; tokensOut: number; costUsd: number }

export type RecentTokenBurn = { taskId: string; title: string; agentId: string; agentName: string; tokensIn: number; tokensOut: number; costUsd: number; updatedAt: number }

export type AgentMaintenanceReport = { agentId: string; overallScore: number; status: string; capabilityDrift: MaintenanceDimension; memoryHealth: MaintenanceDimension; rateLimits: MaintenanceDimension; latency: MaintenanceDimension; errorRate: MaintenanceDimension; budgetHeadroom: MaintenanceDimension; dependencyHealth: MaintenanceDimension; evaluatedAt: number }

export type MaintenanceDimension = { score: number; status: string; details: string }

export type ClaimResponse = { status: string; agentId: string; taskId: string; claimedAt: number; receipt: string }

export type JsonValue = string | number | boolean | null | { [key: string]: JsonValue } | JsonValue[];

// Metadata: [generated]
