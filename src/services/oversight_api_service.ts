/**
 * @docs ARCHITECTURE:Services
 * 
 * ### AI Assist Note
 * **Oversight Domain API Service**: Frontend API client for calling oversight,
 * audit trail, settings configuration, and health metrics endpoints.
 * 
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Ledger truncation or empty audit trail due to network limits.
 * - **Telemetry Link**: Search `[oversight_api_service]` in console logs.
 */

import { api_request } from './base_api_service';
import type { Audit_Entry, Agent_Health, Quotas, Quota_Details } from './system_api_service';

export interface OversightSettings {
    auto_approve_safe_skills: boolean;
    privacy_mode?: boolean;
    max_agents?: number;
    max_clusters?: number;
    max_swarm_depth?: number;
    max_task_length?: number;
    default_budget_usd?: number;
}

export interface PolicyRuleRecord {
    id: string;
    priority: number;
    tool_pattern: string;
    path_glob?: string | null;
    agent_id?: string | null;
    action: 'allow' | 'prompt' | 'dual_control' | 'deny';
    require_admin: boolean;
    require_aletheia: boolean;
    max_cost_usd?: number | null;
    enabled: boolean;
    description?: string | null;
    updated_at?: string | null;
}

export interface PolicySimulateRequest {
    tool_name: string;
    path?: string;
    agent_id?: string;
    estimated_cost_usd?: number;
}

export interface PolicySimulateResult {
    matched_rule_id: string | null;
    effective_action: string;
    mode: string;
    require_admin: boolean;
    require_aletheia: boolean;
    reason: string;
    dry_run: boolean;
}

export interface WorktreeProposalRecord {
    id: string;
    mission_id: string;
    agent_id: string;
    branch_name: string;
    base_ref: string;
    worktree_path: string;
    status: 'open' | 'merged' | 'discarded' | 'conflict';
    diff_hash: string;
    files_changed: number;
    additions: number;
    deletions: number;
    diff_preview?: string | null;
    created_at: string;
    resolved_at?: string | null;
    resolved_by?: string | null;
}

export interface EscalationRecord {
    id: string;
    mission_id: string;
    agent_id: string;
    reason: 'verifier_disagreement' | 'file_lease_conflict' | 'doom_loop' | 'budget_envelope' | string;
    summary: string;
    recommended_action?: string | null;
    status: 'open' | 'resolved' | 'expired';
    resolution_action?: string | null;
    resolution_notes?: string | null;
    created_at: string;
    resolved_at?: string | null;
    resolved_by?: string | null;
}

