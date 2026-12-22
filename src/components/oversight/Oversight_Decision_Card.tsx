/**
 * @docs ARCHITECTURE:Interface
 *
 * ### AI Assist Note
 * **Oversight Decision Context Card**: Displays pre-computed decision enrichment
 * (redacted diff preview, Symbol Graph blast radius, impacted tests, mission budget
 * consumption, and dual-control badge) inside pending HITL approval rows.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Missing or partial enrichment fields degrade gracefully without hiding approve/reject actions.
 * - **Telemetry Link**: Search `[Oversight_Decision_Card]` in UI logs.
 */

import React, { useState } from 'react';
import { ChevronDown, ChevronRight, ShieldAlert, GitBranch, TestTube2, DollarSign } from 'lucide-react';
import type { OversightDecisionContext } from '../../data/mock_oversight';

interface Oversight_Decision_Card_Props {
    entry_id: string;
    context?: OversightDecisionContext;
}

export const Oversight_Decision_Card: React.FC<Oversight_Decision_Card_Props> = ({
    entry_id,
    context,
}) => {
    const [show_diff, set_show_diff] = useState(true);

    if (!context) return null;

    const has_blast = typeof context.blast_radius_count === 'number' && context.blast_radius_count > 0;
    const tests_count = context.impacted_tests?.length ?? 0;
    const has_budget =
        typeof context.mission_budget_usd === 'number' && context.mission_budget_usd > 0;
    const spent = context.mission_cost_usd ?? 0;
    const budget = context.mission_budget_usd ?? 0;
    const pct = has_budget ? Math.min(100, Math.round((spent / budget) * 100)) : 0;

    return (
        <div
            data-testid={`decision-context-${entry_id}`}
            className="mt-2 space-y-2 border-t border-zinc-800/80 pt-2"
        >
            <div className="flex items-center gap-2 flex-wrap">
                {context.dual_control_required && (
                    <span
                        data-testid={`dual-control-badge-${entry_id}`}
                        className="inline-flex items-center gap-1 text-[10px] font-mono font-bold uppercase tracking-wider px-2 py-0.5 rounded-md bg-rose-500/15 text-rose-300 border border-rose-500/40"
                    >
                        <ShieldAlert className="w-3 h-3" />
                        Dual-Control · Admin Required
                    </span>
                )}
                {has_blast && (
                    <span className="inline-flex items-center gap-1 text-[10px] font-mono font-semibold px-2 py-0.5 rounded-md bg-cyan-500/10 text-cyan-300 border border-cyan-500/30">
                        <GitBranch className="w-3 h-3" />
                        {context.blast_radius_count} Blast-Radius Callers
                    </span>
                )}
                {tests_count > 0 && (
                    <span className="inline-flex items-center gap-1 text-[10px] font-mono font-semibold px-2 py-0.5 rounded-md bg-amber-500/10 text-amber-300 border border-amber-500/30">
                        <TestTube2 className="w-3 h-3" />
                        {tests_count} Impacted Tests
                    </span>
                )}
                {has_budget && (
                    <span className="inline-flex items-center gap-1 text-[10px] font-mono font-semibold px-2 py-0.5 rounded-md bg-zinc-800 text-zinc-200 border border-zinc-700">
                        <DollarSign className="w-3 h-3 text-emerald-400" />
                        {spent.toFixed(3)} / {budget.toFixed(2)} USD ({pct}%)
                    </span>
                )}
            </div>

            {context.top_callers && context.top_callers.length > 0 && (
                <div className="text-[11px] font-mono text-zinc-400 flex flex-wrap gap-1.5">
                    <span className="text-zinc-500">Callers:</span>
                    {context.top_callers.map((caller) => (
                        <span
                            key={caller}
                            className="px-1.5 py-0.5 rounded bg-zinc-950 border border-zinc-800 text-zinc-300"
                        >
                            {caller}
                        </span>
                    ))}
                </div>
            )}

            {context.diff_preview && (
                <div className="rounded border border-zinc-800 bg-zinc-950 overflow-hidden max-w-2xl">
                    <button
                        type="button"
                        onClick={() => set_show_diff((prev) => !prev)}
                        aria-label={show_diff ? 'Collapse diff preview' : 'Expand diff preview'}
                        className="w-full px-2.5 py-1.5 flex items-center justify-between text-[11px] font-mono text-zinc-300 bg-zinc-900/70 hover:bg-zinc-800/70 transition-colors cursor-pointer"
                    >
                        <span className="flex items-center gap-1.5">
                            {show_diff ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
                            Diff / Action Preview
                        </span>
                        {context.target_paths && context.target_paths.length > 0 && (
                            <span className="text-zinc-400 truncate max-w-xs">{context.target_paths[0]}</span>
                        )}
                    </button>
                    {show_diff && (
                        <pre className="p-2.5 text-[11px] font-mono overflow-x-auto max-h-56 leading-relaxed">
                            {context.diff_preview.split('\n').map((line, i) => {
                                const cls = line.startsWith('+') && !line.startsWith('+++')
                                    ? 'text-emerald-400'
                                    : line.startsWith('-') && !line.startsWith('---')
                                    ? 'text-rose-400'
                                    : line.startsWith('@@')
                                    ? 'text-cyan-400'
                                    : 'text-zinc-400';
                                return (
                                    <div key={i} className={cls}>
                                        {line || ' '}
                                    </div>
                                );
                            })}
                        </pre>
                    )}
                </div>
            )}
        </div>
    );
};

// Metadata: [Oversight_Decision_Card]
