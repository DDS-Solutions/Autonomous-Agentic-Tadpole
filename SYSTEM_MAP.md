> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[SYSTEM_MAP]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# Tadpole OS System Map

**Version**: 1.1.59
**Runtime shape**: React dashboard + Rust Axum engine + SQLite persistence + Python execution layer.

This map reflects the current code layout and should be used as the first orientation document when reviewing the system.

## Runtime Entry Points

| Concern | Path | Language | Notes |
| --- | --- | --- | --- |
| Dashboard boot | `src/main.tsx`, `src/App.tsx` | TypeScript/React | Mounts dashboard, route shell, provider sync, visual monitor, VRAM monitor, autonomous Sentinel Daemon boot, and agent hydration. |
| Dashboard routes | `src/constants/routes.ts` | TypeScript | Defines the main UI navigation registry. |
| Browser Sentinel Daemon | `src/services/sentinel_daemon.ts` | TypeScript | Autonomous background idle loop (~25s) with triple circuit breakers (tab visibility, VRAM critical pressure, pipeline concurrency) for DOM entropy audits. |
| Engine boot | `server-rs/src/main.rs` | Rust | Loads env, initializes tracing, builds `AppState`, starts workers, actors, orchestrator, and Axum. |
| API router | `server-rs/src/router.rs` | Rust | Nests routes under `/v1`, applies middleware, serves `dist/` when present. |
| Global state | `server-rs/src/state/mod.rs` | Rust | Owns AppState hubs, registries, DB pool, actor registry, and boot gate. |
| Startup workers | `server-rs/src/startup/mod.rs` | Rust | Starts CodeGraph warmup, heartbeat, scheduler, reaper, ingestion, discovery, privacy guard, telemetry aggregation, and pulse loop. |
| Python MCP host | `execution/tadpole_mcp_server.py` | Python | Runs JSON-defined tools and modular skill execution. |
| Native IPC Bridge | `execution/lib/mcp_client.py`, `server-rs/src/agent/mcp/ipc_bridge.rs` | Python/Rust | Zero-HTTP JSON-RPC 2.0 communication over Windows Named Pipes and Unix domain sockets. |
| CodeGraph API | `server-rs/src/routes/intelligence.rs` | Rust | Exposes codebase-wide symbol graph synthesis, AST symbol context injection, impacted test suite discovery, and dependent blast-radius calculations. |

## Major Subsystems

