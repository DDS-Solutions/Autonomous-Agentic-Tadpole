> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[Home]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# 🐸 Autonomous Agentic Tadpole — Wiki

> **Version:** v1.1.59 &nbsp;|&nbsp; **Engine:** Rust 2021 + Axum &nbsp;|&nbsp; **Dashboard:** React 19 + TypeScript &nbsp;|&nbsp; **DB:** SQLite / SQLx

---

A-A Tadpole is a **local-first operating system for autonomous AI agent swarms** — a production-grade control plane combining a Rust engine, React operations dashboard, SQLite persistence, governed skill execution, and live mission telemetry in a single deployable unit.

## 📚 Wiki Pages

| Page | Description |
|------|-------------|
| **[Home](Home.md)** | Overview and navigation |
| **[Getting Started](Getting-Started.md)** | Installation, prerequisites, first run |
| **[Architecture](Architecture.md)** | System design, layers, data flow, module map |
| **[API Reference](API-Reference.md)** | All REST and WebSocket endpoints |
| **[Configuration](Configuration.md)** | Environment variables, feature flags |
| **[Security Model](Security-Model.md)** | Auth, sandboxing, token rotation, audit trail |
| **[Operations Manual](Operations-Manual.md)** | Production runbooks, backup, monitoring |
| **[Development Guide](Development-Guide.md)** | Local dev setup, contributing, code style |
| **[Testing Guide](Testing-Guide.md)** | Test suites, coverage, CI pipeline |
| **[Troubleshooting](Troubleshooting.md)** | Common issues, debug techniques |

---

## ⚡ Quick Start (TL;DR)

```bash
npm install
npm run init                  # one-command bootstrap: generates 64-hex NEURAL_TOKEN + detects Ollama/Docker
npm run engine                # terminal 1 — Rust engine on :8000
npm run dev                   # terminal 2 — React dashboard on :5173
```

Open `http://localhost:5173` (fresh installs open the 4-step **First-Run Setup Wizard** in clean 6-view **Focus Mode**; press `Ctrl+Shift+E` anytime for all 18 **Expert Mode** views) · Health: `http://127.0.0.1:8000/v1/engine/health` · Readiness Probe: `POST /v1/benchmarks/readiness`

## 🗺️ System At A Glance

```
┌──────────────────────────────────────────────────────────────┐
│               React Dashboard  (port 5173)                    │
│     TypeScript · Vite · Zustand · React Router · Tailwind    │
└──────────────────────────┬───────────────────────────────────┘
                           │ HTTP/WS  Bearer token
┌──────────────────────────▼───────────────────────────────────┐
│              Rust Axum Engine  (port 8000)                    │
│  /v1 Routes · AppState Hubs · Workers · MCP Host             │
│  SQLite via sqlx migrations · System Actors                   │
└──────────────────────────┬───────────────────────────────────┘
                           │
┌──────────────────────────▼───────────────────────────────────┐
│          Python Execution Layer  (execution/)                 │
│  Skills · MCP server · Backup · Token Rotation · Audit       │
└──────────────────────────────────────────────────────────────┘
```

## 🏗️ Core Design Principles

1. **Local-first** — No cloud control plane required
2. **3-Layer Architecture** — Directives → Orchestration (Rust) → Execution (Python)
3. **Governed Execution** — Decision-rich oversight cards, declarative Policy-as-Code with dry-run simulation, isolated Git worktree merge gates, live mid-flight steering, CAS branch replay, allowlisted Mandate DoD checks, and pausable budget envelopes
4. **Sovereign Security** — Zero-trust auth (`ReadOnly`/`Operator`/`Admin`), dual-control oversight, shell scanning, constant-time token comparison, and `INV-009` invariant gates
5. **Self-Annealing** — Errors update directives; the system grows stronger from every failure

---
*Last updated: 2026-12-31 · v1.1.59 Sovereign Architecture, Security Hardening & Modularity Sync*

[//]: # (Metadata: [Home])