export const oversight_api_service = {
    /**
     * get_pending_oversight
     * Fetches actions awaiting human approval.
     */
    get_pending_oversight: async (): Promise<unknown[]> => {
        try {
            const res = await api_request<unknown | unknown[]>('/v1/oversight/pending', { method: 'GET' });
            return Array.isArray(res) ? res : ((res as { data?: unknown[] }).data || []);
        } catch (error) {
            console.error('[oversight_api_service] Failed to fetch pending oversight actions:', error);
            throw error;
        }
    },

    /**
     * get_oversight_ledger
     * Fetches the historical ledger of all oversight decisions.
     * Requests up to 10000 items to ensure accurate statistics and avoid card truncation.
     */
    get_oversight_ledger: async (): Promise<unknown[]> => {
        try {
            const res = await api_request<unknown | unknown[]>('/v1/oversight/ledger?per_page=10000', { method: 'GET' });
            return Array.isArray(res) ? res : ((res as { data?: unknown[] }).data || []);
        } catch (error) {
            console.error('[oversight_api_service] Failed to fetch oversight ledger:', error);
            throw error;
        }
    },

    /**
     * decide_oversight
     * Records a decision (approve/reject) for a pending oversight action, optionally with user answer,
     * mission-scoped lease, or edited parameters. Preserves exact INV-001 wire shape when opts is omitted.
     */
    decide_oversight: async (
        id: string,
        decision: 'approved' | 'rejected',
        answer?: string,
        opts?: { scope?: 'once' | 'mission'; edited_params?: Record<string, unknown> }
    ): Promise<void> => {
        const body: Record<string, unknown> = { decision };
        if (answer !== undefined) body.answer = answer;
        if (opts?.scope !== undefined) body.scope = opts.scope;
        if (opts?.edited_params !== undefined) body.edited_params = opts.edited_params;
        await api_request(`/v1/oversight/${id}/decide`, {
            method: 'POST',
            body: JSON.stringify(body)
        });
    },

    /**
     * get_security_quotas
     * Returns aggregate security quotas (budget vs spent).
     */
    get_security_quotas: async (): Promise<Quotas> => {
        return api_request<Quotas>('/v1/oversight/security/quotas', { method: 'GET' });
    },

    /**
     * update_security_quota
     * Updates a specific security quota for an entity.
     */
    update_security_quota: async (entity_id: string, budget_usd: number): Promise<{ status: string }> => {
        return api_request<{ status: string }>(`/v1/oversight/security/quotas/${entity_id}`, {
            method: 'PUT',
            body: JSON.stringify({ budget_usd })
        });
    },

    /**
     * get_mission_quotas
     * Returns all registered mission quotas.
     */
    get_mission_quotas: async (): Promise<{ quotas: Quota_Details[] }> => {
        return api_request<{ quotas: Quota_Details[] }>('/v1/oversight/security/missions/quotas', { method: 'GET' });
    },

    /**
     * update_mission_quota
     * Updates the budget quota for a specific mission cluster.
     */
    update_mission_quota: async (cluster_id: string, budget_usd: number): Promise<{ status: string }> => {
        return api_request<{ status: string }>(`/v1/oversight/security/missions/${cluster_id}/quota`, {
            method: 'PUT',
            body: JSON.stringify({ budget_usd })
        });
    },

    /**
     * get_audit_trail
     * Returns the full historical audit trail.
     */
    get_audit_trail: async (page = 1, per_page = 50): Promise<{ data: Audit_Entry[]; total: number }> => {
        try {
            return await api_request<{ data: Audit_Entry[]; total: number }>(`/v1/oversight/security/audit-trail?page=${page}&per_page=${per_page}`, { method: 'GET' });
        } catch (error) {
            console.error('[oversight_api_service] Failed to fetch audit trail:', error);
            throw error;
        }
    },

    /**
     * get_agent_health
     * Returns health metrics for all agents.
     */
    get_agent_health: async (): Promise<{ agents: Agent_Health[] }> => {
        try {
            return await api_request<{ agents: Agent_Health[] }>('/v1/oversight/security/health', { method: 'GET' });
        } catch (error) {
            console.error('[oversight_api_service] Failed to fetch agent health metrics:', error);
            throw error;
        }
    },

    /**
     * get_integrity_status
     * Checks the Merkle chain integrity status.
     */
    get_integrity_status: async (): Promise<{ integrity_score: number, status: string, verified_count: number, total_count: number }> => {
        try {
            return await api_request<{ integrity_score: number, status: string, verified_count: number, total_count: number }>('/v1/oversight/security/integrity', { method: 'GET' });
        } catch (error) {
            console.error('[oversight_api_service] Failed to fetch integrity status:', error);
            throw error;
        }
    },

    /**
     * update_governance_settings
     * Updates global governance and oversight settings.
     * Hardened payload parameter to type-safe OversightSettings to prevent privilege escalation.
     */
    update_governance_settings: async (settings: OversightSettings): Promise<unknown> => {
        return api_request('/v1/oversight/settings', {
            method: 'PUT',
            body: JSON.stringify(settings)
        });
    },

    get_policy_rules: async (): Promise<PolicyRuleRecord[]> => {
        const res = await api_request<{ rules?: PolicyRuleRecord[] }>('/v1/oversight/security/policy-rules', { method: 'GET' });
        return Array.isArray(res.rules) ? res.rules : [];
    },

    upsert_policy_rule: async (rule: Omit<PolicyRuleRecord, 'updated_at'>): Promise<{ status: string; id: string }> => {
        return api_request<{ status: string; id: string }>('/v1/oversight/security/policy-rules', {
            method: 'PUT',
            body: JSON.stringify(rule)
        });
    },

    delete_policy_rule: async (id: string): Promise<{ status: string; id: string }> => {
        return api_request<{ status: string; id: string }>(`/v1/oversight/security/policy-rules/${encodeURIComponent(id)}`, {
            method: 'DELETE'
        });
    },

    simulate_policy: async (payload: PolicySimulateRequest): Promise<PolicySimulateResult> => {
        return api_request<PolicySimulateResult>('/v1/oversight/security/policies/simulate', {
            method: 'POST',
            body: JSON.stringify(payload)
        });
    },

    list_worktree_proposals: async (mission_id?: string): Promise<WorktreeProposalRecord[]> => {
        const url = mission_id
            ? `/v1/missions/${encodeURIComponent(mission_id)}/worktrees`
            : '/v1/missions/all/worktrees';
        const res = await api_request<{ proposals?: WorktreeProposalRecord[] }>(url, { method: 'GET' });
        return Array.isArray(res.proposals) ? res.proposals : [];
    },

    merge_worktree_proposal: async (mission_id: string, proposal_id: string): Promise<{ status: string; merged_commit?: string }> => {
        return api_request<{ status: string; merged_commit?: string }>(
            `/v1/missions/${encodeURIComponent(mission_id)}/worktrees/${encodeURIComponent(proposal_id)}/merge`,
            { method: 'POST', body: JSON.stringify({ confirm: true }) }
        );
    },

    discard_worktree_proposal: async (mission_id: string, proposal_id: string): Promise<{ status: string }> => {
        return api_request<{ status: string }>(
            `/v1/missions/${encodeURIComponent(mission_id)}/worktrees/${encodeURIComponent(proposal_id)}/discard`,
            { method: 'POST', body: JSON.stringify({}) }
        );
    },

    list_escalations: async (status?: string): Promise<EscalationRecord[]> => {
        const qs = status ? `?status=${encodeURIComponent(status)}` : '';
        const res = await api_request<{ escalations?: EscalationRecord[] }>(
            `/v1/oversight/escalations${qs}`,
            { method: 'GET' }
        );
        return Array.isArray(res.escalations) ? res.escalations : [];
    },

    resolve_escalation: async (
        id: string,
        payload: {
            action: 'resume' | 'abort' | 'top_up_budget' | 'reassign';
            notes?: string;
            top_up_usd?: number;
        }
    ): Promise<{ status: string; id: string }> => {
        return api_request<{ status: string; id: string }>(
            `/v1/oversight/escalations/${encodeURIComponent(id)}/resolve`,
            {
                method: 'POST',
                body: JSON.stringify(payload),
            }
        );
    }
};
