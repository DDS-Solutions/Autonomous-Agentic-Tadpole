> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[Testing_Guide]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# 🧪 Testing Guide

## Test Stack

| Layer | Framework | Location |
|-------|-----------|----------|
| Rust unit + integration | `cargo test` / `npm run test:rust` | `server-rs/src/**/*_tests.rs`, sibling `server-rs/src/**/tests.rs` modules, and `server-rs/tests/` |
| Invariant gates | Vitest (`npm run test:invariants`) | `tests/invariants/` |
| WASM Codec | `cargo test` / `npm run test:wasm` | `crates/wasm-codec/` |
| React unit | Vitest (`npm test`) | `src/**/*.test.ts(x)` |
| Python unit | unittest (`npm run test:py`) | `tests/unit/` |
| React E2E | Playwright | `tests/e2e/` |
| Type safety | `tsc -b` / `tsc --noEmit` | `npx tsc -b` / `npm run typecheck:ts7` |

---

## Rust Tests

### Run All Tests

```bash
# Via npm script
npm run test:rust

# Or directly via cargo
cargo test --manifest-path server-rs/Cargo.toml
```

### Run Specific Test

```bash
# A specific test
cargo test --manifest-path server-rs/Cargo.toml -- routes::health_endpoint_tests

# With output
cargo test --manifest-path server-rs/Cargo.toml -- --nocapture
```

### Test Modules (v1.1.59)

| Crate / Module | Scope |
|----------------|-------|
| `crates/tadpole-types` (`cargo test -p tadpole-types`) | Core enums, model capabilities, mission DTOs, MFS RAG scoring |
| `crates/tadpole-intelligence` (`cargo test -p tadpole-intelligence`) | Tree-sitter Rust/TS parser, `CodeSymbolGraph`, blast-radius & incremental caching |
| `crates/tadpole-guard` (`cargo test -p tadpole-guard`) | `syn`-based Rust router AST extraction & scheduler invariant checks |
| `crates/tadpole-sec` (`cargo test -p tadpole-sec`) | `.gitleaks.toml` single-source-of-truth `RegexSet` secret scanner |
| `server-rs` (`cargo test -p server-rs --lib`) | Routes (`agent` + `agent/tests.rs` incl. live steering, `audio/tests.rs`, `auth`, `benchmarks` readiness probe, `continuity`, `intelligence`, `deploy`, `memory/tests.rs`, `oversight` incl. dual-control restart durability, Policy-as-Code CRUD/simulation, and Admin-gated budget top-up escalations, `skills/tests.rs`, `shutdown`, `token_rotation`), `agent/{mission,runner,continuity/scheduler,runner/parser}/tests.rs`, `error/tests.rs`, `utils/security/tests.rs`, `adapter::worktree` atomic merge/conflict/secret gates, middleware (`auth` tiered scopes, rate limit, CORS), security (Merkle audit, budget metering, shell scanner, `validate_tokenized_command`), swarm decomposition |
| `server-rs/tests/` (`cargo test --manifest-path server-rs/Cargo.toml --tests`) | End-to-end integration tests (`hardening_remediation`, `intelligence_routes`, `orchestration_e2e`) using `AppState::new_minimal_mock()` from `server-rs/src/state/boot/mock.rs` |
| `tests/invariants/` (`npm run test:invariants`) | `INV-001` through `INV-009` (`inv_009_command_governance.test.ts`), `INV-SEC-001/002`, and `INV-NEXUS-001` static & runtime invariant gates |
| `crates/wasm-codec` (`npm run test:wasm`) | Binary MessagePack / WASM telemetry framing |

