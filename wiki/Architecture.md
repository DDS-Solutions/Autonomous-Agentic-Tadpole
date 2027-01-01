> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[Architecture]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# 🏗️ Architecture

## Overview

A-A Tadpole implements a strict **3-layer architecture** that separates concerns to maximize reliability:

```
Layer 1: DIRECTIVE      directives/        Markdown SOPs — what to do
Layer 2: ORCHESTRATION  server-rs/         Rust engine — intelligent routing & decision-making
Layer 3: EXECUTION      execution/         Python scripts — deterministic, testable work
```

---

## Runtime Layers

| Layer | Path | Technology | Responsibility |
|-------|------|------------|----------------|
| **Interface** | `src/` | React 19, TypeScript, Vite, Zustand, Tailwind | Operations dashboard, live telemetry, mission control |
| **Engine** | `server-rs/src/` | Rust 2021, Axum, Tokio, SQLx | API routing, agent lifecycle, state, security, workers |
| **Execution** | `execution/` | Python 3.10+, asyncio | Skills, MCP host, backup, audit, token rotation |

---

## Engine Boot Sequence

```
main.rs
  │
  ├── Load .env + validate config  (config.rs)
  ├── Init tracing + telemetry     (telemetry/)
  ├── Run SQLite migrations        (db/migrations.rs)
  ├── Build AppState               (state/boot.rs + boot/{env_config,mock}.rs via state/mod.rs facade)
  │     ├── CommunicationHub       (broadcast channels, WebSocket)
  │     ├── GovernanceHub          (budget, swarm depth, privacy)
  │     ├── RegistryHub            (agents, providers, models, skills, MCP)
  │     ├── SecurityHub            (audit, budget guard, scanner, tokens)
  │     └── ResourceHub            (DB pool, HTTP client, base_dir, arbiter)
  │
  ├── Spawn background workers     (startup/services/)
  │     ├── NetworkingService      (mDNS Swarm Discovery)
  │     ├── SwarmPulseService      (heartbeat telemetry loop)
  │     ├── TelemetryService       (OTel exporter)
  │     └── SecurityService        (session eviction)
  │
  ├── signal boot_gate → true      (notify_boot_complete)
  └── Bind Axum on 127.0.0.1:8000
```

---

## AppState Hubs

`AppState` is the single dependency-injected context passed to all route handlers:

```rust
pub struct AppState {
    pub comms:      Arc<CommunicationHub>,   // Channels, WebSocket, oversight queues
    pub governance: Arc<GovernanceHub>,      // Budget, swarm limits, privacy mode
    pub registry:   Arc<RegistryHub>,        // Agents, providers, models, skills, MCP
    pub security:   Arc<SecurityHub>,        // Audit trail, budget guard, auth tokens
    pub resources:  Arc<ResourceHub>,        // DB pool, HTTP client, file paths
    pub boot_gate:  WatchChannel<bool>,      // Request gate until system is ready
    pub event_bus:  Arc<SystemEventBus>,     // Pub-sub for file/compute/webhook events
    pub start_time: DateTime<Utc>,           // For uptime_seconds in health endpoint
}
```

---

## Router Architecture

`server-rs/src/router.rs` assembles all routes with a layered middleware stack:

```
Request
  │
  ├── CORS layer
  ├── Compression (br, gzip, zstd)
  ├── Request timeout (120s → 408)
  ├── Deprecation headers
  ├── TraceLayer (request spans)
  ├── Rate limit headers
  ├── Security headers (CSP, HSTS, X-Frame)
  ├── Brute-force limiter
  ├── Boot gate (blocks until system ready)
  │
  ├── /health & /v1/engine/health   ← Public (no auth)
  │
  └── /v1/** ──── validate_token middleware ────► Protected routes
                  (Bearer <token> REST or Sec-WebSocket-Protocol: bearer.<token> WS)
```

---

## Agent Runner Pipeline

When an agent executes a mission:

