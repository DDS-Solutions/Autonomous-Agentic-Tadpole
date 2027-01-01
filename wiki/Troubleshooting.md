> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[Troubleshooting]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# 🔧 Troubleshooting

## Engine Won't Start

### Missing `NEURAL_TOKEN`

```
Error: NEURAL_TOKEN is required but not set
```

**Fix:** Set `NEURAL_TOKEN=your-token` in `.env`.

---

### Database Locked

```
error: Failed to open database: database is locked
```

**Cause:** Another process has `data/tadpole.db` open (possibly another engine instance).

**Fix:**
```bash
# Find and kill the process holding the lock
lsof data/tadpole.db      # Linux/Mac
# Windows: use Process Explorer or restart

# Or remove the WAL files (safe if engine is stopped)
rm data/tadpole.db-wal
rm data/tadpole.db-shm
```

---

### Port Already in Use

```
Error: Address already in use (os error 98)
```

**Fix:**
```bash
# Find what's using port 8000
netstat -ano | findstr :8000     # Windows
lsof -i :8000                    # Linux/Mac

# Stop it, or change the port in .env:
PORT=8001
```

---

## Tests Hanging (408 Timeout)

**Symptom:** `cargo test` hangs indefinitely, eventually times out.

**Cause:** Test sends a request but never calls `state.notify_boot_complete()`, so the boot-gate middleware blocks forever.

**Fix:** Add before `create_router()`:
```rust
let state = AppState::new_minimal_mock().await;
state.notify_boot_complete();  // ← Required!
let app = create_router(state.into());
```

---

## 401 Unauthorized on All Requests

**Check 1:** Is the token correct? Test against a protected endpoint:
```bash
curl -v http://127.0.0.1:8000/v1/agents \
  -H "Authorization: Bearer $NEURAL_TOKEN"
```

**Check 2:** Is `NEURAL_TOKEN` set in `.env`?
```bash
cat .env | grep NEURAL_TOKEN
```

**Check 3:** Is the engine reading the right `.env`?
```bash
# Engine reads .env from WORKSPACE_ROOT (default = current directory)
WORKSPACE_ROOT=/correct/path npm run engine
```

---

## 403 Forbidden — Insufficient Operator Scope

**Symptom:** Protected mutations (such as `POST /v1/intelligence/graph/rebuild`, `/v1/continuity/*` job/workflow writes, `/v1/oversight/security/policy-rules*`, `/v1/missions/{id}/worktrees/{proposal_id}/merge`, or `/v1/engine/shutdown`) return `403 Forbidden` with `"Insufficient Scope"`.

**Cause:** `NEURAL_TOKEN_ADMIN` is configured in `.env`, which drops `NEURAL_TOKEN` to `Operator` scope (and `NEURAL_TOKEN_READONLY` to `ReadOnly` scope).

**Fix:** Send the `NEURAL_TOKEN_ADMIN` bearer token for admin-scoped routes, or unset `NEURAL_TOKEN_ADMIN` in local development so `NEURAL_TOKEN` operates at `Admin` scope.

---

## 400 Bad Request on Continuity Cron Schedules

**Symptom:** Creating or updating a job via `/v1/continuity/jobs` fails with `400 Bad Request` on a cron expression or `metadata` payload.

**Cause:**
1. `compute_next_run` automatically promotes standard 5-field expressions to 6-field (`0 <expr>`), while `cron 0.18` enforces Quartz day-of-week ordinals (`1=SUN..7=SAT`, not POSIX `0=SUN`) and shorthands (`@hourly`, `@daily`, `@weekly`, `@monthly`), evaluated in UTC via `jiff`.
2. Job `metadata` fails closed if it is not a JSON object (preventing malformed JSON from weakening `accept_mode: Observe` to `Auto`).

