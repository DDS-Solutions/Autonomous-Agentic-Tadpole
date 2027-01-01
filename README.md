> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[README]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Autonomous Agentic Tadpole OS runtime, dashboard, Rust engine, and Python execution layer.
>
> ### 🔍 Debugging & Observability
> Traceability via `execution/parity_guard.py`.
<div align="center">

# Autonomous Agentic Tadpole

**A local-first operating system for autonomous agent swarms, governed execution, model operations, and live mission telemetry.**

[![Version](https://img.shields.io/badge/Version-1.1.59-10B981?style=for-the-badge)](version.json)
[![Rust](https://img.shields.io/badge/Rust-1.99%2B%20(2021)-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-19-149ECA?style=for-the-badge&logo=react&logoColor=white)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-6-3178C6?style=for-the-badge&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Vite](https://img.shields.io/badge/Vite-8-646CFF?style=for-the-badge&logo=vite&logoColor=white)](https://vite.dev/)
[![SQLite](https://img.shields.io/badge/SQLite-SQLx-003B57?style=for-the-badge&logo=sqlite&logoColor=white)](https://www.sqlite.org/)

[Quick Start](#quick-start) • [Use Cases](#real-world-use-cases) • [Architecture](#architecture) • [API](#api) • [Configuration](#configuration) • [Verification](#verification) • [📚 Wiki](wiki/Home.md)

</div>

## Why This Exists

                ⚠️ ***Warning: With great power comes great responsibility. SANDBOX USE ONLY*** ⚠️

> [!CAUTION]
> **Host Execution Notice**: Autonomous Agentic Tadpole is designed for local developer workstations and isolated bunker lab environments. While WebAssembly skill isolation and Docker container options exist, local Python skills and verification scripts execute within host process boundaries under path-containment controls. Do not execute untrusted agent workflows without dedicated machine or container isolation.

Most agent frameworks stop at prompt orchestration. Autonomous Agentic Tadpole goes further: it combines a Rust control plane, a production-grade React operations console, SQLite-backed persistence, governance gates, skill execution, MCP tooling, model-provider management, and live telemetry into one local-first system.

The result is a desktop-ready agent operations platform that can run missions, manage agent state, inspect model providers, schedule continuity jobs, surface security posture, and keep a durable audit trail without depending on a hosted control plane.

## Real-World Use Cases

<details>
<summary><strong>Explore 10 High-Value Real-World Use Cases</strong> (Click to expand)</summary>

<br />

Autonomous Agentic Tadpole excels anywhere **privacy, auditability, durable memory, and human-governed autonomy** matter more than casual chat. Across single-workspace setups and LAN multi-node clusters, the platform natively supports ten high-impact operational roles:

| # | Use Case | Core Subsystems Used | Best-Fit Operator |
| :--- | :--- | :--- | :--- |
| **1** | **Air-Gapped Codebase Guardian & PR Auditor** | `crates/tadpole-intelligence` (Symbol Graph, Blast Radius, Impacted Tests), Privacy Shield, `execution/security_scan.py`, `execution/parity_guard.py` | Regulated teams (FinTech, HealthTech, Gov/Defense) or IP-sensitive engineering orgs |
| **2** | **Autonomous "Night-Shift" Repo Maintenance** | `Scheduled_Jobs` (`/v1/continuity/jobs`), `continuity` workflows, `Missions` dossiers, `Oversight_Dashboard`, `execution/backup_sqlite.py` | Solo founders and lean engineering teams running a flagship monorepo |
| **3** | **Private SMB "Digital Twin" Back-Office** | `smb-digital-twin` execution plane (FR-11), `Org_Chart` departments, `Missions`, OKF v0.3 Institutional Knowledge Store, `budget_usd` caps | Agencies, legal/accounting/consulting firms, and SMB operators with confidential SOPs |
| **4** | **Self-Healing Incident Forensics & Post-Mortem Station** | `Neural_Waterfall`, `execution/mission_diagnose.py`, `execution/verify_telemetry.py`, CAS session revert/replay, QA-99 `execution/debrief_mission.py` | Platform and SRE engineers preventing repeat outages via durable fault registries |
| **5** | **Local-vs-Cloud LLM Benchmark & Cost-Routing Lab** | `Model_Manager`, `Benchmark_Analytics` (`/v1/benchmarks/**`), `tests/mission_bench/run.py`, Ollama (`gemma4:e4b`) + `CascadeRouter`, token/USD metering | AI engineers optimizing when free local models beat paid frontier models |
| **6** | **Sovereign Solo-Founder / Researcher Command OS** | `OKF Knowledge Graph` (`Knowledge Mode`), zero-cloud Hybrid RAG (`GET /v1/memory/search/hybrid`), `Skills`/`Workflows`/`Hooks`, `Template_Store`, MCP host (`execution/tadpole_mcp_server.py`) | Power users who want a persistent, hackable, local-first AI operating system |
| **7** | **Sandboxed Local-Model Multi-Agent Refactoring Factory** | Local Ollama (`gemma4:e4b`), Git Worktree Sandboxing (`isolated_worktree: true`, `Worktree_Diff_Panel`), surgical `patch_file`, Mandate DoD gates, `ContextSlicer` | Engineering teams running multi-file code refactors locally without dirtying main or paying cloud API bills |
| **8** | **Human-Governed Policy-as-Code & Compliance Workbench** | `Governance_View`, `Security_Dashboard`, `Oversight_Decision_Card`, Policy Dry-Run Simulator (`/v1/oversight/security/policies/simulate`), Dual-Control RBAC, `execution/verify_audit_chain.py` | Security architects, compliance officers, and DevSecOps leads governing high-risk automation |
| **9** | **In-Browser WebGPU/ONNX Inference & Live Voice Ops Desk** | `src/services/browser_inference.ts` (`SmolLM-360M-Instruct` / `Qwen2.5-0.5B-Instruct` + DLP shield), `Standups` (`Standup_Meeting_Area`, `Live_Voice_Hub`, `/v1/engine/live-voice`, `/v1/engine/speak`, `/v1/engine/transcribe`) | Privacy-sensitive operators and hands-free mission commanders running local briefings and live UI audits |
| **10** | **Multi-Node LAN "Swarm Bunker" & Turnkey Department Packs** | mDNS Discovery (`/v1/infra/nodes/discover`, `BUNKER_NODES`), `starter_kits/` (`customer_success`, `explorer_scout`, `finance_compliance`, `marketing_growth`), `SharedBlackboard` + `petgraph` DAG, durable step memoization | Homelab AI builders and turnkey SMB/agency teams scaling specialized agent crews across local machines |

### 1. Air-Gapped Codebase Guardian & PR Auditor
Run Tree-sitter AST indexing, `/v1/intelligence/blast-radius`, token-budgeted `/v1/intelligence/resolve`, and `/v1/intelligence/impacted-tests` locally with `PRIVACY_MODE=true` and Ollama. Proprietary source code never leaves `127.0.0.1`, while every verification run enforces path containment, RBAC, and cryptographic Merkle audit trails (`execution/verify_audit_chain.py`).

### 2. Autonomous "Night-Shift" Repo Maintenance
Schedule recurring `continuity` jobs (`Scheduled_Jobs`, `/v1/continuity/jobs`) to run overnight hygiene — dependency/security checks, doc/OpenAPI parity audits, lint/test sweeps, and verified SQLite backups (`execution/backup_sqlite.py`). Completed job runs persist in Job Run History (`/v1/continuity/jobs/{id}/runs`) and Mission Dossiers (`Missions`), while any mutating change pauses at the `Oversight_Dashboard` approval gate for morning human review.

### 3. Private SMB "Digital Twin" Back-Office
Deploy departmental specialist agents (`Org_Chart`) on the `smb-digital-twin` execution plane (where the FR-11 Permission Firewall blocks host shells and engine codebase edits) using deterministic 3-layer `directives/` + `execution/` SOPs, persistent OKF v0.3 Institutional Knowledge Store (`/v1/knowledge/**`), and hard `budget_usd` caps. Confidential client dossiers, financial checklists, and compliance workflows stay strictly on-premise.

### 4. Self-Healing Incident Forensics & Post-Mortem Station
Correlate W3C `traceparent` spans in `Neural_Waterfall` with SQLite mission logs via `execution/mission_diagnose.py` and `execution/verify_telemetry.py`, roll back or branch-replay bad states using CAS session history (`/v1/sovereign/missions/{id}/nodes/{node_id}/revert` & `/replay`), and run QA-99 `execution/debrief_mission.py` so root causes compound into hot-reloaded `directives/LONG_TERM_MEMORY.md` and `directives/FAULT_REGISTRY.md`.

### 5. Local-vs-Cloud LLM Benchmark & Cost-Routing Lab
Compare local Ollama models (`gemma4:e4b`) head-to-head against frontier cloud models (Anthropic, OpenAI, Gemini, Groq, DeepSeek) via `Benchmark_Analytics` (`/v1/benchmarks/**`), the blind-judge `tests/mission_bench/run.py` scenario rig (`tests/mission_bench/scenarios/`), and the 20-task architectural invariant suite (`evals/run.py`) with live token-burn, latency, and USD metering — proving objectively when local execution suffices vs. when `CascadeRouter` should escalate to cloud reasoning.

### 6. Sovereign Solo-Founder / Researcher Command OS
Combine the interactive `OKF Knowledge Graph` (`Knowledge Mode`), zero-cloud Hybrid RAG (`GET /v1/memory/search/hybrid` over BM25 + TrustGraph + SQLite IKS/Swarm memory), reusable custom `Skills`/`Workflows`/`Hooks` (`HooksManager`), `Template_Store` playbooks, and the local MCP server (`execution/tadpole_mcp_server.py`) into a durable, restart-safe personal command center you fully own.

### 7. Sandboxed Local-Model Multi-Agent Refactoring Factory
Run multi-file code refactors on a local workstation using `gemma4:e4b` inside isolated Git worktrees (`isolated_worktree: true`), where sub-agents inherit the parent worktree root cleanly, inspect large files with paginated `read_file` and recursive regex `grep_search`, and apply CRLF-safe surgical edits via `patch_file` with `ContextSlicer` auto-compaction. High-blast-radius changes surface exact `-`/`+` diffs in `Worktree_Diff_Panel`, `complete_mission` enforces allowlisted Mandate DoD checks (`CargoCheck`, `NpmLint`, `NpmTest`, `ParityGuard`, `SecurityScan`), and only an `Admin`-scoped approval merges the branch (`POST /v1/missions/{id}/worktrees/{proposal_id}/merge`).

### 8. Human-Governed Policy-as-Code & Compliance Workbench
Author prioritized declarative `policy_rules` in `Governance_View` / `Security_Dashboard` and dry-run them with zero side effects via `POST /v1/oversight/security/policies/simulate` before enforcement. Combine tiered `ReadOnly`/`Operator`/`Admin` RBAC, dual-control Admin sign-off, mission-scoped path capability leases, mid-flight agent steering (`POST /v1/agents/{id}/steer`), pausable budget-cap top-ups (`Escalation_Brief_Panel`), and SHA-256 Merkle audit verification (`execution/verify_audit_chain.py`).

### 9. In-Browser WebGPU/ONNX Inference & Live Voice Ops Desk
Execute quantized 4-bit ONNX models (`SmolLM-360M-Instruct`, `Qwen2.5-0.5B-Instruct`, `all-MiniLM-L6-v2-ONNX`) directly inside the browser via `src/services/browser_inference.ts` (WebGPU with WASM fallback, explicit VRAM guardrails, and regex DLP secret redaction) for zero-cloud UI analysis, paired with real-time voice briefings and swarm hand-offs in `Standups` (`Standup_Meeting_Area`, `Live_Voice_Hub`, `/v1/engine/live-voice`, `/v1/engine/speak`, `/v1/engine/transcribe`, supporting local Piper/Kokoro/Whisper loopback sidecars).

### 10. Multi-Node LAN "Swarm Bunker" & Turnkey Department Packs
Discover and coordinate local compute nodes across your LAN via mDNS (`POST /v1/infra/nodes/discover`, `GET /v1/infra/nodes`, `BUNKER_NODES`), deploy plug-and-play department crews from `starter_kits/` (`customer_success`, `explorer_scout`, `finance_compliance`, `marketing_growth`) and `Template_Store`, execute parallel specialist waves via `SharedBlackboard` and topological `petgraph` DAGs, and survive restarts cleanly with SQLite durable step memoization and suspended-mission checkpoint resumption.

</details>

## 🏆 Framework Comparison Matrix

| Dimension | Marketplace Frameworks (CrewAI, AutoGen, LangChain) | Autonomous Agentic Tadpole | Enterprise Impact |
|---|---|---|---|
| **Core Kernel** | Python / Node.js (Interpreted, GIL locks) | **Compiled Rust (`server-rs`) + Axum + Tokio** | **10x – 100x Throughput & Sub-ms Latency** |
| **Token Optimization** | Naive string counts / uncached BPE | **Model-Aware `TokenizerService` (< 1µs DashMap LRU)** | **Sub-Microsecond Zero-Allocation Token Tracking** |
| **Context Compression** | Truncation or basic sliding window | **3-Zone Adaptive Context Slicer + 2-Tier Compressor** | **30% – 50% Token Cost Reduction with Strict Budget Enforcement** |
| **RAG Architecture** | Single Naive Vector DB (Chroma/Pinecone) | **Hybrid RAG Triad RRF (Vector + TrustGraph + BM25)** | **Sub-ms Exact Code Symbol & Multi-Hop RAG with Fusion Scoring** |
| **Workflow Durability** | Stateless re-execution on crash | **SQLite-Native Durable Step Memoization (SHA-256)** | **Zero Token Waste on Engine Restart** |
| **Task Orchestration** | Linear chains or flat fan-out | **Dynamic DAG Engine (`petgraph`) + Shared Blackboard** | **Parallel Task Execution with Deadlock-Free Failure Cascading** |
| **Actor Supervision** | No supervision / manual restart | **OTP-Style Supervision Tree (OneForOne / OneForAll)** | **Erlang-Grade Fault Isolation & Auto-Recovery** |
| **Model Routing** | Single model per request | **Tiered Cascade Router (Flash → Reasoning Escalation)** | **2x–5x Cost Reduction on Routine Turns** |
| **Mutation Safety** | Trust-the-agent / no verification | **Aletheia Zero-Trust Verification Gate** | **Independent Verifier Blast-Radius Audit** |
| **Financial Safety** | Loose per-call limits / unconstrained loops | **A2E-01 2PC Ledger + 24h Rolling Cap + Lock Awareness** | **Zero Risk of Runaway API Overruns** |
| **Self-Healing** | Uncaught exceptions / endless loops | **`execution/tool_loop_guard.py` + Boot DB Reconciler + Annealing** | **Deterministic Circuit Breakers** |

## What It Does

- **Runs a Rust agent engine** with Axum, Tokio, background actors, lifecycle workers, and protected `/v1` APIs.
- **Ships a real operations dashboard** built with React 19, TypeScript, Vite, Tailwind CSS, Zustand, and React Router.
- **Persists operational state locally** with SQLite migrations through SQLx.
- **Executes skills and tools** through Python scripts, JSON manifests, modular `execution/core/` skills, and MCP endpoints.
- **Manages providers and models** across local and cloud backends, with Ollama support and provider-key configuration.
- **Streams telemetry live** through WebSocket routes, heartbeat events, system logs, and dashboard health panels.
- **Enforces governance and security controls** through bearer-token auth, request middleware, shell scanning, audit trails, quotas, oversight queues, and privacy-mode behavior.
- **Visualizes codebase interdependencies** with an interactive 2D Force-Directed Knowledge Graph and down-stream blast-radius impact analysis.
- **OTP Actor Supervision Tree**: Erlang/OTP-style supervisor with `OneForOne` and `OneForAll` restart strategies, `AbortHandle` deterministic shutdown, and stability-based exponential backoff.
- **Hybrid RAG Triad Fusion**: Reciprocal Rank Fusion (RRF) combining zero-cloud BM25 Lexical, TrustGraph Entity, SQLite Institutional/Mission Memory (`knowledge_store_meta`, `swarm_context`, `fallback_memories`), and optional LanceDB Vector search across both `GET /v1/memory/search/hybrid` and live `AgentRunner` vault/knowledge tools (`search_mission_knowledge`, `search_global_vault`, `archive_to_global_vault`), with `mtime`-validated hot reload for `directives/LONG_TERM_MEMORY.md`.
- **Sandbox Local-Model Ergonomics & Surgical Code Tools**: First-class local Ollama/`gemma4:e4b` runtime support delivering full prompt-based tool directories and compact token-budgeted repo maps without native tool-calling requirements, surgical unique-match `patch_file` editing (with exact `-`/`+` Oversight diff previews and blast-radius escalation in worktrees), paginated `read_file`/`read_codebase_file` (`start_line`/`end_line`), recursive regex `grep_search`, parent-inherited Git worktrees for sub-agents, `ContextSlicer` auto-compaction on tight local context windows, and crash-resilient monotonic turn checkpoint resumption.
- **Durable Workflow Step Memoization**: SQLite-native crash-resilient workflow engine with SHA-256 parameter hashing; completed steps fast-forward on restart with zero token waste.
- **Dynamic DAG Task Engine**: Directed task dependency graph (`petgraph::StableDiGraph`) with topological cycle rejection, parallel ready-queue extraction, and deadlock-free failure cascading via BFS `Skipped` propagation.
- **Shared Mission Blackboard**: High-performance `DashMap` + `Arc<BlackboardEntry>` in-memory scratchpad for multi-agent data exchange, replacing prompt string passing with O(1) key pointers.
- **Tiered Model Cascade Router**: Dynamic turn routing between Tier 1 Fast (Ollama/Groq/Gemini Flash) and Tier 2 Frontier Reasoning (Gemini Pro/Claude/GPT-4o) with capability-aware error escalation.
- **Aletheia Verification Gate**: Zero-trust dual-agent verification for high-impact mutations with independent Verifier blast-radius calculation and O(1) `HashSet` sensitive skill gating.
- **Adaptive Context Slicer**: Cognitive 3-zone prompt assembly (Pinned Anchors, `<grounded_context>` RAG, Sliding Active Window) with strict `tiktoken` BPE token budget enforcement.
- **Institutional Knowledge Store (IKS)**: Provides cross-cluster, persistent semantic memory backed by local SQLite databases and optional LanceDB vectors, complete with TTL evictions and time-aware confidence decay.
- **Unified Graph Analysis**: Implements off-thread, lock-protected codebase dependency tracking with O(1) reverse-obfuscated path lookup for secure blast-radius calculations.
- **Modular Sovereign UI Layouts**: Refactored the monolithic chat console into highly cohesive frontend sub-components and specialized React hooks.
- **Automated Self-Healing State Reversion**: Integrates benchmark telemetry with sovereign time-travel state rollbacks, autonomously reverting missions to the last known green state on regression.
- **Hardened Sandboxed Execution**: Spawns dynamic agent-generated skills inside secure WebAssembly (Wasmtime) or Docker micro-containers with strict CPU/memory limits and filesystem token isolation.
- **Tiered Cognitive Memory consolidation**: Consolidates episodic short-term memories into semantic long-term knowledge via a background summarization loop, with a fully database-backed SQLite fallback when vector features are disabled.
- **Inter-Agent Communication Protocol (IACP)**: Enables agents to negotiate tasks, delegate sub-tasks, peer-review skills, and transfer operational micro-budgets.
- **Autonomous Browser Sentinel Daemon**: Background idle loop (~25s interval) executing non-intrusive DOM entropy audits, automated client-side health checks, and self-healing with triple circuit breakers (tab visibility, VRAM critical pressure, and pipeline concurrency locks).
- **In-Browser ONNX/WebGPU Inference & DLP Shield**: Zero-cloud in-browser reasoning with quantized 4-bit ONNX models (`SmolLM-360M-Instruct`) via `@huggingface/transformers`, WebGPU hardware acceleration with WASM fallback, explicit WebGPU buffer disposal, and zero-leakage regex DLP pre-flight screening for high-entropy secrets and keys.
- **Autonomous-Agentic Cognition Spine**: Enforces hard pre-turn budget cap checks prior to LLM invocation, single-pass grounded refinement with structured tool diagnostic feedback (`retryable`, `suggested_action`), and balanced-brace function call recovery for open-source models (`<function=...>`, hallucinated brackets/parentheses).
- **Pinned-Tail Context Compactor & Tool Overflow**: Permanently pins the system prompt and the last 3 conversational turns uncompressed while offloading large tool payloads (default `24,000` characters, configurable via `TOOL_OBSERVATION_THRESHOLD_CHARS`) to `.tmp/tool_overflow/tool_output_<timestamp>_<id>.txt` with a disk pointer URI, preserving tool failure visibility verbatim.
- **Lock-Free Atomic Execution Metrics**: Real-time per-mission accounting (turns, token throughput, USD cost, tool failures) via lock-free `AtomicU64` counters, warning operators if summarizations loop ($\ge 3$).
- **Concurrent Edit Conflict Manager & Dependency Guard**: 30-second TTL file write lease locks preventing multi-agent race conditions during concurrent file writes, paired with thread-safe cached cross-platform binary discovery (`git`, `python`, `node`, `docker`, `cargo`).
- **RFC 9457 Problem Details & Auto-Pruning Telemetry**: Standardized error responses (`application/problem+json`) with W3C `traceparent` propagation, alongside a 7-day auto-rotating JSONL telemetry file sink.
- **Clean-Room WASM Pulse Codec & Multi-Agent Starter Kits**: High-efficiency MIT-licensed Postcard pulse serialization (`crates/wasm-codec`) and 4 plug-and-play domain starter kits (`starter_kits/`) covering Customer Success, Explorer Scout, Finance Compliance, and Marketing Growth.
- **Token-Budgeted AST Symbol Context Injection**: Native agent tool (`get_symbol_context`) providing syntax-tree context extraction directly within prompt token limits, eliminating blind edits without blowing token windows.
- **Selective Blast-Radius Test Targeting**: Intelligent test suite selection via `GET /v1/intelligence/impacted-tests` and `get_impacted_tests`, mapping code changes directly to dependent unit/integration tests for sub-second feedback loops.
- **Native Multi-Role ChatMessage Protocol & Ephemeral Caching**: Decouples multi-turn conversation from fragile flat strings using a typed `ChatMessage` (`System`, `User`, `Assistant`, `Tool`) pipeline. Structures Anthropic and Gemini system prompts with ephemeral prompt caching (`cache_control: {"type": "ephemeral"}`), slashing turn input costs by up to 90% and accelerating reasoning.
- **Context Window Token Guard & Overflow Containment**: Evaluates total session tokens via model-aware `TokenizerService`. Emits `AppError::ContextOverflow` (HTTP 413, classified as Repairable/Turn) before dispatch, triggering dynamic context compaction without dropping active mission state.
- **Tool Repetition Loop Guard & Financial Cap Fallbacks**: Tracks consecutive identical `(tool_name, args_hash)` calls, issuing actionable warnings at 3 attempts and deterministically aborting via `RunnerError::RecursionBlocked` at 5. Bounded by a reliable `$10.00` pre-turn budget cap fallback (`DEFAULT_BUDGET_LIMIT_USD`).
- **Deterministic Artifact Verification**: Enforces physical disk existence of all declared files during `complete_mission` before acknowledging completion, preventing premature completion hallucinations.
- **20-Task Ground Truth Evaluation Suite**: Automated benchmark suite (`evals/tasks.json` and `evals/run.py` / `npm run test:evals`) asserting 20 architectural invariants with 100% ground-truth pass rate.
- **Swarm Delegation Cycle & Deadlock Prevention**: Enforces topological BFS acyclicity checks during directive persistence (`save_directive`), rejecting circular agent delegation graphs at the API boundary.
- **Actionable Swarm Topology & Quick Command Bar**: Live active mission graph synthesis with dangling edge filtering and direct directive dispatch directly from the interactive `Swarm_Visualizer` canvas.
- **Shared Tool Cache with Monotonic MTime Invalidation**: In-memory read-only cache with strictly bounded allowlist (`read_file`, `list_files`, etc.), size/mtime freshness checks, and instant mutation invalidation on disk writes or shell execution.
- **DoomLoopDetector with Period-4 Cyclic Cycle Interception**: JSON-normalized SHA-256 tool call hashing detecting multi-step alternating oscillation loops (periods 1 through 4) across agent turns, preventing runaway execution traps.
- **Two-Stage Monologue Compaction**: Active context compaction trimming embedded tool execution logs (>2,000 chars) and dense LLM-driven summarization for turns outside the hot tail.
- **SSRFGuard with Direct IP Resolution (DNS Rebinding Defense)**: Validates public HTTP/HTTPS URLs against comprehensive RFC private, loopback, CGNAT, link-local, and IPv6 unique-local blocks, directly pinning the resolved IP in HTTP transport to defeat Time-Of-Check-Time-Of-Use (TOCTOU) DNS rebinding attacks.
- **SpanWatchdog with Provider-Aware Leaked Span Reaping**: Background telemetry watchdog sweeping open spans with provider-specific TTLs (60s cloud, 300s local Ollama), emitting synthetic timeout events to prevent orphan spans from corrupting mission observability.
- **Mission Benchmark Harness**: 5-scenario reproducible benchmark test harness (`tests/mission_bench/run.py` and `tests/mission_bench/judge.py`) asserting tool caching, loop prevention, monologue compression, SSRF security, and span watchdog timeout tracking.
- **System Event Bus**: Combines Tokio channels with system triggers (file modifications, system load, webhooks) to spawn Continuity Jobs proactively.
- **Git Worktree Sandboxing & Atomic Merge Gate**: Lightweight VCS-level disk isolation (`server-rs/src/adapter/worktree.rs`, `POST /v1/missions/{id}/worktrees/{proposal_id}/merge`) spawning isolated `.tmp/worktrees/<mission_id>` branches (forbidden in Chat/Plan/Safe/SMB planes per FR-11), blocking sensitive/oversized file staging, surfacing unified diffs in `Worktree_Diff_Panel`, and requiring Admin scope + clean working tree + serialized lock before atomic `--no-ff` merge.
- **Command & Governance v2 (Decision-Rich Oversight, Policy-as-Code, Live Steering, CAS Replay, Mandate DoD & Pausable Budget Envelopes)**: Enriches pending HITL cards (`Oversight_Decision_Card`) with unified diff previews, non-blocking Symbol Graph blast radius, impacted tests, mission-scoped capability leases, and steerable rejections; evaluates prioritized declarative `policy_rules` with a zero-side-effect dry-run simulator (`POST /v1/oversight/security/policies/simulate`); steers running agents mid-flight (`POST /v1/agents/{id}/steer`); forks and replays historical CAS checkpoints (`POST /v1/sovereign/missions/{id}/nodes/{node_id}/replay`); gates `complete_mission` behind allowlisted `Mandate.requiredChecks` (`CargoCheck`, `NpmLint`, `NpmTest`, `ParityGuard`, `SecurityScan`) with dossier `mandate_scorecard`; and pauses 100% budget-capped missions for live Admin top-up via `oversight_escalations` (`Escalation_Brief_Panel`).
- **Actor Idle Reaping & Hibernation**: Automated periodic sweep (`server-rs/src/agent/reaper.rs`) transitioning inactive swarm agents (>300s) from idle to suspended/hibernating state, reclaiming Tokio scheduler slots and in-memory caches.
- **Decoupled Background Context Compaction**: Dispatches Tier 1 & Tier 2 context compaction onto background worker tasks (`server-rs/src/agent/context_manager.rs`), eliminating turn latency spikes during operator sessions.
- **Keeps optional heavy features explicit**: vector memory and neural audio are Cargo features, disabled by default for lightweight local builds.

## System At A Glance

```mermaid
flowchart LR
  Dashboard["React + TypeScript Dashboard"] --> API["/v1 REST + WebSocket API"]
  API --> Engine["Rust Axum Engine"]
  Engine --> State["AppState Hubs"]
  State --> DB["SQLite + SQLx Migrations + Durable Steps"]
  State --> Actors["Audit, Memory, Security, Skill Actors"]
  Engine --> Supervisor["OTP Supervisor Tree"]
  Supervisor --> Actors
  Engine --> Orchestration["DAG + Blackboard + Cascade Router"]
  Orchestration --> Gate["Aletheia Verification Gate"]
  Orchestration --> Slicer["Adaptive Context Slicer"]
  Engine --> RAG["Hybrid RAG Triad RRF"]
  RAG --> VectorDB["LanceDB Vector"]
  RAG --> BM25["BM25 Lexical"]
  RAG --> TrustGraph["TrustGraph Entity"]
  Engine --> Workers["Telemetry, Scheduler, Discovery, Reaper"]
  Engine --> MCP["MCP Host + Skill Registry"]
  MCP --> Execution["Python Scripts + JSON Skill Manifests"]
  Dashboard --> BrowserRuntime["Browser Inference + VRAM Monitor"]
```

## Quick Start

Prerequisites:

- **Node.js ≥ 22** and npm compatible with the checked-in `package-lock.json`.
- **Rust 1.99.0+ (2021 edition)** toolchain for `server-rs` and workspace crates.
- **Python 3.10+** for scripts in `execution/`.
- Optional: Ollama or cloud provider API keys for model execution.

Install dependencies:

```bash
npm install
```

Bootstrap local environment config (recommended — generates a 64-hex `NEURAL_TOKEN`, probes Ollama/Docker, and writes a hardened `.env`):

```bash
npm run init
# Non-interactive option:
python execution/tadpole_init.py --non-interactive --preset hybrid
```

Or configure `.env` manually from `.env.example`:

```bash
cp .env.example .env
```

```ini
NEURAL_TOKEN=your-secret-token

# Skill Execution Sandboxing (Default-deny bare host execution)
USE_SANDBOX_DOCKER=true          # Recommended: containerized execution
# USE_SANDBOX_WASM=true          # Alternative: Wasmtime sandbox
# ALLOW_HOST_SKILL_EXECUTION=true # Explicitly permit unsandboxed host fallback
```

Start the Rust engine (runs via `scripts/cargo_runner.cjs`, automatically handling Windows `RUSTC_WRAPPER` normalization):

```bash
npm run engine
```

Start the dashboard in a second terminal:

```bash
npm run dev
```

Open:

- Dashboard: `http://localhost:5173` (fresh installs launch the 4-step **First-Run Setup Wizard** in 6-view **Focus Mode**; press `Ctrl+Shift+E` anytime for all 18 **Expert Mode** views)
- Engine health: `http://127.0.0.1:8000/v1/engine/health` (full diagnostics on loopback; minimal heartbeat to non-loopback peers)
- Readiness probe: `POST /v1/benchmarks/readiness`

On Windows, these helpers wrap the same flow:

- `start_AA_tadpole.bat`
- `start_backend.bat`
- `start_frontend.bat`
- `stop_AA_tadpole.bat`

To run the containerized stack (Engine + Prometheus + Grafana + Jaeger):

```bash
docker compose up --build -d
```

## Architecture

Autonomous Agentic Tadpole has six practical runtime layers.

| Layer | Code | Responsibility |
| --- | --- | --- |
| Interface | `src/` | Dashboard shell, pages, stores, services, Browser Sentinel & DLP Shield, browser monitoring, provider sync, detached views |
| Engine | `server-rs/src/` | Axum routes, AppState, actors, middleware, telemetry, agent runner, security, startup workers |
| Token & Context | `server-rs/src/agent/tokenizer.rs`, `server-rs/src/agent/context_manager.rs`, `server-rs/src/agent/context_slicer.rs` | Model-aware BPE counting (< 1µs), 2-Tier compression, adaptive 3-zone context slicing |
| Supervision & Durability | `server-rs/src/system/actors/supervisor.rs`, `server-rs/src/agent/durable.rs` | OTP supervision tree, crash-resilient step memoization |
| Swarm Orchestration | `server-rs/src/agent/dag.rs`, `server-rs/src/agent/blackboard.rs`, `server-rs/src/agent/cascade_router.rs`, `server-rs/src/agent/verification_gate.rs` | DAG parallelism, shared blackboard, tiered model routing, zero-trust verification |
| Execution | `execution/` | Python tools, MCP server, JSON skill definitions, verification scripts, modular skill framework |

The engine boot path starts in `server-rs/src/main.rs`, initializes environment and tracing, creates `AppState`, starts background workers, spawns system actors under the OTP supervisor tree, launches the orchestrator, and binds Axum on `127.0.0.1:8000` unless configured otherwise.

`server-rs/src/router.rs` assembles all `/v1` API routes. The public engine health route (`GET /v1/engine/health`) remains open; management routes and WebSocket streams require authentication (`Authorization: Bearer <NEURAL_TOKEN>` or `Sec-WebSocket-Protocol: bearer.<token>`). When `dist/` exists, the same Rust process serves the built React app with SPA fallback.

## Repository Map

| Path | Purpose |
| --- | --- |
| `src/` | React dashboard, stores, hooks, components, services, contracts, pages, tests |
| `server-rs/src/` | Rust API, agent runner, AppState hubs, actors, middleware, routes, telemetry, security — organized in **Rust 2018 sibling-module layout** (`<module>.rs` + `<module>/*.rs` + `<module>/tests.rs`) preserving static-guard path contracts |
| `server-rs/migrations/` | 48 SQLite schema migrations |
| `server-rs/tests/` | Rust integration test crates (`hardening_remediation`, `intelligence_routes`, `orchestration_e2e`) |
| `execution/` | Python execution layer, MCP host, JSON skill manifests, `execution/api_reference/` modular OpenAPI generator, `execution/skills/` (canonical home for all 16 consolidated skill audit/validation scripts, with fail-closed forwarding stubs in `.agent/skills/`), and sovereign guards (`parity_guard.py`, `verify_ai_context.py`, `nexus_adversarial_guard.py`, `security_scan.py`) |
| `execution/core/` | Modular skill framework foundation |
| `directives/` | Governance, identity, orchestration, and provider operating instructions |
| `docs/` | Architecture, operations, API reference, OpenAPI, ADRs, VitePress site, and security docs |
| `wiki/` | 10 developer and operator wiki guides (`wiki/Home.md`) |
| `monitoring/` | Prometheus alert rules (`monitoring/alerts.yml`) and pre-built Grafana dashboard |
| `data/` | Local runtime data (initialized on first boot with SQLite database `tadpole.db` and agent/model seed configs) |
| `crates/` | Workspace crates: domain DTOs & canonical `crates/tadpole-types/src/capability_patterns.json` (`crates/tadpole-types`), AST/graph intelligence (`crates/tadpole-intelligence`), WASM binary pulse codec (`crates/wasm-codec`), Rust AST guard (`crates/tadpole-guard`), and `.gitleaks.toml`-backed secret scanner (`crates/tadpole-sec`) |
| `starter_kits/` | 4 ready-to-deploy multi-agent swarms and domain workflows (`customer_success`, `explorer_scout`, `finance_compliance`, `marketing_growth`) |
| `scripts/` | Cargo runner (`scripts/cargo_runner.cjs`), deployment/rollback scripts, database backup/recovery, and persistence verification utilities |
| `dist/` | Production dashboard build served by the Rust engine |
| `tests/` | Shared test setup (`tests/setup.ts`), Playwright E2E (`tests/e2e/`), 12 executable invariant gates / 50 tests (`tests/invariants/`), 16 Python unit test modules / 85 tests (`tests/unit/`), and 5-scenario mission benchmark harness (`tests/mission_bench/`) |

## Dashboard Surface

Navigation is defined in `src/constants/routes.ts`.

| URL | View |
| --- | --- |
| `/dashboard` | Operations dashboard |
| `/org-chart` | Hierarchy |
| `/standups` | Standups |
| `/workspaces` | Workspaces |
| `/missions` | Missions |
| `/models` | Model manager |
| `/agents` | Agent manager |
| `/engine` | Engine dashboard |
| `/oversight` | Oversight |
| `/skills` | Skills |
| `/benchmarks` | Benchmarks |
| `/scheduled-jobs` | Jobs |
| `/infra/model-store` | Intelligence store |
| `/docs` | Documentation |
| `/settings` | Settings |
| `/store` | Template store |
| `/security` | Security |
| `/governance` | Governance |

Detached windows are available at `/detached-view`, `/detached/swarm-pulse`, and `/detached/chat`.

## API

The Rust engine binds to `127.0.0.1:8000` by default and exposes **156 routes** across `/v1`, `/health`, and `/metrics` (auto-synchronized with `docs/openapi.yaml` and `docs/API_REFERENCE.md` via `npm run docs:api`).

Public routes:

| Method | Route | Purpose |
| --- | --- | --- |
| `GET` | `/health` | Engine health check (full diagnostics on loopback, minimal heartbeat to non-loopback peers) |
| `GET` | `/v1/engine/health` | Engine health check (same loopback-aware diagnostics, 3s cache) |

Protected route groups and WebSocket streams (enforcing tiered `ReadOnly` / `Operator` / `Admin` RBAC via `server-rs/src/middleware/auth.rs`):

| Prefix / Route | Purpose |
| --- | --- |
| `/metrics` | Prometheus metrics scrape endpoint (`Authorization: Bearer <token>`) |
| `/v1/engine/ws` | Live mission telemetry WebSocket stream (`Sec-WebSocket-Protocol: bearer.<token>`) |
| `/v1/engine/live-voice` | Live voice audio WebSocket stream (`Sec-WebSocket-Protocol: bearer.<token>`) |
| `/v1/agents` | Agent CRUD, graph, tasks, pause/resume, live mid-flight steering (`steer`), memory, ledger, claims, receipts |
| `/v1/a2a` | Agent-to-Agent Two-Phase Commit (2PC) budget transfer ledger (`prepare`, `commit`, `rollback`) |
| `/v1/oversight` | Decisions, governance settings, ledger, quotas, audit trail, health, declarative `policy-rules` (`Admin`) + dry-run `policies/simulate` (`ReadOnly`+), structured `escalations` (`Admin` `top_up_budget`), token burn |
| `/v1/infra` | Node discovery and infrastructure nodes |
| `/v1/model-manager` | Providers, models, catalog, pulls, provider tests (`Admin` mutations) |
| `/v1/skills` | Skill manifests, MCP tools, imports, promotion, scripts, workflows, hooks (`Admin` mutations & MCP execute) |
| `/v1/benchmarks` | Benchmark definitions, runs, history, and 4-probe Overlord Readiness check (`/v1/benchmarks/readiness`) |
| `/v1/continuity` | Scheduled jobs (`cron 0.18` + `jiff` UTC, fail-closed `metadata`) and workflows (`Admin` mutations; `404`/`409` relational errors) |
| `/v1/docs` | Knowledge docs and operations manual |
| `/v1/system` | Compute profile and system introspection |
| `/v1/governance` | Blueprints (`Admin` mutations) and sovereign manifest |
| `/v1/sovereign` | Mission session tree, branch state, revert, and historical CAS checkpoint `replay` |
| `/v1/cas` | Lean read-only file revision history for diff observability |
| `/v1/missions` | Mission run catalog, cryptographic flight dossier (`mandate_scorecard`), retention pinning, and isolated Git `worktrees` (`Admin` `merge`, `Operator` `discard`) |
| `/v1/intelligence` | High-fidelity symbol graph (`graph`, `Admin`-gated `graph/rebuild`), clamped `blast-radius`, budgeted `resolve`, and `impacted-tests` |
| `/v1/knowledge` | Sovereign knowledge base nodes, edges, peers, and synthesis |
| `/v1/iacp` | Inter-Agent Communication Protocol (negotiate, hire) |
| `/v1/search/memory` | Global memory search |
| `/v1/memory/search/bm25` | High-speed BM25 lexical repository and doc search |
| `/v1/memory/search/hybrid` | Hybrid RAG Triad RRF fusion (Vector + BM25 + TrustGraph) |
| `/v1/env-schema` | Runtime environment schema |
| `/v1/engine/*` | Deploy, pre-PR, kill, shutdown (`Admin`), audio capabilities, transcribe, speak, template catalog/install/uninstall |
| `/v1/api/pull` | Authenticated Ollama model pull proxy (`Admin`) |
| `/v1/mcp/*` | MCP SSE and message bridge (`Admin` on `/v1/mcp/message`) |

Protected routes require:

```http
Authorization: Bearer <NEURAL_TOKEN>
```

For WebSocket connections (`/v1/engine/ws`, `/v1/engine/live-voice`), pass the token via the subprotocol header:

```http
Sec-WebSocket-Protocol: bearer.<NEURAL_TOKEN>
```

BM25 lexical search (`/v1/memory/search/bm25`), TrustGraph entity traversal, and SQLite fallback memories (`/v1/agents/{id}/memories`, `/v1/search/memory`) are active by default. Semantic vector k-NN search (`GET /v1/knowledge/search`) and LanceDB embeddings are disabled at compile time (`405 Method Not Allowed` via `DELETE /{id}`) unless the Rust `vector-memory` Cargo feature is enabled.

## Scripts

| Command | Purpose |
| --- | --- |
| `npm run init` | Secret-safe Day-1 workspace bootstrapper (`execution/tadpole_init.py`) |
| `npm run dev` | Start Vite on port 5173 |
| `npm run engine` | Run the Rust engine via `scripts/cargo_runner.cjs` |
| `npm run build` | Type-check and build the frontend |
| `npm run lint` | Run ESLint |
| `npm run typecheck:ts7` | Type-check frontend with TypeScript 7 compiler |
| `npm run test` | Run Vitest |
| `npm run test:invariants` | Run executable system invariant gates in `tests/invariants/` |
| `npm run test:evals` | Run 20-task ground truth architectural evaluation benchmark suite |
| `npm run test:coverage` | Run Vitest with coverage |
| `npm run test:e2e` | Run Playwright end-to-end suite |
| `npm run test:py` | Run Python unit tests in `tests/unit/` |
| `npm run test:rust` | Run backend Rust engine test suite via Cargo |
| `npm run test:wasm` | Run WASM codec test suites |
| `npm run wasm:build` | Build WASM binary package with wasm-pack |
| `npm run preview` | Preview the Vite build |
| `npm run docs:api` | Regenerate `docs/openapi.yaml` and `docs/API_REFERENCE.md` via `execution/api_reference/` |
| `npm run docs:parity` | Run documentation/API/version parity checks |
| `npm run db:backup` | Hot backup SQLite database via WAL-safe connection `.backup()` API |
| `npm run db:restore` | Restore SQLite database with SHA-256 verification |
| `npm run audit:sovereign` | Run 7-pillar sovereign security, memory, and AST audit |
| `npm run context:verify` | Verify AI assist tags (`@docs`) across entire repository |
| `npm run tauri:dev` | Start Tauri dev mode |
| `npm run tauri:build` | Build Tauri app |
| `npm run tauri:icon` | Generate Tauri application icon assets |
| `npm run deploy:linuxlite66` | Deploy bundle to Linux Lite target host (`scripts/deploy-linuxlite.ps1`) |
| `npm run docs:dev` | Start VitePress docs |
| `npm run docs:build` | Build VitePress docs |
| `npm run docs:preview` | Preview built docs |
| `npm run version:sync` | Sync `version.json` into manifests and docs |

## Configuration

Common environment variables:

| Variable | Default | Purpose |
| --- | --- | --- |
| `NEURAL_TOKEN` | Required | Bearer token for protected API routes (`Operator` scope when `NEURAL_TOKEN_ADMIN` is set; `Admin` fallback otherwise for local dev) |
| `NEURAL_TOKEN_ADMIN` | Optional | Dedicated Admin-scope token required for destructive host, deploy, policy, worktree-merge, graph-rebuild, continuity, and script-mutation routes |
| `NEURAL_TOKEN_READONLY` | Optional | Read-only scope token restricted to `GET`/`HEAD` observability endpoints and dry-run policy simulation |
| `NEURAL_TOKEN_OLD` | Optional | Previous token kept valid only during the bounded rotation grace window |
| `NEURAL_TOKEN_NEW` | Optional | Replacement token staged during rotation grace window |
| `NEURAL_TOKEN_ROTATED_AT` | Optional | Unix epoch timestamp (`u64` seconds) marking rotation start (fail-closed if unset or expired) |
| `NEURAL_TOKEN_GRACE_SECS` | `3600` | Grace window length in seconds during which `NEURAL_TOKEN_OLD` remains valid |
| `NEURAL_ENGINE_ACCESS_TOKEN` | Required alternative | Alternate auth token accepted by the engine |
| `ALLOWED_ORIGINS` | Local dev origins | Comma-separated origin allow-list; use `*` only for wildcard troubleshooting with credentials disabled |
| `PORT` | `8000` | Engine port |
| `BIND_ADDRESS` | `127.0.0.1` | Engine bind address |
| `STATIC_DIR` | `dist` | Production static asset directory |
| `WORKSPACE_ROOT` | Current directory | Base path for data, scripts, skills, and panic logs |
| `DATABASE_URL` | `sqlite:<workspace>/data/tadpole.db` | SQLx database URL |
| `RESOURCE_ROOT` | Optional | Static/model resource root |
| `HEARTBEAT_INTERVAL_SECS` | `3` | Engine health heartbeat cadence |
| `SKIP_DB_SEED` | `false` | Skip baseline database seeding |
| `PRIVACY_MODE` | `false` (`true` in `.env.example`) | Restrict execution toward local-only providers (zero-trust sovereign mode) |
| `AUTO_APPROVE_SAFE_SKILLS` | `false` | When `false`, enforces human oversight for all skill executions |
| `ALLOW_HOST_SKILL_EXECUTION` | `false` | When `false`, denies bare-metal host execution if container sandboxes are unavailable |
| `USE_SANDBOX_DOCKER` | `false` | Run dynamic agent skills in isolated Docker micro-containers |
| `USE_SANDBOX_WASM` | `false` | Run dynamic agent skills in isolated WebAssembly (Wasmtime) sandboxes |
| `TADPOLE_ALLOW_LOCAL_HTTP` | unset | Allows insecure local HTTP model-provider calls when set |
| `TADPOLE_NULL_PROVIDERS` | unset | Forces null providers for tests and integration runs |
| `DISABLE_TELEMETRY` | `false` | Disables OpenTelemetry stdout exporter when `true` |
| `TOKIO_WORKER_THREADS` | available CPUs (min 4) | Tokio async runtime worker threads count |
| `TOKIO_MAX_BLOCKING_THREADS` | `32` | Tokio max blocking threads for blocking tasks |
| `TOKIO_THREAD_STACK_SIZE_MB` | `4` | Stack size per worker thread in MB |

Provider keys and local inference settings supported by `.env.example`:

- `OPENAI_API_KEY`
- `ANTHROPIC_API_KEY`
- `GOOGLE_API_KEY`
- `GROQ_API_KEY`
- `DEEPSEEK_API_KEY`
- `INCEPTION_API_KEY`
- `REPLICATE_API_KEY`
- `OLLAMA_HOST` (`http://localhost:11434`), `OLLAMA_MODEL` (`gemma4:e4b`), `INFERENCE_CONCURRENCY` (`4`)

## Production Build

Build frontend assets:

```bash
npm run build
```

Start the engine:

```bash
npm run engine
```

If `dist/` exists, the Rust router serves it automatically and falls back to `dist/index.html` for dashboard routes.

Override the static asset directory:

```ini
STATIC_DIR=dist
```

## Optional Rust Features

Default Cargo features are intentionally empty to keep local Windows and lightweight machines from pulling in heavy native dependencies.

Enable vector memory:

```bash
cargo run --manifest-path server-rs/Cargo.toml --features vector-memory
```

Enable neural audio:

```bash
cargo run --manifest-path server-rs/Cargo.toml --features neural-audio
```

Enable both:

```bash
cargo run --manifest-path server-rs/Cargo.toml --features vector-memory,neural-audio
```

## Data And Persistence

- Default database: `data/tadpole.db`.
- Rust migrations: `server-rs/migrations/`.
- Agent data is loaded from SQLite and related registry files under the workspace data directory.
- Provider and model registries are persisted on graceful shutdown by `AppState`.
- Panic diagnostics are written to `sidecar_panic.log` under `WORKSPACE_ROOT` when possible.

## Verification

Frontend invariants, type-check, lint, unit tests, and production build:

```bash
npm run test:invariants
npx tsc -b && npm run lint && npm run test && npm run build
```

Rust workspace tests, WASM codec tests, and Clippy (`-D warnings`):

```bash
npm run test:rust
npm run test:wasm
node scripts/cargo_runner.cjs test -p tadpole-types -p tadpole-intelligence -p tadpole-guard -p tadpole-sec
node scripts/cargo_runner.cjs clippy --manifest-path server-rs/Cargo.toml -- -D warnings
```

Python unit tests, sovereign guards, and OpenAPI parity:

```bash
npm run test:py
python execution/parity_guard.py
python execution/verify_ai_context.py .
python execution/nexus_adversarial_guard.py
python execution/security_scan.py
python execution/sync_version.py
npm run docs:api && git diff --exit-code docs/openapi.yaml docs/API_REFERENCE.md
```

Additional audit orchestrators:

- `execution/verify_all.py`
- `execution/sovereign_audit.py`

## Documentation

| Document | Path |
| --- | --- |
| Architecture | `docs/ARCHITECTURE.md` |
| Operations | `docs/OPERATIONS_MANUAL.md` |
| API reference | `docs/API_REFERENCE.md` |
| OpenAPI | `docs/openapi.yaml` |
| Security | `docs/SECURITY.md` |
| Capacity planning | `docs/CAPACITY_PLANNING.md` |
| Data retention | `docs/DATA_RETENTION.md` |
| Runbook index | `docs/RUNBOOK_INDEX.md` |
| UI design system | `docs/design.md` |
| Contributing | `docs/CONTRIBUTING.md` |
| System map | `SYSTEM_MAP.md` |

## 📚 Wiki

The `wiki/` directory contains 10 synchronized knowledge-base guides for developers and operators:

| Page | Description |
|------|-------------|
| [🏠 Home](wiki/Home.md) | Overview, system diagram, quick-start TL;DR |
| [🚀 Getting Started](wiki/Getting-Started.md) | Prerequisites, `npm run init`, first run, Windows shortcuts |
| [🏗️ Architecture](wiki/Architecture.md) | Engine boot, AppState hubs, router stack, agent pipeline, sibling-module repo map |
| [📡 API Reference](wiki/API-Reference.md) | REST/WebSocket endpoint catalog, health & RFC 9457 schemas (156 routes across `/v1`, `/health`, `/metrics`) |
| [⚙️ Configuration](wiki/Configuration.md) | Every env var, Cargo feature flag, workspace dependency policy, and provider key |
| [🔐 Security Model](wiki/Security-Model.md) | Tiered RBAC, token rotation, MCP & skill sandboxing, audit trail, budget guard |
| [🏥 Operations Manual](wiki/Operations-Manual.md) | Backup/restore, token rotation runbook, Grafana, GDPR cascade delete, shutdown |
| [🧪 Testing Guide](wiki/Testing-Guide.md) | Rust/Python/React/Invariant test suites, CI workflow matrix, common pitfalls |
| [💻 Development Guide](wiki/Development-Guide.md) | Local dev setup, Rust 2018 sibling-module conventions, adding endpoints/skills, migrations |
| [🔧 Troubleshooting](wiki/Troubleshooting.md) | Common engine, RBAC scope, cron, Windows Cargo, and sovereign guard issues with step-by-step fixes |

## Recent Upgrades (v1.1.59) — Dual-Plane Sovereign Hierarchy & Autonomous Sentinel Hardening

### 🏛️ Sovereign Dual-Plane Architecture & FR-11 Firewall
- **Dual-Plane Sovereign Hierarchy** (`directives/IDENTITY.md`): Strictly partitions operational authority into **Plane 1** (Sovereign Codebase Lifecycle Engine — recursively operates, diagnoses, fixes, and maintains the codebase) and **Plane 2** (Company-Agnostic SMB AI Digital Twin — provides brand voice, customer workflows, and messy data ingestion without tenant PII leakage into engine source code).
- **FR-11 Permission Firewall** (`server-rs/src/agent/runner/tools/security.rs`, `server-rs/src/agent/types/mod.rs`): Enforces zero-trust execution boundaries. Agents operating under Plane 2 (`SmbDigitalTwin`) are strictly prohibited from host shell tool execution (`execute_shell`, `run_command`, `terminal`) and prohibited from mutating engine codebase paths (`server-rs/`, `src/`, `execution/`, `directives/`, `.agent/`).

### 🛡️ Swarm Execution & Token Safeguards
- **24KB Tool Observation Compactor** (`server-rs/src/agent/runner/turn_compactor.rs`, `server-rs/src/agent/runner/intelligence/mod.rs`): Automatically bounds inline tool observations. Outputs exceeding 24KB (24,000 characters) are flushed to `.tmp/tool_overflow/` with safe UTF-8 codepoint boundary slicing, preserving a 300-character preview and exact file reference pointer to eliminate context window overflow crashes.
- **Sliding-Window Cyclic Loop Detector** (`server-rs/src/agent/runner/loop_detector.rs`): `DoomLoopDetector` tracks a 16-signature history of SHA-256 normalized tool calls across periods 1 to 4. Features a 2-stage defensive circuit breaker: `LoopCheckResult::Warning` injects steering advisories, and `LoopCheckResult::Terminal` immediately halts repetitive execution loops to prevent runaway token exhaustion.
- **Pre-Commit UI Quality Guard** (`execution/ui_quality_guard.py`): Static zero-dependency pre-commit scanner auditing frontend TSX components (plus `.ts` hooks/services) against `docs/design.md` contracts (pure black avoidance, untinted grays, low-contrast badge text, missing button/SVG `aria-label` accessibility, card inception, blocking browser dialogs, and modal `role="dialog"` / `aria-modal="true"` compliance).

### 🔍 Error Reporting & Telemetry Resilience
- **Persistent Telemetry Event Bridging** (`server-rs/src/telemetry/mod.rs`, `server-rs/src/telemetry/bridge.rs`): `TelemetryLayer::on_event` broadcasts structured `trace:event` signals to `TELEMETRY_TX`, which persists error events to SQLite `mission_logs`.
- **Trace Status Immutability** (`src/stores/trace_store.ts`): Hardened span lifecycle handling to ensure error spans remain marked as `status: 'error'` when closed.
- **WAL Concurrency Lock Timeout** (`execution/mission_diagnose.py`, `execution/verify_telemetry.py`): Added 30.0-second SQLite timeout and `PRAGMA busy_timeout = 30000;` preventing lock contention with active server writers during diagnostic scans.

### 🧩 Modular Engine Architecture & Kernel Concurrency Hardening
- **Monolith Decomposition & Sibling-Module Layout**: Decomposed legacy monoliths into cohesive sub-packages: `server-rs/src/routes/oversight/` (10 modules), `server-rs/src/routes/templates/` (8 modules), `server-rs/src/routes/missions/` (9 modules), `server-rs/src/routes/model_manager/` (4 modules), `server-rs/src/agent/runner/synthesis/` (7 modules), `server-rs/src/agent/runner/intelligence/` (5 modules), `server-rs/src/agent/runner/tools/` (14 modules), `server-rs/src/agent/mcp/` (9 modules), `src/logic/commands/` (4 modules incl. tests), `src/components/oversight/` (10 components/hooks/tests), and `src/components/settings/` (`Settings_Primitives`, `Settings_Sections`, `settings_helpers`). Extended further with Rust 2018 sibling-module splits across `server-rs/src/agent/runner/mission_tools.rs`, `server-rs/src/state/boot.rs`, `server-rs/src/routes/agent.rs`, `server-rs/src/routes/audio.rs`, `server-rs/src/agent/persistence.rs`, `server-rs/src/routes/memory.rs`, `server-rs/src/utils/security.rs`, and `server-rs/src/agent/runner/mod.rs`, plus 10 extracted sibling `<module>/tests.rs` modules (`scheduler`, `error`, `parser`, `mission`, `runner`, `routes/{agent,audio,memory,skills}`, `utils/security`).
- **Python Layer Consolidation & Modular API Generator**: Consolidated 16 drifted skill scripts onto canonical `execution/skills/` with fail-closed `.agent/skills/` dynamic-import stubs, zero `shell=True` subprocess invocations (`execution/skills/lint-and-validate/scripts/lint_runner.py`, `execution/skills/testing-patterns/scripts/test_runner.py`), and regression tests (`tests/unit/test_skill_forwarding_stubs.py`); modularized `execution/generate_api_reference.py` into `execution/api_reference/`; purged 55 dead knowledge sidecars and deduplicated `crates/tadpole-types/src/capability_patterns.json`.
- **Dependency, Scheduling & RBAC Hardening**: Upgraded workspace dependencies (`libsqlite3-sys 0.40` resolving `RUSTSEC-2026-0459`, `minimatch ^11.0.33`, `cron 0.18` + `jiff 1.2` UTC scheduling, unified `.github/dependabot.yml` Cargo workspace root `/`), gated `POST /v1/intelligence/graph/rebuild` behind `Admin` scope, enforced fail-closed object `metadata` and `BEGIN IMMEDIATE` live DB re-reads in continuity scheduling, and expanded `execution/nexus_adversarial_guard.py` + `execution/security_scan.py` to cover sibling Rust modules.
- **Convoy-Free Agent Persistence** (`server-rs/src/state/persist.rs`): Replaced global 64-stripe mutex lock acquisition with lock-free `DashMap` snapshotting during 30-second periodic flushes, eliminating swarm-wide convoy stalling while preserving SQLite OCC safety (`WHERE agents.id = excluded.id AND agents.version = ?`).
- **Zeroized Thread-Safe Key Management** (`server-rs/src/security/audit.rs`): Removed process-level `std::env::set_var` key exports, preventing multi-threaded libc memory races and eliminating Ed25519 private key leakage to child subprocesses and `/proc/self/environ`.
- **Bounded AST Traversal Ceilings & Cooperative Cancellation** (`crates/tadpole-intelligence/src/graph/engine/analysis.rs`, `server-rs/src/intelligence/service.rs`): Implemented cooperative `AtomicBool` cancellation and traversal step ceilings (`MAX_TRAVERSAL_STEPS`) in BFS blast radius analysis, preventing CPU runaway and thread pool starvation in Tokio `spawn_blocking` workers during dense graph traversals.
- **Workspace Build Acceleration (`Cargo.toml`, `crates/tadpole-types/`, `crates/tadpole-intelligence/`)**: Extracted pure domain DTOs and the Tree-sitter/`petgraph` intelligence engine into cached workspace crates and tuned `[profile.dev]`/`[profile.test]` (`opt-level = 0`, `debug = "line-tables-only"`) for rapid incremental dev iteration.
- **Overlord 10/10 Command & Day-1 Onboarding (`execution/tadpole_init.py`, `src/components/onboarding/FirstRun_Wizard.tsx`, `src/components/layout/Overlord_Inbox_Bar.tsx`, `src/components/model/Readiness_Card.tsx`)**: Added `npm run init` secret-safe bootstrapping, 4-step First-Run Wizard, progressive Focus (6-view) vs Expert (18-view) cockpit (`Ctrl+Shift+E`), keyboard-first Oversight Inbox (`j`/`k`/`a`/`r`/`g`/`Shift+A` low-risk batch approve) with live WebSocket push, tiered `OperatorScope` RBAC (`NEURAL_TOKEN_ADMIN`/`NEURAL_TOKEN_READONLY`), and native `POST /v1/benchmarks/readiness` pre-flight scoring.

## Previous Upgrades (v1.1.58) — Next-Gen Orchestration Engine

### ⚡ Kernel Foundation (Phases 1–3)
- **OTP Actor Supervision Tree** (`server-rs/src/system/actors/supervisor.rs`): Erlang/OTP-style supervision engine supporting `OneForOne` (restart individual) and `OneForAll` (cascade restart all siblings) strategies, `AbortHandle` deterministic hard shutdown, stability-based exponential backoff with auto-reset, and lockless `DashMap` child registry.
- **Hybrid RAG Triad Fusion** (`server-rs/src/services/rag_fusion.rs`): Reciprocal Rank Fusion (RRF) combining LanceDB Vector (w=0.40), BM25 Lexical (w=0.35), and TrustGraph Entity (w=0.25) with deduplication and multi-engine intersection boosting. Exposed via `GET /v1/memory/search/hybrid`.
- **Durable Workflow Step Memoization** (`server-rs/src/agent/durable.rs`): SQLite-native crash-resilient execution engine. Completed workflow steps are SHA-256 hashed and cached; on engine restart, previously completed steps are fast-forwarded from SQLite with zero token waste. Mutation-aware: automatically re-executes when input parameters change.

### 🧠 Swarm Orchestration & Telemetry (Upgrades 1–7)
- **Zero-Turn Socratic Context Contracts** (`server-rs/src/agent/socratic.rs`): Deterministic 4-Pillar envelope auto-injection (Scope, Performance Threshold, Architecture Mode, Pre-Cleared Failure Policies) with typed `BlastRadiusLevel` (Level1ReadOnly, Level2WorkspaceLocal, Level3SystemWide), configurable policy profiles (`SocraticDefaults`), micro-cent budget precision (`budget_cents_cap`), and zero-allocation `Cow<'a, str>` prompt injection to eliminate conversational permission stalling in autonomous agent swarms.
- **Dynamic Swarm Pulse Telemetry & Edge Hierarchy** (`server-rs/src/telemetry/pulse.rs`): Real-time MessagePack pulse stream calculating dynamic node progress (`progress: f32`) from agent reasoning turns/lifecycle and auto-constructing parent-child hierarchical edge connections (`PulseConnection`) from `parent_agent_id` or `lead_agent_id`.
- **Recursion-Safe Tiered Recruitment & Synthesis Window Guard** (`server-rs/src/agent/runner/swarm/mod.rs`): Multi-tier recruitment (User Specialist $\rightarrow$ AI Pool $\rightarrow$ Keyword Fabrication) with lineage checks (`ctx.lineage.contains(&sub_agent_id)`), dynamic `active_model_slot` resolution from agent config, and safe UTF-8 synthesis context truncation (`MAX_SYNTHESIS_PAYLOAD_CHARS`) to prevent context overflows.
- **Local-First Model Slot Optimizer** (`execution/optimize_local_slot_routing.py`): Deterministic Layer 3 utility auditing installed Ollama models and non-destructively configuring Slot 1 (Strategic Lead Reasoning) and Slot 2 (Fast Sub-Worker Execution) compliant with `.env` `PRIVACY_MODE`.
- **Shared Mission Blackboard** (`server-rs/src/agent/blackboard.rs`): High-performance thread-safe in-memory scratchpad (`DashMap` + `Arc<BlackboardEntry>`) for multi-agent data exchange, replacing large prompt string passing with lightweight O(1) key pointers. UTF-8 safe truncation and generic tag filtering.
- **Dynamic DAG Task Engine** (`server-rs/src/agent/dag.rs`): Directed task dependency graph built on `petgraph::StableDiGraph` with topological cycle rejection, parallel ready-queue extraction, state transition validation, and deadlock-free failure cascading via BFS `Skipped` propagation.
- **Tiered Model Cascade Router** (`server-rs/src/agent/cascade_router.rs`): Dynamic turn routing between Tier 1 Fast (Ollama/Groq/Gemini Flash) and Tier 2 Frontier Reasoning (Gemini Pro/Claude/GPT-4o). Externalized `critical_keywords` in `CascadePolicy`. Capability-aware error escalation (skips auth errors, escalates on JSON/format failures). Structured `RoutingDecision` return type.
- **Aletheia Verification Gate** (`server-rs/src/agent/verification_gate.rs`): Zero-trust Generator→Verifier triad for high-impact mutations. O(1) `HashSet` sensitive skill gating, independent Verifier blast-radius evaluation (mitigates the "Honesty Problem" of generator self-reporting), and calibrated threshold (default: 15 symbols).
- **Adaptive Context Slicer** (`server-rs/src/agent/context_slicer.rs`): Cognitive 3-zone prompt assembly (Pinned Anchors, `<grounded_context>` XML RAG, Sliding Active Window) with strict `tiktoken` BPE token budget enforcement and pre-allocated heap buffers via `std::fmt::Write`.

### 🔒 Security & Credential Management
- **Zero-Downtime Token Rotation**: Auth middleware now supports dual-token validation via `NEURAL_TOKEN_OLD` / `NEURAL_TOKEN_NEW` env vars, enabling safe production token rotation with a configurable grace window. Documented in `docs/SECURITY.md`.
- **MCP Subprocess Sandboxing**: Hardened `execution/tadpole_mcp_server.py` with `asyncio.create_subprocess_exec` (no `shell=True`), `shlex`-based command splitting, an environment variable allowlist (`_ALLOWED_ENV_VARS`), JSON Schema input validation, hard 30-second execution timeout, and `resource.setrlimit` CPU/memory constraints on Linux/Docker.

### 🧠 Graph Engine & Oversight Hardening
- **Lock-Free Concurrent Graph Engine**: Replaced `parking_lot::RwLock` with lock-free concurrent access via `arc_swap::ArcSwap` in `ResourceHub` to guarantee non-blocking reads during background graph rebuilds.
- **Path Traversal Hardening & Error Segregation**: Tightened `/v1/intelligence/blast-radius` and `/v1/intelligence/resolve` to validate input paths unconditionally. Missing paths return `404 Not Found` (`IntelPathUnknown`), whereas path boundary violations (like directory traversal attempts) return `403 Forbidden` (`Forbidden`).
- **Oversight Ledger Pagination Fix**: Resolved a critical double-pagination bug in `/v1/oversight/ledger` and `/v1/oversight/security/audit-trail` that capped the approved card count in the dashboard at 100 entries.
- **SHA-256 Hashing for Code Review Graph**: Replaced MD5 hashing with SHA-256 in `graph_store::scan_files::file_hash` and bumped the schema version to 10 with a dual-write `file_hash_sha256` migration window.
- **Git Resolution at Boot**: Cached `git` executable absolute path at boot via `which` to ensure hermetic and safe execution of sub-processes.
- **Axum Request Limit**: Enforces a hardened global 256 KiB default request limit in `server-rs/src/router.rs` (`DefaultBodyLimit::max(256 * 1024)`) with scoped overrides for `/v1/skills` (2 MiB), `/v1/engine/*` (10 MiB), and `/v1/engine/transcribe` (26 MiB) to accommodate large payloads while preventing Denial-of-Service attacks.
- **Robustness Cap Warning and Truncation**: Demoted `MAX_NODES` and `MAX_EDGES` exceeding checks from fatal errors to early-termination warning logs, leaving the previous graph intact, and resolved workspace-wide file bloat via `MAX_DISCOVERED_FILES` truncation.

### 🗄️ Database Reliability
- **Hot SQLite Backup & Restore**: Added `execution/backup_sqlite.py` and `execution/restore_sqlite.py` with WAL-safe online backups (`.backup()` API), SHA-256 integrity hashing, and `PRAGMA integrity_check` verification.
- **DB helper API in Rust**: Added `run_backup()` and `check_integrity()` helpers to `server-rs/src/db/init.rs` for programmatic backup orchestration.
- **Durable Workflow Migration**: Added `server-rs/migrations/20260822000100_durable_workflows.sql` for step memoization table.

### 📊 Observability & Health
- **Extended Health Endpoint**: `GET /v1/engine/health` now returns structured `database` (WAL size, pool stats), `budget` (spend, limit), `swarm` (agent count, status), and `uptime_seconds` fields.
- **Monitoring Dashboards**: Added `monitoring/alerts.yml` (Prometheus alert rules) and `monitoring/grafana/dashboards/tadpole_dashboard.json` (pre-built Grafana dashboard).

### 🧪 Test Coverage Expansion
- **Rust Integration Tests** (`server-rs/src/routes/`):
  - `backup_restore_tests.rs` — hot backup + `PRAGMA integrity_check`
  - `token_rotation_tests.rs` — dual-token grace window auth
  - `health_endpoint_tests.rs` — extended health schema validation
  - `shutdown_orchestrator_tests.rs` — graceful shutdown + emergency kill switch
- **Python Unit Tests** (`tests/unit/`):
  - `test_backup_integrity.py`, `test_token_rotation.py`, `test_mcp_sandbox.py`
  - `test_snapshot_state.py`, `test_verify_ai_context_fix.py`

### 📖 Documentation
- **`docs/OPERATIONS_MANUAL.md`**: Added Token Rotation Runbook, Database Backup/Restore procedure, Sandbox Snapshotting guide, MCP Security Hardening details, Prometheus/Grafana alerting setup, and GDPR cascading deletion runbook.
- **`docs/SECURITY.md`**: Updated with dual-token rotation mechanism, MCP subprocess boundary hardening, and RCE mitigation details.
- **`docs/ARCHITECTURE.md`**: Added Swarm Orchestration Engine, Hybrid RAG Triad Fusion, and Sovereign Engine Hardening sections.
- **`SYSTEM_MAP.md`**: Registered all 8 new subsystems in the subsystem table.
- **`directives/rust_engine.md`**: Expanded Subsystem Registry from 6 to 14 subsystems.
- **`directives/AUTONOMY_MANIFEST.md`**: Added Priority 7 (Swarm Orchestration Engine verification).

### 🛡️ Structured Reasoning & Context Hardening
- **Native Multi-Role ChatMessage Protocol**: Transitioned conversation dispatch from flat strings to a strongly typed `ChatMessage` (`System`, `User`, `Assistant`, `Tool`) pipeline across Anthropic, OpenAI, Gemini, and Groq providers, eliminating prompt injection surface and instruction drift.
- **Native Ephemeral Prompt Caching**: Places `cache_control: {"type": "ephemeral"}` on structured Anthropic and Gemini system blocks, drastically cutting repetitive multi-turn reasoning costs by up to 90%.
- **Token-Based Context Window Accounting & `AppError::ContextOverflow`**: Evaluates total token usage via `TokenizerService` before provider dispatch, safely returning a repairable HTTP 413 error to trigger dynamic compaction without dropping session state.
- **Deterministic Tool Repetition & Loop Guard**: Tracks consecutive identical `(tool_name, args_hash)` invocations, injecting `[TOOL_WARNING]` at 3 repetitions and safely terminating recursion at 5 with `RunnerError::RecursionBlocked`.
- **Mission Artifact Verification**: Validates physical disk presence of all declared output files during `complete_mission`, rejecting hallucinations with structured `ToolExecutionError::Validation`.
- **Heartbeat SQLite Cooldown**: Throttles agent heartbeat writes to a $\ge 10$-second cooldown for SQLite persistence while maintaining immediate in-memory registry updates.
- **20-Task Ground Truth Evaluation Suite**: Automated benchmark suite (`evals/tasks.json` and `evals/run.py`, runnable via `npm run test:evals`) asserting 20 architectural invariants with 100% ground-truth pass rate.

### 🔧 Infrastructure
- **CI Pipeline Fix**: Corrected missing `uses:` keyword in `.github/workflows/ci.yml` that caused workflow parse failures.
- **Compiler Warning Cleanup**: Eliminated all 70 Rust compiler warnings — unused imports (feature-gated re-exports, test fixtures), unused variables prefixed with `_`, and dead code in scaffolded actor subsystems suppressed with targeted `#[allow(...)]` attributes.

### ⚡ Execution Resilience, Cache Integrity & Observability Watchdogs (v1.1.58)
- **Shared Tool Cache with Monotonic MTime Invalidation** (`server-rs/src/agent/runner/tools/cache.rs`): Replaces indiscriminate SQLite caching with an in-memory, thread-safe LRU tool cache. Restricts caching strictly to idempotent read-only tools (`read_file`, `list_files`, `list_file_symbols`, `search_mission_knowledge`, `fetch_status`). Validates file modification time (`mtime`) and byte length before serving hits, and triggers path-specific or global cache invalidation on mutating tools (`write_file`, `patch_file`, `replace_file_content`, `run_command`, etc.).
- **Cyclic DoomLoopDetector** (`server-rs/src/agent/runner/loop_detector.rs`): Detects complex multi-step cyclical tool loops (periods 1, 2, 3, and 4) using normalized JSON key ordering and SHA-256 signatures of tool name, arguments, and output hashes. Intercepts oscillating patterns (e.g., A → B → A → B) before exhausting mission budgets.
- **Two-Stage Monologue Compaction** (`server-rs/src/agent/runner/monologue.rs`): Implements 2-stage compaction: (1) trimming verbose embedded code blocks and tool logs (>2,000 chars) from intermediate agent reasoning, and (2) dense LLM summarization of older conversational turns while strictly preserving the hot tail (last 4 turns) verbatim. Includes deterministic fallback summarization when LLM calls are unavailable.
- **SSRFGuard with DNS Rebinding Defense** (`server-rs/src/security/ssrf_guard.rs`): Hardens outbound HTTP tool requests (`fetch_web_content`) against server-side request forgery. Enforces RFC 1918 private, RFC 5737 documentation, loopback, CGNAT (100.64.0.0/10), link-local, and IPv6 unique-local CIDR rejections. Pins the resolved IP directly into `reqwest::ClientBuilder` via DNS pre-resolution to eliminate Time-of-Check to Time-of-Use (TOCTOU) DNS rebinding vulnerabilities.
- **SpanWatchdog with Provider-Aware Leaked Span Reaping** (`server-rs/src/telemetry/span_watchdog.rs`): Background system service sweeping active telemetry spans. Enforces provider-aware TTLs (60s for cloud providers, 300s for local Ollama), automatically closing orphaned spans with synthetic `SPAN_TIMEOUT_REAPED` events to safeguard mission observability.
- **Mission Benchmark Harness** (`tests/mission_bench/`): Standardized 5-scenario benchmark test suite (`tests/mission_bench/run.py` and `tests/mission_bench/judge.py`) validating tool caching, doom loop detection, monologue compression, SSRF protection, and span leak recovery.

---

## Previous Upgrades (v1.1.57)

- **Institutional Knowledge Store (IKS)**: Implemented cross-restart, cross-cluster durable memory storing agent playbooks, decision history, and curated facts. Uses SQLite metadata indexing + LanceDB k-NN semantic search, complete with a time-aware confidence decay rate (0.01 per day) and automatic TTL eviction sweeps.
- **Path Traversal Hardened Graph Engine**: Re-engineered `/v1/intelligence/blast-radius` and `/v1/intelligence/resolve` to look up paths via an obfuscated-to-real-path registry, enforcing strict directory checks against workspace boundaries to prevent traversal attacks.
- **Sovereign Chat UI Modularization**: Monolithic chat layouts have been split into standalone, testable React components under `src/components/chat/` and custom hooks (`use_chat_dispatch`, `use_chat_voice`).
- **Observability Tag Alignment**: Unified telemetry tags (`[okf_gate]`, `[graph]`, `[IKS]`, `[intelligence]`) across comments and tracing logs to ensure 100% synchronization and prevent documentation drift.

## Engineering Notes

- The default engine token is intentionally required outside tests.
- The frontend holds the API token strictly in volatile RAM (`INV-SEC-001`/`INV-SEC-002`, blanked from `localStorage` and prohibited from `sessionStorage`) and sends it as a bearer token to protected endpoints.
- Vite runs on port `5173`; the Rust engine runs on port `8000`.
- The Rust engine can serve the built dashboard directly from `dist/`, so production mode does not require a separate Vite server.
- `vector-memory` and `neural-audio` are opt-in Cargo features because they can introduce heavier native dependencies.
- SQLite backups use the online `.backup()` API (and programmatic `VACUUM INTO` in engine helpers) and must target a file path (not in-memory). Run `execution/backup_sqlite.py` before any major migration or deployment.
- Token rotation uses a bounded dual-token grace window: set `NEURAL_TOKEN_OLD`, `NEURAL_TOKEN_NEW`, `NEURAL_TOKEN_ROTATED_AT` (Unix epoch seconds, fail-closed if unset/expired), and `NEURAL_TOKEN_GRACE_SECS` (default `3600`) before restarting the engine, or run `python execution/rotate_token.py`.
- On Windows shells with a global `RUSTC_WRAPPER=sccache` set without `sccache` installed, `scripts/cargo_runner.cjs` (used by `npm run engine`, `npm run test:rust`, and `npm run test:wasm`) strips the unavailable wrapper automatically.





[//]: # (Metadata: [README])