```
AgentRunner::run()  (runner/mod.rs + runner/run_context.rs)
  │
  ├── 1. socratic.rs      Auto-inject 0-turn Socratic Context Contract (Scope, Threshold, Mode, Failure Policies)
  ├── 2. context.rs       Build prompt context (hot-reloaded memory, skills, identity, parent worktree inheritance)
  ├── 3. intelligence/    Think->Act->Respond loop with ContextSlicer overflow auto-compaction, checkpoint resume, & loop/sentinel guards
  ├── 4. provider.rs      Select LLM provider (Ollama/local gemma4, OpenAI, Anthropic, Gemini) with multi-turn tool pairing
  ├── 5. synthesis/       Generate system prompt (budget, prompt/native tools, compact repo_map, default-build Hybrid RAG context)
  ├── 6. tools/mod.rs     Zero-Trust pipeline + surgical `patch_file`, paginated `read_file`, recursive regex `grep_search`, MCP/Python/WASM/Docker & mission_tools/{lifecycle,codebase,peer_vault}.rs
  ├── 7. oversight/       Check governance gates (principal, queue, quotas, settings, policies, audit)
  ├── 8. refinement.rs    Quality gate + retry logic (with parser.rs structured extraction)
  ├── 9. lifecycle.rs     Update agent state and health
  └── 10. finalize.rs     Persist results, emit telemetry
```

---

## Intelligence / Knowledge Graph

The `crates/tadpole-intelligence` workspace crate (re-exported via `server-rs/src/intelligence/graph.rs` and `server-rs/src/utils/parser.rs`) implements a **force-directed symbol graph** alongside shared domain DTOs in `crates/tadpole-types`:

- **Discovery** (`crates/tadpole-intelligence/src/graph/discover.rs`) — Walks the workspace file tree
- **Parsing** (`crates/tadpole-intelligence/src/parser.rs` & `graph/parse.rs`) — Extracts Rust/TypeScript symbols via Tree-sitter AST
- **Indexing** (`crates/tadpole-intelligence/src/graph/key.rs`) — Obfuscated-path registry for traversal-safe lookups
- **Caching** (`crates/tadpole-intelligence/src/graph/cache.rs`) — Lock-protected in-memory cache with incremental mtime/size checking
- **Engine** (`crates/tadpole-intelligence/src/graph/engine.rs`) — `CodeSymbolGraph` orchestrates the full pipeline with cooperative `AtomicBool` cancellation
- **API** (`server-rs/src/routes/intelligence.rs`) — `/v1/intelligence/graph`, `POST /v1/intelligence/graph/rebuild` (`Admin`-gated), `/v1/intelligence/blast-radius`, `/v1/intelligence/resolve`, `/v1/intelligence/impacted-tests`

---

## Security Architecture

See the full [Security Model](Security-Model.md) page. Key elements:

| Component | Implementation |
|-----------|----------------|
| Auth | `middleware/auth.rs` — constant-time Bearer token check via `subtle` crate + tiered `ReadOnly`/`Operator`/`Admin` RBAC |
| Token rotation | Dual-token grace window (`NEURAL_TOKEN_OLD` / `NEURAL_TOKEN_NEW`) |
| Shell scanning | `security/scanner.rs` + `utils/security/shell.rs` — blocks dangerous shell patterns |
| Path & redaction | `utils/security.rs` facade over `utils/security/path.rs`, `utils/security/redact.rs`, `utils/security/shell.rs` |
| Audit trail | `security/audit.rs` — Merkle-chained tamper-evident log |
| Budget guard | `security/metering.rs` — per-agent USD spend enforcement |
| MCP sandboxing | `execution/tadpole_mcp_server.py` — no shell=True, setrlimit, allowlist |

---

## Data Flow: Mission Execution

```
Dashboard ──POST /v1/agents/{id}/tasks──► AgentRunner
                                               │
                              ┌────────────────┤
                              ▼                ▼
                         LLM Provider      MCP / Skills
                         (Ollama, OAI)     (Python / WASM)
                              │                │
                              └────────┬───────┘
                                       ▼
                              Oversight Queue
                              (if budget > threshold)
                                       │
                              ┌────────▼────────┐
                              │  Mission Result  │
                              │  + Audit Entry   │
                              │  + Telemetry     │
                              └─────────────────┘
```

---

## Repository Map

