/**
 * @docs ARCHITECTURE:UI
 *
 * ### AI Assist Note
 * **Policy-as-Code & Dry-Run Simulator Panel**: Displays prioritized declarative
 * `policy_rules` governing tool execution, path globs, and dual-control requirements,
 * and provides a zero-side-effect simulator against `POST /v1/oversight/security/policies/simulate`.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Policy rule fetch error or simulator validation error.
 * - **Telemetry Link**: Search `[Policy_Rules_Panel]` in console logs.
 */

import React, { useEffect, useState, useCallback } from 'react';
import { Shield, Play, Plus, Trash2, RefreshCcw, CheckCircle2, AlertTriangle } from 'lucide-react';
import {
    oversight_api_service,
    type PolicyRuleRecord,
    type PolicySimulateResult,
} from '../../services/oversight_api_service';

export const Policy_Rules_Panel: React.FC = () => {
    const [rules, setRules] = useState<PolicyRuleRecord[]>([]);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);

    // Dry-Run Simulator state
    const [simTool, setSimTool] = useState('write_file');
    const [simPath, setSimPath] = useState('server-rs/src/security/permissions.rs');
    const [simAgent, setSimAgent] = useState('');
    const [simCost, setSimCost] = useState('');
    const [simRunning, setSimRunning] = useState(false);
    const [simResult, setSimResult] = useState<PolicySimulateResult | null>(null);

    // New Rule Composer state
    const [showComposer, setShowComposer] = useState(false);
    const [newId, setNewId] = useState('');
    const [newPriority, setNewPriority] = useState('50');
    const [newToolPattern, setNewToolPattern] = useState('write_*');
    const [newPathGlob, setNewPathGlob] = useState('');
    const [newAction, setNewAction] = useState<'allow' | 'prompt' | 'dual_control' | 'deny'>('dual_control');
    const [newDescription, setNewDescription] = useState('');
    const [savingRule, setSavingRule] = useState(false);

    const loadRules = useCallback(async () => {
        setLoading(true);
        setError(null);
        try {
            const loaded = await oversight_api_service.get_policy_rules();
            setRules(loaded);
        } catch (err: unknown) {
            setError(err instanceof Error ? err.message : 'Failed to load declarative policy rules');
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        void Promise.resolve().then(() => loadRules());
    }, [loadRules]);

    const handleSimulate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!simTool.trim()) return;
        setSimRunning(true);
        setError(null);
        try {
            const parsedCost = simCost.trim() ? Number(simCost) : undefined;
            const res = await oversight_api_service.simulate_policy({
                tool_name: simTool.trim(),
                path: simPath.trim() || undefined,
                agent_id: simAgent.trim() || undefined,
                estimated_cost_usd: Number.isFinite(parsedCost) ? parsedCost : undefined,
            });
            setSimResult(res);
        } catch (err: unknown) {
            setError(err instanceof Error ? err.message : 'Simulation failed');
        } finally {
            setSimRunning(false);
        }
    };

    const handleSaveRule = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!newId.trim() || !newToolPattern.trim()) return;
        setSavingRule(true);
        setError(null);
        try {
            await oversight_api_service.upsert_policy_rule({
                id: newId.trim(),
                priority: Number.parseInt(newPriority, 10) || 100,
                tool_pattern: newToolPattern.trim(),
                path_glob: newPathGlob.trim() || null,
                agent_id: null,
                action: newAction,
                require_admin: newAction === 'dual_control',
                require_aletheia: newAction === 'dual_control',
                max_cost_usd: null,
                enabled: true,
                description: newDescription.trim() || null,
            });
            setNewId('');
            setNewPathGlob('');
            setNewDescription('');
            setShowComposer(false);
            await loadRules();
        } catch (err: unknown) {
            setError(err instanceof Error ? err.message : 'Failed to save policy rule (Admin scope required)');
        } finally {
            setSavingRule(false);
        }
    };

    const handleDeleteRule = async (id: string) => {
        setError(null);
        try {
            await oversight_api_service.delete_policy_rule(id);
            await loadRules();
        } catch (err: unknown) {
            setError(err instanceof Error ? err.message : 'Failed to delete policy rule');
        }
    };

    const actionBadgeClass = (action: string) => {
        switch (action) {
            case 'deny':
                return 'bg-rose-500/15 border-rose-500/40 text-rose-300';
            case 'dual_control':
                return 'bg-amber-500/15 border-amber-500/40 text-amber-300';
            case 'allow':
                return 'bg-emerald-500/15 border-emerald-500/40 text-emerald-300';
            default:
                return 'bg-indigo-500/15 border-indigo-500/40 text-indigo-300';
        }
    };

    return (
        <div
            data-testid="policy-rules-panel"
            className="bg-[#0a0a0a] border border-zinc-800/60 rounded-2xl p-6 space-y-5"
        >
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-2.5">
                    <Shield className="w-4 h-4 text-indigo-400" />
                    <div>
                        <h2 className="text-xs font-bold uppercase tracking-widest text-zinc-200">
                            Declarative Policy-as-Code &amp; Dry-Run Simulator
                        </h2>
                        <p className="text-[11px] text-zinc-400">
                            Evaluated in ascending priority before tool execution. Dual-control rules require Admin scope.
                        </p>
                    </div>
                </div>
                <div className="flex items-center gap-2">
                    <button
                        type="button"
                        onClick={() => setShowComposer((prev) => !prev)}
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold bg-indigo-500/15 hover:bg-indigo-500/25 text-indigo-200 border border-indigo-500/30 transition-colors"
                    >
                        <Plus className="w-3.5 h-3.5" />
                        <span>{showComposer ? 'Close Rule Editor' : 'Add Rule'}</span>
                    </button>
                    <button
                        type="button"
                        onClick={() => void loadRules()}
                        aria-label="Reload declarative policy rules"
                        className="p-2 rounded-lg border border-zinc-800 hover:bg-zinc-900 text-zinc-300 transition-colors"
                    >
                        <RefreshCcw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
                    </button>
                </div>
            </div>

            {error && (
                <div
                    role="alert"
                    className="flex items-center gap-2 px-3 py-2 rounded-lg bg-rose-500/10 border border-rose-500/30 text-xs text-rose-200"
                >
                    <AlertTriangle className="w-4 h-4 text-rose-400 shrink-0" />
                    <span>{error}</span>
                </div>
            )}

            {showComposer && (
                <form
                    onSubmit={(e) => void handleSaveRule(e)}
                    className="grid grid-cols-1 md:grid-cols-6 gap-3 p-4 rounded-xl bg-zinc-950/70 border border-zinc-800/70"
                >
                    <input
                        type="text"
                        required
                        value={newId}
                        onChange={(e) => setNewId(e.target.value)}
                        placeholder="Rule ID (e.g. prod-deploy-lock)"
                        aria-label="Policy rule ID"
                        className="md:col-span-2 px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                    <input
                        type="number"
                        value={newPriority}
                        onChange={(e) => setNewPriority(e.target.value)}
                        placeholder="Priority"
                        aria-label="Policy rule priority"
                        className="px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100"
                    />
                    <input
                        type="text"
                        required
                        value={newToolPattern}
                        onChange={(e) => setNewToolPattern(e.target.value)}
                        placeholder="Tool glob (e.g. write_*)"
                        aria-label="Tool pattern"
                        className="px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                    <select
                        value={newAction}
                        onChange={(e) => setNewAction(e.target.value as 'allow' | 'prompt' | 'dual_control' | 'deny')}
                        aria-label="Policy action"
                        className="px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100"
                    >
                        <option value="dual_control">dual_control</option>
                        <option value="prompt">prompt</option>
                        <option value="deny">deny</option>
                        <option value="allow">allow</option>
                    </select>
                    <button
                        type="submit"
                        disabled={savingRule}
                        className="px-3 py-1.5 rounded-lg text-xs font-semibold bg-emerald-500/20 hover:bg-emerald-500/30 text-emerald-200 border border-emerald-500/40 disabled:opacity-50"
                    >
                        {savingRule ? 'Saving...' : 'Save Rule'}
                    </button>
                    <input
                        type="text"
                        value={newPathGlob}
                        onChange={(e) => setNewPathGlob(e.target.value)}
                        placeholder="Optional path glob (e.g. server-rs/src/security/**)"
                        aria-label="Path glob"
                        className="md:col-span-3 px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                    <input
                        type="text"
                        value={newDescription}
                        onChange={(e) => setNewDescription(e.target.value)}
                        placeholder="Human description / audit rationale"
                        aria-label="Rule description"
                        className="md:col-span-3 px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                </form>
            )}

            {/* Policy Rules Table */}
            <div className="overflow-x-auto rounded-xl border border-zinc-800/60">
                <table className="w-full text-left text-xs">
                    <thead className="bg-zinc-950 text-[10px] uppercase tracking-wider text-zinc-400 font-mono">
                        <tr>
                            <th className="px-3 py-2">Pri</th>
                            <th className="px-3 py-2">Rule ID</th>
                            <th className="px-3 py-2">Tool</th>
                            <th className="px-3 py-2">Path Glob</th>
                            <th className="px-3 py-2">Action</th>
                            <th className="px-3 py-2 text-right">Ops</th>
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-zinc-800/50">
                        {rules.length === 0 ? (
                            <tr>
                                <td colSpan={6} className="px-3 py-4 text-center text-zinc-400">
                                    {loading ? 'Loading declarative policy rules...' : 'No declarative policy rules configured.'}
                                </td>
                            </tr>
                        ) : (
                            rules.map((rule) => (
                                <tr key={rule.id} className="hover:bg-zinc-950/60">
                                    <td className="px-3 py-2 font-mono text-zinc-300">{rule.priority}</td>
                                    <td className="px-3 py-2 font-mono text-zinc-200">{rule.id}</td>
                                    <td className="px-3 py-2 font-mono text-indigo-300">{rule.tool_pattern}</td>
                                    <td className="px-3 py-2 font-mono text-zinc-400">{rule.path_glob || '*'}</td>
                                    <td className="px-3 py-2">
                                        <span className={`inline-flex px-2 py-0.5 rounded border text-[10px] font-bold uppercase ${actionBadgeClass(rule.action)}`}>
                                            {rule.action}
                                        </span>
                                    </td>
                                    <td className="px-3 py-2 text-right">
                                        <button
                                            type="button"
                                            onClick={() => void handleDeleteRule(rule.id)}
                                            aria-label={`Delete policy rule ${rule.id}`}
                                            className="p-1.5 rounded hover:bg-rose-500/15 text-zinc-400 hover:text-rose-300 transition-colors"
                                        >
                                            <Trash2 className="w-3.5 h-3.5" />
                                        </button>
                                    </td>
                                </tr>
                            ))
                        )}
                    </tbody>
                </table>
            </div>

            {/* Dry-Run Simulator */}
            <form
                onSubmit={(e) => void handleSimulate(e)}
                className="p-4 rounded-xl bg-zinc-950/70 border border-zinc-800/70 space-y-3"
            >
                <div className="text-[11px] font-bold uppercase tracking-wider text-zinc-300">
                    Dry-Run Policy Simulator (Zero Side Effects)
                </div>
                <div className="grid grid-cols-1 md:grid-cols-5 gap-2.5">
                    <input
                        type="text"
                        value={simTool}
                        onChange={(e) => setSimTool(e.target.value)}
                        placeholder="Tool name (e.g. write_file)"
                        aria-label="Simulate tool name"
                        className="px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                    <input
                        type="text"
                        value={simPath}
                        onChange={(e) => setSimPath(e.target.value)}
                        placeholder="Target path (optional)"
                        aria-label="Simulate target path"
                        className="md:col-span-2 px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                    <input
                        type="text"
                        value={simAgent}
                        onChange={(e) => setSimAgent(e.target.value)}
                        placeholder="Agent ID (optional)"
                        aria-label="Simulate agent ID"
                        className="px-3 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                    />
                    <div className="flex gap-2">
                        <input
                            type="number"
                            step="0.01"
                            value={simCost}
                            onChange={(e) => setSimCost(e.target.value)}
                            placeholder="Est $"
                            aria-label="Simulate estimated USD cost"
                            className="w-20 px-2 py-1.5 rounded-lg bg-zinc-900 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                        />
                        <button
                            type="submit"
                            disabled={simRunning}
                            data-testid="simulate-policy-btn"
                            className="flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold bg-cyan-500/15 hover:bg-cyan-500/25 text-cyan-200 border border-cyan-500/30 disabled:opacity-50"
                        >
                            <Play className="w-3.5 h-3.5" />
                            <span>{simRunning ? 'Testing...' : 'Simulate'}</span>
                        </button>
                    </div>
                </div>

                {simResult && (
                    <div
                        data-testid="policy-simulation-result"
                        className="flex flex-wrap items-center justify-between gap-2 px-3 py-2.5 rounded-lg bg-zinc-900/70 border border-zinc-800 text-xs"
                    >
                        <div className="flex items-center gap-2">
                            <CheckCircle2 className="w-4 h-4 text-cyan-400 shrink-0" />
                            <span className={`px-2 py-0.5 rounded border text-[10px] font-bold uppercase ${actionBadgeClass(simResult.effective_action)}`}>
                                {simResult.effective_action}
                            </span>
                            <span className="text-zinc-200">{simResult.reason}</span>
                        </div>
                        <div className="flex items-center gap-2 text-[10px] font-mono text-zinc-400">
                            <span>Rule: {simResult.matched_rule_id || 'permission_policies'}</span>
                            {simResult.require_admin && (
                                <span className="px-1.5 py-0.5 rounded bg-amber-500/15 border border-amber-500/30 text-amber-300">
                                    ADMIN REQUIRED
                                </span>
                            )}
                            {simResult.require_aletheia && (
                                <span className="px-1.5 py-0.5 rounded bg-indigo-500/15 border border-indigo-500/30 text-indigo-300">
                                    ALETHEIA GATE
                                </span>
                            )}
                        </div>
                    </div>
                )}
            </form>
        </div>
    );
};

// Metadata: [Policy_Rules_Panel]