**Fix:** Supply a valid 5-, 6-, or 7-field expression using Quartz day-of-week ordinals `1=SUN..7=SAT` (e.g. `0 0 0 * * SUN`, `0 9 * * *`, or `@weekly`) and ensure `metadata` is a JSON object `{}` or omitted.

---

## CORS Errors in Browser

**Symptom:** `Access to fetch at '...' has been blocked by CORS policy`

**Fix:** Add your frontend origin to `ALLOWED_ORIGINS`:
```ini
ALLOWED_ORIGINS=http://localhost:5173,http://127.0.0.1:5173
```

---

## Vector Search Endpoint Returns 405 Method Not Allowed

**Symptom:** `GET /v1/knowledge/search` returns `405 Method Not Allowed`

**Cause:** The `vector-memory` Cargo feature is not enabled, so the `GET /v1/knowledge/search` handler is not compiled and requests fall through to `DELETE /v1/knowledge/{id}`.

**Fix:**
```bash
cargo run --manifest-path server-rs/Cargo.toml --features vector-memory
```

Or if you only need lexical/fallback SQLite search (no LanceDB):
`/v1/memory/search/bm25`, `/v1/search/memory`, and `/v1/agents/{id}/memories` are active by default without this feature.

---

## `cargo build` Fails: Missing Native Library

**Symptom:** `error: could not find native library...`

**Cause:** Usually from `vector-memory` (LanceDB requires Arrow C++) or `neural-audio` (Whisper requires libtorch).

**Fix:** Don't enable these features on Windows unless the native deps are installed:
```bash
# Safe build — no native deps
cargo build --manifest-path server-rs/Cargo.toml
```

### Windows `sccache` Wrapper Errors or Incremental Compiler ICE

**Symptom:** `cargo` fails because `RUSTC_WRAPPER=sccache` is missing, or `rustc` reports an incremental compilation fingerprint error after large module refactors.

**Fix:**
```bash
# Run cargo via the cross-platform wrapper (clears missing sccache automatically)
node scripts/cargo_runner.cjs check --manifest-path server-rs/Cargo.toml

# If an incremental fingerprint ICE occurs, clear only the server-rs build cache:
node scripts/cargo_runner.cjs clean -p server-rs
```

---

## Dashboard Shows Stale Data

**Cause:** WebSocket connection dropped and didn't reconnect.

**Fix:**
1. Refresh the browser
2. Check the engine is still running: `curl http://127.0.0.1:8000/v1/engine/health`
3. Check browser console for WebSocket errors

---

## Backup Script Fails

```
ValueError: VACUUM INTO requires a file path, not `:memory:`
```

**Fix:** Ensure `DATABASE_URL` in `.env` points to a file path, not `:memory:`.

```ini
# Correct
DATABASE_URL=sqlite:./data/tadpole.db

# Wrong (for backup purposes)
DATABASE_URL=sqlite::memory:
```

---

## Engine Crash / Panic Log

If the engine crashes, check the panic log:

```bash
cat sidecar_panic.log
# or
cat $WORKSPACE_ROOT/sidecar_panic.log
```

Panic logs include the thread name, panic message, and source location.

---

## Parity & Sovereign Guard Failures

```bash
python execution/parity_guard.py
# Error: Documentation version mismatch: README says v1.1.57 but version.json says v1.1.59
```

**Fix:** Run the version sync and verify all three sovereign guards:
```bash
npm run version:sync
python execution/parity_guard.py
python execution/verify_ai_context.py .
python execution/nexus_adversarial_guard.py
```

---

## Getting More Help

1. Check `docs/ARCHITECTURE.md` for design context
2. Check `docs/OPERATIONS_MANUAL.md` for detailed runbooks
3. Enable debug logging: `RUST_LOG=debug npm run engine`
4. Review the audit trail: `/v1/oversight/security/audit-trail`
5. Run parity guard: `python execution/parity_guard.py`
6. Open an issue on GitHub with the panic log + steps to reproduce

[//]: # (Metadata: [Troubleshooting])