| Subsystem | Primary paths | Purpose |
| --- | --- | --- |
| Frontend shell | `src/layouts/`, `src/components/`, `src/components/settings/`, `src/pages/` | Dashboard navigation (Focus 6-view vs Expert 18-view cockpit), First-Run Overlord Wizard (`src/components/onboarding/FirstRun_Wizard.tsx`), global `Overlord_Inbox_Bar`, keyboard-first Oversight triage, `Readiness_Card`, Ops Flight Strip, modular Neural Glass Settings panels, detached windows, and visualizations. |
| Browser Sentinel & DLP Shield | `src/services/sentinel_daemon.ts`, `src/services/browser_inference.ts`, `src/stores/browser_specialist_store.ts`, `src/utils/security_utils.ts` | Local 4-bit ONNX browser reasoning (`SmolLM-360M-Instruct`), WebGPU/WASM device chain, autonomous DOM health audits, WebGPU buffer disposal, and zero-leakage regex DLP pre-flight shield. |
| Stores and hooks | `src/stores/`, `src/hooks/` | Client state, dashboard data, logs, engine status, agents, models, settings, skills, browser specialist telemetry, and telemetry. |
| Frontend services | `src/services/`, `src/services/telemetry_buffer.ts` | API clients, sockets, IndexedDB rolling telemetry cache (7-day TTL), model services, and governance. |
| Agent engine | `server-rs/src/agent/` | Providers, mission runner (`runner/synthesis/` decomposed into budget, tools, repo_map, context, prompt), registry, skills, MCP bridge, continuity, tools (`get_symbol_context`, `get_impacted_tests`), hooks, and agent persistence. |
| OTP Actor Supervision | `server-rs/src/system/actors/supervisor.rs` | Erlang/OTP supervision tree engine (`OneForOne`, `OneForAll`, `AbortHandle` hard shutdown, stability backoff reset, and `DashMap` registry). |
| Hybrid RAG Triad Fusion | `server-rs/src/services/rag_fusion.rs` | Reciprocal Rank Fusion (RRF) combining LanceDB Vector, BM25 Lexical, and TrustGraph Entity subgraphs. |
| Durable Workflow Engine | `server-rs/src/agent/durable.rs`, `server-rs/src/agent/runner/workflow.rs` | SQLite-native step memoization in `run_deterministic_workflow` with SHA-256 parameter hashing, `workflow_id` crash fast-forwarding, and mutation re-execution. |
| Socratic Context Engine | `server-rs/src/agent/socratic.rs` | 0-Turn Socratic contract envelope auto-injection (Scope, Performance Threshold, Architecture Mode, Pre-Cleared Failure Policies) with typed `BlastRadiusLevel` and zero-allocation `Cow<str>`. |
| Swarm Pulse Telemetry | `server-rs/src/telemetry/pulse.rs` | Real-time MessagePack pulse stream with dynamic turn progress calculation (`progress: f32`) and auto-constructed parent-child hierarchical edges (`PulseConnection`). |
| Swarm Shared Blackboard | `server-rs/src/agent/blackboard.rs`, `server-rs/src/agent/runner/tools/blackboard_tools.rs` | Mission-scoped in-memory scratchpad (`DashMap` + `Arc<BlackboardEntry>`) in `CommunicationHub` with prompt injection, `blackboard_read`/`blackboard_write` tools, and RAII root cleanup. |
| Dynamic DAG Task Engine | `server-rs/src/agent/dag.rs`, `server-rs/src/agent/runner/swarm/mod.rs`, `server-rs/src/agent/runner/swarm_persistence.rs` | Live `TaskGraph` wave execution in `spawn_subagent(tasks)` (`petgraph::StableDiGraph`), topological cycle rejection, upstream output forwarding, typed `SubAgentOutcome` handling, and deadlock-free failure cascading. |
| Cooperative Swarm Cancellation | `server-rs/src/agent/swarm_orchestrator.rs`, `server-rs/src/routes/agent.rs` | Cooperative `MissionHandle` parent-to-child abort propagation (`root_mission_id`) and `SpawnedChildGuard` `AbortHandle` cleanup integrated into `AgentRunner` and pause/reset routes. |
| Tiered Model Cascade Router | `server-rs/src/agent/cascade_router.rs`, `server-rs/src/agent/runner/context.rs`, `server-rs/src/agent/runner/intelligence/turn_eval.rs` | Opt-in dynamic turn routing (`RunnerPolicy::cascade_routing` / `TaskPayload::cascade_routing`) respecting `privacy_mode` and explicit `model_id` pins, plus single-retry Tier-2 capability escalation. |
| Aletheia Verification Gate | `server-rs/src/agent/verification_gate.rs` | Zero-trust cryptographic verification gate (Generator -> Verifier -> Reviser) with independent blast-radius evaluation. |
| Adaptive Context Slicer | `server-rs/src/agent/context_slicer.rs` | Cognitive 3-zone context assembly (Anchors, Grounded XML RAG, Sliding History) strictly enforcing `tiktoken` token budgets. |
| Token & Context Engine | `server-rs/src/agent/tokenizer.rs`, `server-rs/src/agent/context_manager.rs` | Model-aware BPE token counting (< 1µs DashMap LRU cache) and 2-Tier context compression. |
| TrustGraph GraphRAG | `server-rs/src/agent/trustgraph.rs` | Directed entity-relation graph engine for O(N) BFS multi-hop GraphRAG context traversal. |
| BM25 Lexical Search | `server-rs/src/services/bm25_memory.rs` | Zero-embedding sub-millisecond lexical search engine (< 1ms) with 5s TTL double-checked cache. |
| A2A Economic Governance | `server-rs/src/routes/a2a.rs` | Agent-to-Agent 2PC budget transactions, integer micro-USDC accounting, and 24h rolling limit resets. |
| Routes | `server-rs/src/routes/` | REST and WebSocket handlers for agents, A2A budget, oversight (`routes/oversight/`), templates (`routes/templates/` decomposed into catalog, install, uninstall, security, principal), missions (`routes/missions/` decomposed into catalog, merkle, cas_diff, dossier, pin), model manager (`routes/model_manager/` decomposed into mod, transport, discovery, tests), skills, docs, governance, and engine control. |
| Code Intelligence | `server-rs/src/intelligence/`, `src/components/intelligence/` | Codebase-wide symbol mapping, directed force-graph visualization, downstream blast-radius analysis, and impacted test suite selection (`/v1/intelligence/impacted-tests`). |
| Sovereign State & Hubs | `server-rs/src/state/` | Decomposed runtime state facade (`server-rs/src/state/{boot,kernel,persist,session,telemetry}.rs`) with communication, governance, registry, resources, and security hubs (`server-rs/src/state/hubs/`). |
| Actors | `server-rs/src/system/actors/` | Audit, memory, security, and skill actor infrastructure supervised under OTP tree. |
| Security | `server-rs/src/security/`, `server-rs/src/middleware/`, `server-rs/src/secret_redactor.rs` | Auth, zeroized keys, rate limiting, security headers, scanner, permissions, privacy, audit, and redaction. |
| Conflict Management | `server-rs/src/security/conflict.rs` | 30s TTL file write leases preventing multi-agent race conditions during concurrent workspace edits. |
| Git Worktree Sandboxing | `server-rs/src/adapter/worktree.rs` | Lightweight VCS-level worktree isolation under `.tmp/worktrees/` for zero-collision agent edits, instantaneous rollbacks, and atomic diff reviews. |
| Actor Idle Reaping | `server-rs/src/agent/reaper.rs` | Periodic sweep transitioning inactive swarm agents (>300s) from `idle` to `suspended` to reclaim in-memory resources. |
| Decoupled Background Compaction | `server-rs/src/agent/context_manager.rs` | Non-blocking async background context summarization without pausing interactive turn execution. |
| Dependency Guard | `server-rs/src/security/dependency_guard.rs` | Thread-safe cached system binary discovery (`git`, `python`, `node`, `docker`, `cargo`). |
| Dual-Plane Partitioning & Mandate Firewall | `directives/IDENTITY.md`, `server-rs/src/agent/runner/mod.rs`, `server-rs/src/agent/runner/tools/security.rs`, `server-rs/src/agent/types/mod.rs` | Execution plane segregation (`EngineMaintenance` vs `SmbDigitalTwin`), runtime `AcceptMode::Observe` read-only enforcement, and `Mandate` (`allowed_tools`, `path_boundary`) validation. |
| Cognition Spine & 24KB Compactor | `server-rs/src/agent/runner/{turn_compactor,execution_metrics,parser,refinement}.rs` | 24KB threshold observation spill to `.tmp/tool_overflow/` with safe UTF-8 character boundary slicing, pinned-tail retention, and balanced-brace tool recovery. |
| Pre-Commit UI Quality Guard | `execution/ui_quality_guard.py` | Zero-dependency static TSX/TS scanner enforcing `docs/design.md` rules (pure black avoidance, untinted grays, badge contrast, icon button/SVG aria labels, card inception, blocking browser dialogs, and modal `role="dialog"` / `aria-modal="true"` compliance). |
| Telemetry File Sink | `server-rs/src/telemetry/sink.rs` | 7-day auto-rotating JSONL file sink for system event logs with automatic daily sweeping. |
| Clean-Room WASM Codec | `crates/wasm-codec/` | High-efficiency MIT-licensed Postcard binary pulse serializer/deserializer. |
| Domain & Intelligence Workspace Crates | `crates/tadpole-types/`, `crates/tadpole-intelligence/` | Independently compiled domain DTOs/RAG scoring (`tadpole-types`) and Tree-sitter AST + `petgraph` blast-radius graph engine (`tadpole-intelligence`) for 5–10x faster incremental dev builds. |
| AST Invariant & Secret Crates | `crates/tadpole-guard/`, `crates/tadpole-sec/` | Rust AST safety linter (`syn` with 1-based `proc-macro2` source line reporting) and `.gitleaks.toml`-backed secret scanner. |
| Multi-Agent Starter Kits | `starter_kits/` | Ready-to-deploy swarms (Customer Success, Explorer Scout, Finance Compliance, Marketing Growth). |
| Persistence | `server-rs/src/db/{mod,migrations,seed,init,contract_tests}.rs`, `server-rs/migrations/`, `data/` | Modular SQLite initialization, versioned SQLx migrations (`20260304000100`–`20261119000100`, single-source DDL), contract test coverage, and gated reconciliation (`ALLOW_MIGRATION_RECONCILE=true`). |
| Execution tools & Day-1 Init | `execution/`, `execution/core/`, `execution/skills/`, `execution/tadpole_init.py` | Day-1 workspace bootstrapper (`npm run init`), JSON tool manifests, zero-`shell=True` Python scripts, circuit breakers (`tool_loop_guard.py`), and self-annealing evaluation (`evaluate_annealing.py`). |
| Shared Tool Cache & Invalidation | `server-rs/src/agent/runner/tools/cache.rs` | In-memory read-only LRU tool cache with monotonic file mtime/size freshness validation and mutation invalidation. |
| Cyclic Loop Detection & Monologue Compactor | `server-rs/src/agent/runner/{loop_detector,monologue}.rs` | Period 1-4 cyclical tool loop detection and 2-stage monologue compaction (embedded log trimming + older turn summarization). |
| SSRF Security Guard | `server-rs/src/security/ssrf_guard.rs` | Public IP and scheme validation, private/local CIDR rejection, and DNS pre-resolution IP pinning for outbound agent tool requests. |
| Telemetry Span Watchdog | `server-rs/src/telemetry/span_watchdog.rs` | Background watchdog reaping leaked/orphaned telemetry spans with provider-aware TTLs (60s cloud, 300s local Ollama). |
| Error Sentinel & Remediation Engine | `server-rs/src/error/classify.rs`, `src/hooks/useErrorRemediation.ts`, `directives/error_sentinel_triage.md` | RFC 9457 ProblemDetails remediation metadata, QA-99 mid-flight error triage, and 1-click guided oversight approval. |
| Mission Bench Rig | `tests/mission_bench/` | 5-scenario blind-judge benchmark harness (`tests/mission_bench/run.py` and `tests/mission_bench/judge.py`) asserting system invariants. |
| Structured Message Pipeline | `server-rs/src/agent/types/mod.rs`, `server-rs/src/agent/runner/provider.rs` | Strongly typed `ChatMessage` protocol with native Anthropic/Gemini ephemeral prompt caching. |
| Ground Truth Evaluation | `evals/tasks.json`, `evals/run.py` | 20-task ground truth architectural evaluation benchmark suite (`npm run test:evals`). |
| Documentation | `README.md`, `docs/`, `SYSTEM_MAP.md` | Public orientation, architecture, operations, security, API reference, and OpenAPI. |

