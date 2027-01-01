> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[Security_Model]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# 🔐 Security Model

## Overview

A-A Tadpole implements a **defense-in-depth** security model with multiple independent layers:

1. **Authentication** — Bearer token validation on all protected routes
2. **Token Rotation** — Zero-downtime dual-token grace window
3. **Rate Limiting** — Brute-force protection on auth endpoints
4. **Shell Scanning** — Pattern-based dangerous command detection
5. **MCP Sandboxing** — Subprocess isolation with resource limits
6. **Audit Trail** — Merkle-chained tamper-evident log
7. **Budget Guard** — Per-agent USD spend enforcement
8. **Path Traversal Protection** — Workspace boundary enforcement
9. **Secret Redaction** — Automatic scrubbing from logs and responses
10. **XSS Hardening** — Error response sanitization pipeline

---

## Authentication

All `/v1` management routes require:

```http
Authorization: Bearer <NEURAL_TOKEN>
```

WebSocket connections use a subprotocol instead:

```javascript
new WebSocket(url, [`bearer.${NEURAL_TOKEN}`])
```

### Implementation Details

- Token comparison uses the `subtle` crate for **constant-time equality** — prevents timing-based side-channel attacks
- **Tiered Operator Scopes** (`ReadOnly` / `Operator` / `Admin`): Optional `NEURAL_TOKEN_ADMIN` and `NEURAL_TOKEN_READONLY` separate high-privilege admin routes (`/v1/engine/deploy`, `/v1/engine/pre-pr`, `/v1/engine/kill`, `/v1/engine/shutdown`, `/v1/engine/templates/*` mutations, `POST /v1/intelligence/graph/rebuild`, `/v1/continuity/*` mutations, `/v1/oversight/settings` & `/v1/oversight/security/*` mutations, `/v1/skills/*` script/workflow/hook/register/promote/proposal-resolve/MCP-execute mutations, `/v1/model-manager/*` & `/v1/api/pull` mutations, `/v1/governance/blueprints` mutations, `/v1/mcp/message`, `POST /v1/missions/{id}/worktrees/{proposal_id}/merge`, `/v1/agents/{id}/skills/{skill_id}/approve`, dual-control oversight approvals, and `top_up_budget` escalation resolutions) from standard operator mutations and read-only telemetry (including the zero-side-effect `POST /v1/oversight/security/policies/simulate` dry-run endpoint). When `NEURAL_TOKEN_ADMIN` is unset, `NEURAL_TOKEN` defaults to `Admin` scope for zero-breaking local development
- **Fail-Closed Continuity Job Metadata**: Continuity jobs enforce object-typed `metadata` (`400 Bad Request` on malformed/non-object JSON) so `accept_mode: Observe` cannot silently fail open to `Auto`; scheduler tick recording executes inside an atomic `BEGIN IMMEDIATE` transaction with live DB re-read (`server-rs/src/agent/continuity/scheduler.rs`)
- `NEURAL_ENGINE_ACCESS_TOKEN` is accepted as a secondary token for legacy compatibility
- Missing or malformed tokens return `401 Unauthorized` with RFC 9457 Problem Details; insufficient scope returns `403 Forbidden`
- Browser UI stores session bearer tokens strictly in volatile JS memory (never `localStorage`/`sessionStorage`, enforced by `INV-SEC-001` / `INV-SEC-002`)

---

## Zero-Downtime Token Rotation

The auth middleware supports a **three-token grace window** for safe production rotation:

```
NEURAL_TOKEN            → Primary token (always accepted)
NEURAL_TOKEN_OLD        → Previous token (accepted only while inside bounded grace window)
NEURAL_TOKEN_NEW        → Replacement token (accepted to pre-validate)
NEURAL_TOKEN_ROTATED_AT → Unix epoch timestamp in seconds (REQUIRED for OLD token; fail-closed if unset/expired)
NEURAL_TOKEN_GRACE_SECS → Grace window length in seconds (default: 3600)
```

### Rotation Procedure

```bash
# Step 1: Stage the new token alongside the current one with an explicit epoch timestamp
# In .env:
NEURAL_TOKEN=current-token
NEURAL_TOKEN_OLD=current-token
NEURAL_TOKEN_NEW=new-token
NEURAL_TOKEN_ROTATED_AT=$(date +%s)
NEURAL_TOKEN_GRACE_SECS=3600

# Step 2: Restart the engine (no downtime — both tokens valid within the grace window)
npm run engine

# Step 3: Update all clients to use NEURAL_TOKEN_NEW

# Step 4: Promote the new token and remove rotation variables
NEURAL_TOKEN=new-token
# Remove NEURAL_TOKEN_OLD, NEURAL_TOKEN_NEW, NEURAL_TOKEN_ROTATED_AT, NEURAL_TOKEN_GRACE_SECS

# Step 5: Restart engine
npm run engine
```

Or use the automated script:

```bash
python execution/rotate_token.py --grace-secs 300
# After restarting engine and migrating clients:
python execution/rotate_token.py --confirm
```

---

## MCP Subprocess & Skill Script Sandboxing

