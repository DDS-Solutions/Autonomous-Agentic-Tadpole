/**
 * @docs ARCHITECTURE:Security
 *
 * ### AI Assist Note
 * **INV-009: Command & Governance v2 Invariant Suite**: Statically enforces all five
 * Command & Governance architectural invariants across the Rust engine, SQLite migrations,
 * RBAC auth middleware, and frontend UI components.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Bypassed Admin gate on merge/top-up/dual-control, broken LF migration endings,
 *   or missing child-first cascade deletes on `worktree_proposals`/`oversight_escalations`.
 * - **Telemetry Link**: Search `[inv_009_command_governance]` in Vitest output.
 */

import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(__dirname, '../..');
const readText = (rel: string) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

describe('INV-009: Command & Governance v2 Architectural & Security Invariants', () => {
    it('enforces strict LF line endings on command_governance_v2 SQLite migration', () => {
        const raw = readText('server-rs/migrations/20261222000100_command_governance_v2.sql');
        expect(raw.includes('\r')).toBe(false);
        expect(raw).toContain('CREATE TABLE IF NOT EXISTS policy_rules');
        expect(raw).toContain('CREATE TABLE IF NOT EXISTS worktree_proposals');
        expect(raw).toContain('CREATE TABLE IF NOT EXISTS oversight_escalations');
    });

    it('enforces ReadOnly carve-out for policy simulation and Admin gate for worktree merge in auth.rs', () => {
        const auth = readText('server-rs/src/middleware/auth.rs');
        expect(auth).toContain('/oversight/security/policies/simulate');
        expect(auth).toContain('is_readonly_simulation');
        expect(auth).toContain('path.contains("/worktrees/")');
        expect(auth).toContain('path.ends_with("/merge")');
    });

    it('enforces dual-control Admin scope, restart durability, and blocks mission leases on dual-control items', () => {
        const queue = readText('server-rs/src/routes/oversight/queue.rs');
        expect(queue).toContain('dual_control_required');
        expect(queue).toContain('OperatorScope::Admin');
        expect(queue).toContain('ApprovalScope::Mission');
        expect(queue).toContain('hydrate_decision_context');
    });

    it('enforces complete_mission structured success gating in tool_batch.rs and allowlisted Mandate DoD checks', () => {
        const batch = readText('server-rs/src/agent/runner/intelligence/tool_batch.rs');
        expect(batch).toContain('execute_tool_with_status');
        expect(batch).toContain('name == "complete_mission" && tool_succeeded');

        const missionTools = readText('server-rs/src/agent/runner/mission_tools.rs');
        expect(missionTools).toContain('run_allowlisted_mandate_check');
        expect(missionTools).toContain('VerificationCheckKind::CargoCheck');
    });

    it('enforces child-first FK cascades for worktree_proposals and oversight_escalations in persistence and reaper', () => {
        const persistence = readText('server-rs/src/agent/persistence.rs');
        expect(persistence).toContain('DELETE FROM worktree_proposals');
        expect(persistence).toContain('DELETE FROM oversight_escalations');

        const reaper = readText('server-rs/src/agent/reaper.rs');
        expect(reaper).toContain('DELETE FROM worktree_proposals');
        expect(reaper).toContain('DELETE FROM oversight_escalations');
        expect(reaper).toContain('reaper-ttl');
    });

    it('enforces Admin authorization on budget top-up escalations and live micro-USD atomic propagation', () => {
        const esc = readText('server-rs/src/routes/oversight/escalations.rs');
        expect(esc).toContain('action == "top_up_budget"');
        expect(esc).toContain('principal.authorize_global()?');
        expect(esc).toContain('budget_limit_micro_usd');

        const oversight = readText('server-rs/src/agent/runner/oversight.rs');
        expect(oversight).toContain('EscalationDropGuard');
        expect(oversight).toContain('await_budget_envelope_escalation');
    });
});

// Metadata: [inv_009_command_governance]