## API Boundary

Public routes:

- `GET /health`
- `GET /v1/engine/health`

Protected route groups require `Authorization: Bearer <NEURAL_TOKEN>` (or `Sec-WebSocket-Protocol: bearer.<token>` for WebSocket upgrades):

- `/metrics` (Prometheus telemetry scrape)
- `/v1/engine/ws` (WebSocket stream)
- `/v1/engine/live-voice` (Audio WebSocket stream)
- `/v1/agents`
- `/v1/a2a/*` 2PC budget ledger routes (`prepare`, `commit`, `rollback`)
- `/v1/oversight`
- `/v1/infra`
- `/v1/model-manager`
- `/v1/api/pull` (authenticated Ollama model pull proxy)
- `/v1/skills`
- `/v1/benchmarks`
- `/v1/continuity`
- `/v1/docs`
- `/v1/system`
- `/v1/governance`
- `/v1/sovereign`
- `/v1/cas/*` read-only file revision diff observability
- `/v1/missions/*` mission run catalog, cryptographic flight dossier, and retention pinning
- `/v1/intelligence/*` symbol graph and blast radius APIs
- `/v1/knowledge/*` sovereign knowledge base nodes, edges, peers, and synthesis
- `/v1/iacp/*` inter-agent negotiation and hiring protocol
- `/v1/search/memory`
- `/v1/memory/search/bm25` zero-cloud sub-millisecond lexical search
- `/v1/memory/search/hybrid` unified Triad Reciprocal Rank Fusion search
- `/v1/env-schema`
- `/v1/engine/*` management routes
- `/v1/mcp/*`

## Data And Registry Locations

| Data | Current path/default | Notes |
| --- | --- | --- |
| Main SQLite database | `data/tadpole.db` | Default from `AppState::new` when `DATABASE_URL` is unset. |
| SQL migrations | `server-rs/migrations/` | Applied through `server-rs/src/db/migrations.rs`. Includes `20260822000100_durable_workflows.sql`, `20260912000100_audit_hot_indexes.sql`, `20260912000200_a2a_ledger_expiry.sql`, and `20260918000100_iacp_events_fallback.sql`. |
| Agent registry data | SQLite plus `data/agents.json` where present | Agent records are loaded from SQLite; JSON files remain part of registry/runtime data. |
| Audio cache | `data/audio_cache.db` | Initialized by AppState, falls back to no-op if unavailable. |
| Built dashboard | `dist/` | Served by the Rust router when present. |
| Panic diagnostics | `sidecar_panic.log` | Written under `WORKSPACE_ROOT` when possible. |

## Optional Feature Gates

Default Cargo features are empty. These features are opt-in:

- `vector-memory`: enables LanceDB/Arrow-backed memory routes.
- `neural-audio`: enables optional audio dependencies.

[//]: # (Metadata: [SYSTEM_MAP])