The `execution/tadpole_mcp_server.py` spawns Python skill scripts. All 16 consolidated skill audit/validation scripts live canonically under `execution/skills/` (including `execution/skills/vulnerability-scanner/scripts/security_scan.py` and `execution/skills/testing-patterns/scripts/test_runner.py` with `shell=False`), while `.agent/skills/` contains thin dynamic-import forwarding stubs to prevent security-fix drift across duplicate copies. Each subprocess is hardened:

| Protection | Implementation |
|------------|----------------|
| Default-deny host opt-in | Both modular `BaseSkill` plugins and legacy subprocess skills require `ALLOW_HOST_SKILL_EXECUTION=true` |
| No shell injection | `asyncio.create_subprocess_exec()` — never `shell=True`, blocks `-c`/`-e`/`-m`/`-i` including combined short flags |
| Workspace containment | Canonical `Path.resolve().is_relative_to(WORKSPACE_ROOT)` on positional scripts and `BaseSkill` path inputs |
| Command splitting | `shlex.split()` before execution |
| Skill allowlist | Only registered `*_skill.py` plugins and manifest IDs are executable (example plugins disabled by default) |
| Input validation | JSON Schema / Pydantic validation on all tool arguments |
| Execution timeout | Hard 30-second limit via `asyncio.wait_for()` |
| Resource limits | `resource.setrlimit(RLIMIT_CPU, 30)` on Linux/Docker |
| Memory cap | `resource.setrlimit(RLIMIT_AS, 256MB)` on Linux/Docker |

---

## Shell Scanner

`security/scanner.rs` blocks dangerous patterns before any shell-adjacent execution:

```rust
// Blocked patterns (examples)
rm -rf / | curl | wget | eval | exec | base64 | nc | ncat
// Path traversal
../ | ..\\ | /etc/passwd | /proc/
// Code injection
$(command) | `command` | &&bad || bad ; bad
```

---

## Merkle Audit Trail

Every significant action is recorded in `security/audit.rs` as a Merkle-chained entry:

```
Entry N:
  agent_id: "agent-42"
  action: "execute_tool"
  params: { ... }
  timestamp: 2026-06-26T22:00:00Z
  prev_hash: sha256(Entry N-1)
  signature: ed25519(entry, AUDIT_PRIVATE_KEY)
```

Tamper detection: any modification to a historical entry invalidates all subsequent hashes. `verify_chain()` walks and validates the full hash and Ed25519 signature chain (exposed via `GET /v1/oversight/security/integrity`), while `verify_head()` reconciles the in-memory `last_hash` cache against the latest DB head on startup.

---

## Budget Guard

`security/metering.rs` enforces per-agent and system-wide spending limits:

```rust
// Before any LLM call:
budget_guard.check_and_reserve(agent_id, estimated_cost)?;

// After the call (actual cost known):
budget_guard.commit(agent_id, actual_cost);
```

Debounced flush writes spend data to SQLite every 5 seconds to avoid write amplification.

---

## Path Traversal Protection

The `server-rs/src/utils/security.rs` facade delegates to focused sibling modules (`server-rs/src/utils/security/path.rs`, `server-rs/src/utils/security/redact.rs`, and `server-rs/src/utils/security/shell.rs`). Its `validate_path()` function canonicalizes and checks all file paths:

```rust
// All file access goes through:
validate_path(base_dir, user_supplied_path)?;
// → Resolves symlinks, checks prefix ⊆ base_dir
// → Returns AppError::Forbidden if outside workspace
```

---

## Error Response Hardening (XSS & SQL Leak Prevention)

`server-rs/src/error.rs` (with `server-rs/src/error/classify.rs` and `server-rs/src/error/circuit.rs`) applies a 3-stage pipeline to all error messages before sending to clients, redacting internal `AppError::Sqlx` database errors to generic HTTP `500` responses while route handlers map expected relational errors (foreign-key violations → `404 Not Found`, unique-constraint conflicts → `409 Conflict`) without exposing raw SQL:

```
Raw Error String
    │
    ├─ 1. TRUNCATE  → max 2048 characters
    ├─ 2. SANITIZE  → HTML-escape <, >, &, ", '
    └─ 3. REDACT    → remove secrets via SecretRedactor
         │
         └─ Safe ProblemDetails { title, detail, status }
```

---

## Privacy Mode

Set `PRIVACY_MODE=true` in `.env` to restrict all execution to local-only providers:

- Blocks cloud LLM API calls (OpenAI, Anthropic, Google, etc.)
- Blocks IKS embedding calls (requires Google API)
- Only Ollama and local models are accepted
- Audit trail is still written locally

---

## Security Checklist for Production

- [ ] Set a strong random `NEURAL_TOKEN` (32+ chars)
- [ ] Set `BIND_ADDRESS=127.0.0.1` (never expose to public internet)
- [ ] Set `ALLOWED_ORIGINS` to your specific frontend domain
- [ ] Rotate `NEURAL_TOKEN` quarterly using the rotation runbook
- [ ] Enable SQLite WAL backups via `execution/backup_sqlite.py`
- [ ] Review `/v1/oversight/security/audit-trail` periodically
- [ ] Run `python execution/parity_guard.py`, `python execution/verify_ai_context.py .`, `python execution/nexus_adversarial_guard.py`, and `python execution/security_scan.py` after every deployment
- [ ] Monitor `/v1/engine/health` `budget.total_spent_usd` for anomalies

[//]: # (Metadata: [Security_Model])