```
Autonomous-Agentic-Tadpole/
├── src/                          React dashboard source
│   ├── components/               UI components (chat, graph, panels)
│   ├── pages/                    Route pages (agents, missions, etc.)
│   ├── stores/                   Zustand state stores
│   ├── services/                 API service layer
│   └── types/                    TypeScript type contracts
│
├── server-rs/
│   ├── src/                      Rust 2018 sibling-module layout (foo.rs + foo/*.rs)
│   │   ├── adapter/              Filesystem & isolated Git worktree merge-gate sandboxes
│   │   ├── agent/                Agent runner, MCP host, persistence, continuity, knowledge store
│   │   │   ├── continuity/       Scheduled jobs (`cron 0.18` + `jiff` UTC) & workflows (scheduler.rs + scheduler/tests.rs)
│   │   │   ├── mission.rs        Mission coordination (+ mission/tests.rs)
│   │   │   ├── persistence.rs    SQLite persistence & cascade delete (+ persistence/{blueprints,sync}.rs)
│   │   │   ├── runner/           Execution pipeline (mod.rs, run_context.rs, parser.rs, mission_tools.rs + mission_tools/{lifecycle,codebase,peer_vault}.rs)
│   │   │   ├── socratic.rs       0-Turn Socratic Context Contracts
│   │   │   ├── knowledge_store/  IKS — durable semantic memory
│   │   │   └── mcp/              MCP host and tool registry
│   │   ├── db/                   Modular SQLite init, migrations (incl. Command & Governance v2), contract tests
│   │   ├── error.rs              RFC 9457 error handling & redaction (+ error/{circuit,classify,tests}.rs)
│   │   ├── intelligence/         Symbol graph, context resolution, blast-radius
│   │   ├── middleware/           Auth (ReadOnly/Operator/Admin), rate-limit, boot-gate, headers
│   │   ├── routes/               All /v1 endpoint handlers (agent/, audio/, memory/, skills/ sibling submodules; oversight, continuity, intelligence, worktrees)
│   │   ├── security/             Audit trail, budget, scanner, declarative Policy-as-Code permissions
│   │   ├── services/             ACL, discovery, swarm services
│   │   ├── state/                AppState + all hubs (boot.rs + boot/{env_config,mock}.rs)
│   │   ├── startup/              Boot sequence + service modules
│   │   ├── system/               Actors, orchestrator, event bus, supervisor
│   │   ├── telemetry/            Pulse, bridge, OTel exporter, JSONL sink
│   │   ├── types/                Shared Rust types
│   │   └── utils/                Path, secret redaction, shell utilities (security.rs facade + security/{path,redact,shell,tests}.rs)
│   └── migrations/               SQLite schema migration files
│
├── crates/
│   ├── tadpole-types/            Core agent, model, mission DTOs, MFS RAG scoring & canonical capability_patterns.json
│   ├── tadpole-intelligence/     Tree-sitter AST parser & petgraph blast-radius engine
│   ├── tadpole-guard/            Rust syn AST invariant & scheduler scanner
│   ├── tadpole-sec/              .gitleaks.toml-backed RegexSet secret scanner
│   └── wasm-codec/               Clean-room MIT WASM Postcard pulse codec
├── starter_kits/                 Plug-and-play multi-agent starter kits
├── execution/                    Python execution layer
│   ├── api_reference/            Modular OpenAPI + Markdown generator (discovery, metadata, schemas, writers)
│   ├── generate_api_reference.py CLI facade for OpenAPI & docs/API_REFERENCE.md generation
│   ├── skills/                   Single canonical home for all 16 consolidated skill audit/validation scripts (.agent/skills/ holds thin forwarding stubs)
│   ├── tadpole_mcp_server.py     MCP server (sandboxed subprocess host)
│   ├── optimize_local_slot_routing.py Model slot routing optimizer (Ollama)
│   ├── backup_sqlite.py          WAL-safe hot backup utility
│   ├── restore_sqlite.py         Backup restoration + integrity check
│   ├── rotate_token.py           Zero-downtime token rotation
│   ├── nexus_adversarial_guard.py Dual-Pass Nexus static/structural guard
│   ├── security_scan.py          Workspace static security & secret scanner
│   ├── parity_guard.py           Documentation parity auditor
│   ├── verify_ai_context.py      AI context marker validator
│   └── core/                     Modular skill framework
│
├── directives/                   Markdown SOPs for agent behavior
├── docs/                         Architecture, API, Security, Operations docs
├── monitoring/                   Prometheus alerts + Grafana dashboards
├── wiki/                         This wiki
├── tests/unit/                   Python unit tests
└── .github/workflows/            CI pipeline (ci.yml, release.yml)
```

[//]: # (Metadata: [Architecture])
