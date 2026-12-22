-- Command & Governance v2 Migration (10/10 Sovereign Control Plane)
-- Strict LF line endings for SQLx checksum parity across Windows and Linux.

ALTER TABLE oversight_log ADD COLUMN decision_context TEXT;
ALTER TABLE oversight_log ADD COLUMN dual_control_required INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS policy_rules (
    id TEXT PRIMARY KEY,
    priority INTEGER NOT NULL DEFAULT 100,
    tool_pattern TEXT NOT NULL,
    path_glob TEXT,
    agent_id TEXT,
    action TEXT NOT NULL CHECK(action IN ('allow', 'prompt', 'dual_control', 'deny')),
    require_admin INTEGER NOT NULL DEFAULT 0,
    require_aletheia INTEGER NOT NULL DEFAULT 0,
    max_cost_usd REAL,
    enabled INTEGER NOT NULL DEFAULT 1,
    description TEXT,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_policy_rules_priority ON policy_rules(enabled, priority ASC);

INSERT OR IGNORE INTO policy_rules (id, priority, tool_pattern, path_glob, agent_id, action, require_admin, require_aletheia, max_cost_usd, enabled, description) VALUES
    ('rule-critical-auth', 10, '*', 'server-rs/src/middleware/auth.rs', NULL, 'dual_control', 1, 1, NULL, 1, 'Dual-control required for authentication middleware edits'),
    ('rule-critical-security', 11, '*', 'server-rs/src/security/**', NULL, 'dual_control', 1, 1, NULL, 1, 'Dual-control required for security subsystem edits'),
    ('rule-critical-migrations', 12, '*', 'server-rs/migrations/**', NULL, 'dual_control', 1, 1, NULL, 1, 'Dual-control required for database migration edits'),
    ('rule-critical-workflows', 13, '*', '.github/workflows/**', NULL, 'dual_control', 1, 1, NULL, 1, 'Dual-control required for CI/CD workflow edits'),
    ('rule-critical-cargo', 14, '*', 'Cargo.toml', NULL, 'dual_control', 1, 1, NULL, 1, 'Dual-control required for root Cargo workspace manifest edits');

CREATE TABLE IF NOT EXISTS worktree_proposals (
    id TEXT PRIMARY KEY,
    mission_id TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    branch_name TEXT NOT NULL,
    worktree_path TEXT NOT NULL,
    base_commit TEXT NOT NULL,
    diff_sha256 TEXT NOT NULL,
    diff_preview TEXT NOT NULL DEFAULT '',
    files_changed INTEGER NOT NULL DEFAULT 0,
    insertions INTEGER NOT NULL DEFAULT 0,
    deletions INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'open' CHECK(status IN ('open', 'merged', 'discarded', 'conflict')),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    resolved_at TEXT,
    resolved_by TEXT,
    FOREIGN KEY (mission_id) REFERENCES mission_history(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_worktree_proposals_mission ON worktree_proposals(mission_id, status);
CREATE INDEX IF NOT EXISTS idx_worktree_proposals_status ON worktree_proposals(status, created_at DESC);

CREATE TABLE IF NOT EXISTS oversight_escalations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('verifier_disagreement', 'file_lease_conflict', 'budget_envelope', 'doom_loop')),
    mission_id TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    agents_json TEXT NOT NULL DEFAULT '[]',
    evidence_json TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'open' CHECK(status IN ('open', 'resolved', 'cancelled', 'timeout')),
    resolution TEXT,
    resolution_note TEXT,
    resolved_by TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    resolved_at TEXT,
    FOREIGN KEY (mission_id) REFERENCES mission_history(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_oversight_escalations_mission ON oversight_escalations(mission_id, status);
CREATE INDEX IF NOT EXISTS idx_oversight_escalations_status ON oversight_escalations(status, created_at DESC);