### Writing a New Route Test

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use axum::body::Body;
    use http::{Request, StatusCode};
    use tower::ServiceExt; // for .oneshot()

    #[tokio::test]
    async fn test_my_endpoint() {
        let state = AppState::new_minimal_mock().await;
        // IMPORTANT: signal boot gate or requests will hang
        state.notify_boot_complete();

        let app = create_router(state.into());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/v1/my-route")
                    .header("Authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
```

> **Critical:** Always call `state.notify_boot_complete()` before sending requests in tests. The boot-gate middleware blocks all requests until this is called.

---

## Python Tests

```bash
# Run all unit tests (canonical npm script)
npm run test:py
# equivalent: python -m unittest discover -s tests/unit

# Run a specific test file
python -m unittest tests/unit/test_backup_integrity.py -v
```

### Python Test Modules

| File | Coverage |
|------|----------|
| `test_audit_tool_reporting.py` | Skill audit script reporting consistency across `execution/skills/` |
| `test_backup_integrity.py` | SHA-256 hash, `integrity_check`, WAL-safe backup creation |
| `test_generate_api_reference.py` | Modular `execution/api_reference/` scanner, schema & OpenAPI parity |
| `test_mcp_sandbox.py` | Allowlist, timeout, `shell=False` enforcement |
| `test_nexus_adversarial_guard.py` | Dual-Pass Nexus static/structural guard checks |
| `test_nexus_occ_scope.py` | Optimistic concurrency control & scope boundary guards |
| `test_restore_sqlite.py` | Backup restoration, row-count verification & rollback |
| `test_security_scan.py` | Static secret & shell-injection security scanner |
| `test_skill_forwarding_stubs.py` | `.agent/skills/` forwarding stubs, fail-closed CLI forwarding & `sync_version.py` path parity |
| `test_snapshot_state.py` | Snapshot creation and restore |
| `test_system_one_runner.py` | System-1 local runner orchestration |
| `test_tadpole_init.py` | First-run `.env` bootstrap & token generation |
| `test_token_rotation.py` | `rotate_token.py` dual-token grace window logic |
| `test_verification_contract.py` | Mandate verification script contract checks |
| `test_verify_ai_context_fix.py` | AI context marker parity |
| `test_verify_audit_chain.py` | Merkle audit chain cryptographic verification |

---

## React / Frontend Tests

```bash
# Unit tests via Vitest
npm test

# With coverage
npm run test:coverage

# Type check (no compilation output)
npm run typecheck:ts7
```

---

## Invariant Gate Tests

The codebase enforces strict invariant gates defined in `tests/invariants/`:

```bash
npm run test:invariants
```

| Invariant Suite | Invariants Enforced |
|-----------------|---------------------|
| `inv_001_oversight.test.ts` | Oversight decision boundary (`approved` \| `rejected`) & network failure state safety |
| `inv_002_vault_pbkdf2.test.ts` | Vault PBKDF2 `>= 600,000` iterations, non-extractable keys, and legacy 100k decrypt fallback |
| `inv_003_telemetry_scrub.test.ts` | Telemetry secret redaction synchronized 1:1 with `.gitleaks.toml` |
| `inv_004_ws_cooldown.test.ts` | WebSocket reconnect backoff floor (`>= 2000ms`), ceiling, and retry circuit breaker bounds |
| `inv_005_openui_depth.test.ts` | OpenUI recursion depth ceiling (`MAX_RENDER_DEPTH = 10`) |
| `inv_006_csp_grammar.test.ts` | Tauri & Vite CSP grammar, `wasm-unsafe-eval`, HuggingFace `connect-src`, no RFC 1918 wildcards |
| `inv_007_release_gate_coverage.test.ts` | P0/P1/P2 release gate enforcement in `execution/verify_all.py` |
| `inv_008_ci_matrix.test.ts` | CI workflow path governance and `ci-gate` non-skipping enforcement |
| `inv_009_command_governance.test.ts` | Command & Governance v2 invariants (LF migration, RBAC policy-simulate/merge, dual-control, `complete_mission` DoD gate, worktree/escalation FK cascades, Admin budget top-up) |
| `inv_nexus_001_dual_pass.test.ts` | Dual-Pass Nexus Protocol invariant enforcement |
| `inv_sec_001_settings_persist.test.ts` | `settings_store.ts` partialize invariant — blanks `tadpole_os_api_key` in persisted snapshots |
| `inv_sec_002_session_storage.test.ts` | Prohibits `sessionStorage.setItem`/`getItem` across production `src/` |

---

## WASM Codec Tests

```bash
npm run test:wasm
# Or directly via cargo:
cargo test --manifest-path crates/wasm-codec/Cargo.toml
```

---

## CI Pipeline

GitHub Actions (`.github/workflows/ci.yml`) runs path-filtered jobs on every push to `main` and on all PRs, gated by a unified `ci-gate` status check:

```yaml
# .github/workflows/ci.yml (summary)
jobs:
  changes:    # dorny/paths-filter detects frontend, backend, and python scopes (incl. wiki/**)
  frontend:
    runs-on: ubuntu-latest (Node 22)
    steps:
      - npx tsc -b
      - npm run lint
      - npm audit --omit=dev --audit-level=high
      - npm run test:invariants
      - npm run test:coverage                                                    # enforces 60/50/60/60 floors
      - npm run build

  backend:
    runs-on: ubuntu-latest (Rust stable)
    steps:
      - cargo test                                                               # server-rs/
      - cargo test                                                               # crates/wasm-codec/
      - cargo test -p tadpole-types -p tadpole-intelligence -p tadpole-guard -p tadpole-sec
      - cargo clippy -- -D warnings                                              # server-rs/ + workspace crates
      - cargo deny check --manifest-path server-rs/Cargo.toml --config server-rs/deny.toml

  python:
    runs-on: ubuntu-latest (Python 3.12)
    steps:
      - Verify no tracked .pyc files
      - ruff check --select E9,F821,F822,F823,E722,F404,F631,F632,F633,F634 execution/ tests/unit/
      - python -m unittest discover -s tests/unit
      - python execution/security_scan.py
      - python execution/parity_guard.py
      - python execution/verify_ai_context.py .
      - gitleaks (configured by .gitleaks.toml)

  ci-gate:    # Fails if any active job fails or is cancelled
```

---

## Common Test Pitfalls

### Boot Gate Hangs (408 Timeout)

**Symptom:** Test requests time out after 120 seconds.  
**Cause:** `wait_for_system_ready` middleware blocks until `notify_boot_complete()` is called.  
**Fix:** Add `state.notify_boot_complete();` before calling `create_router()`.

### NOT NULL Schema Failures

**Symptom:** `NOT NULL constraint failed: agents.metadata`  
**Cause:** Test INSERT missing required columns from the migration schema.  
**Fix:** Always include all `NOT NULL` columns when seeding test data. Check `server-rs/migrations/` for the current schema.

### Feature-Gated Endpoints Return 501

**Symptom:** `/v1/search/memory` returns `501 Not Implemented`.  
**Cause:** The `vector-memory` Cargo feature is not enabled.  
**Fix:** Test the fallback behavior OR enable the feature: `--features vector-memory`.

### Token Auth Failures in Tests

**Symptom:** Requests return 401 in integration tests.  
**Cause:** `NEURAL_TOKEN` env var not set; `AppState::new_minimal_mock()` (`server-rs/src/state/boot/mock.rs`) uses `"test-token"`.  
**Fix:** Use `"Bearer test-token"` in test request headers.

[//]: # (Metadata: [Testing_Guide])
