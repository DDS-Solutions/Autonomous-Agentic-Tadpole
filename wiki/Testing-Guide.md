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
| Rust unit + integration | `cargo test` / `npm run test:rust` | `server-rs/src/**/*_tests.rs` |
| Invariant gates | Vitest (`npm run test:invariants`) | `tests/invariants/` |
| WASM Codec | `cargo test` / `npm run test:wasm` | `crates/wasm-codec/` |
| React unit | Vitest (`npm test`) | `src/**/*.test.ts(x)` |
| Python unit | unittest (`npm run test:py`) | `tests/unit/` |
| React E2E | Playwright | `tests/e2e/` |
| Type safety | `tsc --noEmit` | `npm run typecheck:ts7` |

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
| `server-rs` (`cargo test -p server-rs --lib`) | Routes (`agent` including live steering, `auth`, `benchmarks` readiness probe, `intelligence`, `deploy`, `oversight` including dual-control restart durability, Policy-as-Code CRUD/simulation, and Admin-gated budget top-up escalations, `skills`, `shutdown`, `token_rotation`), `adapter::worktree` atomic merge/conflict/secret gates, middleware (`auth` tiered scopes, rate limit, CORS), security (Merkle audit, budget metering, shell scanner, `validate_tokenized_command`), swarm decomposition |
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
| `test_backup_integrity.py` | SHA-256 hash, integrity_check, file creation |
| `test_token_rotation.py` | rotate_token.py dual-token logic |
| `test_mcp_sandbox.py` | Allowlist, timeout, shell=False enforcement |
| `test_snapshot_state.py` | Snapshot creation and restore |
| `test_verify_ai_context_fix.py` | AI context marker parity |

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

GitHub Actions runs on every push to `main` and on all PRs:

```yaml
# .github/workflows/ci.yml (simplified)
jobs:
  rust:
    runs-on: ubuntu-latest
    steps:
      - cargo test --bin server-rs
      - cargo clippy -- -D warnings

  frontend:
    runs-on: ubuntu-latest
    steps:
      - npm run build
      - npm run test

  python:
    runs-on: ubuntu-latest
    steps:
      - python -m pytest tests/unit/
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
**Cause:** `NEURAL_TOKEN` env var not set; `AppState::new_minimal_mock()` uses `"test-token"`.  
**Fix:** Use `"Bearer test-token"` in test request headers.

[//]: # (Metadata: [Testing_Guide])
