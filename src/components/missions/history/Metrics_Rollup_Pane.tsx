/**
 * @docs ARCHITECTURE:Interface
 *
 * ### AI Assist Note
 * **Metrics_Rollup_Pane**: 5-way KPI summary cards for the Sovereign Observability Core (SOC)
 * Mission Flight Dossier. Displays ALCOA+ Merkle verification status, LLM token economics,
 * turn counts, CAS file mutations, and Agent 99 behavioral drift.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Missing dossier sub-structures or division-by-zero on zero-budget missions.
 * - **Telemetry Link**: Search `[Metrics_Rollup_Pane]` in console logs.
 */

import React from 'react';
import {
    ShieldCheck,
    ShieldAlert,
    Coins,
    GitCommit,
    FileDiff,
    Cpu,
    CheckCircle2,
    AlertCircle,
} from 'lucide-react';
import type { MissionDossier } from '../../../types/mission_dossier';
import { Tooltip } from '../../ui';

interface MetricsRollupPaneProps {
    dossier: MissionDossier;
}

export const Metrics_Rollup_Pane: React.FC<MetricsRollupPaneProps> = ({ dossier }) => {
    const { mission, logs, diffs, debrief, economics } = dossier;

    const error_count = logs.filter((l) => l.severity === 'error').length;
    const warn_count = logs.filter((l) => l.severity === 'warning').length;
    const is_empty = logs.length === 0;
    const has_tamper =
        dossier.merkle_audit?.chain_verified === false ||
        logs.some((l) => l.hash !== null && !l.is_verified) ||
        Boolean(debrief.verdict?.includes('TAMPER'));
    const has_unverified = is_empty || logs.some((l) => l.hash === null);
    const error_density = logs.length > 0 ? ((error_count / logs.length) * 100).toFixed(1) : '0.0';

    const total_additions = diffs.reduce((acc, d) => acc + d.diff_summary.additions, 0);
    const total_deletions = diffs.reduce((acc, d) => acc + d.diff_summary.deletions, 0);

    const budget = economics.budget_usd > 0 ? economics.budget_usd : mission.budget_usd;
    const cost = economics.total_cost_usd > 0 ? economics.total_cost_usd : mission.cost_usd;
    const spend_ratio = budget > 0 ? Math.min(100, Math.round((cost / budget) * 100)) : 0;

    const drift_val = debrief.drift_score;
    const drift_status =
        drift_val !== null
            ? drift_val < 0.15
                ? 'NOMINAL'
                : drift_val < 0.85
                ? 'ELEVATED'
                : 'ANOMALY'
            : 'UNPROFILED';

    return (
        <div
            data-testid="metrics-rollup-grid"
            className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,200px),1fr))] gap-3"
        >
            {/* Card 1: Status & Verification */}
            <article
                aria-label="Status and Verification"
                className="min-w-0 overflow-clip p-3.5 rounded-xl bg-zinc-900/60 border border-zinc-800/80 backdrop-blur-md flex flex-col justify-between gap-2"
            >
                <Tooltip
                    content="ALCOA+ cryptographic audit integrity and execution status"
                    position="top"
                    class_name="block w-full min-w-0"
                >
                    <div className="flex items-center justify-between gap-2 text-zinc-400 cursor-help min-w-0">
                        <span className="text-[10px] font-bold uppercase tracking-wider leading-tight truncate">
                            Status &amp; Verification
                        </span>
                        {has_tamper ? (
                            <ShieldAlert size={14} aria-hidden="true" className="text-rose-400 shrink-0" />
                        ) : has_unverified ? (
                            <AlertCircle size={14} aria-hidden="true" className="text-amber-400 shrink-0" />
                        ) : (
                            <ShieldCheck size={14} aria-hidden="true" className="text-emerald-400 shrink-0" />
                        )}
                    </div>
                </Tooltip>
                <div className="flex flex-wrap items-baseline gap-2 min-w-0">
                    <span
                        title={mission.status}
                        className="text-base font-bold text-zinc-100 uppercase tracking-tight leading-tight max-w-full truncate"
                    >
                        {mission.status}
                    </span>
                </div>
                <div className="pt-2 border-t border-zinc-800/60 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-[11px] font-mono min-w-0">
                    <span className="text-zinc-400 shrink-0">ALCOA+</span>
                    <Tooltip
                        content={
                            has_tamper
                                ? 'Tamper detected: SHA-256 hash mismatch in Merkle chain'
                                : has_unverified
                                ? is_empty
                                    ? 'No execution steps recorded in flight log'
                                    : 'Legacy entries without cryptographic hash present'
                                : 'All Merkle log hashes cryptographically verified'
                        }
                        position="top"
                        class_name="min-w-0 max-w-full"
                    >
                        {has_tamper ? (
                            <span className="inline-flex items-center gap-1 max-w-full text-rose-300 font-semibold cursor-help">
                                <AlertCircle size={11} aria-hidden="true" className="shrink-0" />
                                <span className="truncate">Tamper Flagged</span>
                            </span>
                        ) : has_unverified ? (
                            <span className="inline-flex items-center gap-1 max-w-full text-amber-300 font-semibold cursor-help">
                                <AlertCircle size={11} aria-hidden="true" className="shrink-0" />
                                <span className="truncate">{is_empty ? 'No Logs' : 'Unverified Legacy'}</span>
                            </span>
                        ) : (
                            <span className="inline-flex items-center gap-1 max-w-full text-emerald-300 font-semibold cursor-help">
                                <CheckCircle2 size={11} aria-hidden="true" className="shrink-0" />
                                <span className="truncate">Merkle Valid</span>
                            </span>
                        )}
                    </Tooltip>
                </div>
            </article>

            {/* Card 2: Cost & Budget */}
            <article
                aria-label="Economics and Spend"
                className="min-w-0 overflow-clip p-3.5 rounded-xl bg-zinc-900/60 border border-zinc-800/80 backdrop-blur-md flex flex-col justify-between gap-2"
            >
                <Tooltip
                    content="Real-time LLM token execution cost vs allocated ceiling"
                    position="top"
                    class_name="block w-full min-w-0"
                >
                    <div className="flex items-center justify-between gap-2 text-zinc-400 cursor-help min-w-0">
                        <span className="text-[10px] font-bold uppercase tracking-wider leading-tight truncate">
                            Economics / Spend
                        </span>
                        <Coins size={14} aria-hidden="true" className="text-amber-400 shrink-0" />
                    </div>
                </Tooltip>
                <div className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5 font-mono tabular-nums min-w-0">
                    <span
                        title={`$${cost.toFixed(4)}`}
                        className="text-base font-bold text-zinc-100 leading-tight max-w-full truncate"
                    >
                        ${cost.toFixed(4)}
                    </span>
                    <span className="text-[11px] text-zinc-400 max-w-full truncate">
                        / ${budget.toFixed(2)}
                    </span>
                </div>
                <Tooltip
                    content={`Budget consumption: $${cost.toFixed(4)} spent of $${budget.toFixed(2)} ceiling (${spend_ratio}% burn, ${
                        economics.total_tokens !== undefined ? economics.total_tokens.toLocaleString() : 0
                    } tokens)`}
                    position="top"
                    class_name="block w-full min-w-0"
                >
                    <div className="pt-2 border-t border-zinc-800/60 flex flex-col gap-1.5 cursor-help min-w-0">
                        <div className="w-full bg-zinc-800 rounded-full h-1.5 overflow-hidden">
                            <div
                                className={`h-full rounded-full transition-all ${
                                    spend_ratio > 90
                                        ? 'bg-rose-500'
                                        : spend_ratio > 60
                                        ? 'bg-amber-500'
                                        : 'bg-cyan-500'
                                }`}
                                style={{ width: `${Math.max(4, spend_ratio)}%` }}
                            />
                        </div>
                        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5 text-[10px] text-zinc-400 font-mono tabular-nums">
                            <span className="max-w-full truncate">{spend_ratio}% burn</span>
                            <span className="max-w-full truncate">
                                {economics.total_tokens !== undefined
                                    ? `${economics.total_tokens.toLocaleString()} tok`
                                    : '0 tok'}
                            </span>
                        </div>
                    </div>
                </Tooltip>
            </article>

            {/* Card 3: Merkle Audit Turns */}
            <article
                aria-label="Audit Chain Turns"
                className="min-w-0 overflow-clip p-3.5 rounded-xl bg-zinc-900/60 border border-zinc-800/80 backdrop-blur-md flex flex-col justify-between gap-2"
            >
                <Tooltip
                    content="Total discrete execution steps logged in Merkle ledger"
                    position="top"
                    class_name="block w-full min-w-0"
                >
                    <div className="flex items-center justify-between gap-2 text-zinc-400 cursor-help min-w-0">
                        <span className="text-[10px] font-bold uppercase tracking-wider leading-tight truncate">
                            Audit Chain Turns
                        </span>
                        <GitCommit size={14} aria-hidden="true" className="text-cyan-400 shrink-0" />
                    </div>
                </Tooltip>
                <div className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5 font-mono tabular-nums min-w-0">
                    <span className="text-base font-bold text-zinc-100 leading-tight">{logs.length}</span>
                    <span className="text-[11px] text-zinc-400 whitespace-nowrap">records</span>
                </div>
                <div className="pt-2 border-t border-zinc-800/60 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-[11px] font-mono min-w-0">
                    <span className="text-zinc-400 shrink-0">Alerts</span>
                    <Tooltip
                        content={`${error_count} errors, ${warn_count} warnings across ${logs.length} turns (${error_density}% error density)`}
                        position="top"
                        class_name="min-w-0 max-w-full"
                    >
                        <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 max-w-full cursor-help">
                            {error_count > 0 && (
                                <span className="text-rose-300 font-bold max-w-full truncate">
                                    {error_count} err ({error_density}%)
                                </span>
                            )}
                            {warn_count > 0 && (
                                <span className="text-amber-300 max-w-full truncate">{warn_count} warn</span>
                            )}
                            {error_count === 0 && warn_count === 0 && (
                                <span className="text-emerald-300 max-w-full truncate">0 anomalies</span>
                            )}
                        </div>
                    </Tooltip>
                </div>
            </article>

            {/* Card 4: CAS Mutated Files */}
            <article
                aria-label="CAS Mutation Ledger"
                className="min-w-0 overflow-clip p-3.5 rounded-xl bg-zinc-900/60 border border-zinc-800/80 backdrop-blur-md flex flex-col justify-between gap-2"
            >
                <Tooltip
                    content="Files mutated during mission with pre-state snapshots"
                    position="top"
                    class_name="block w-full min-w-0"
                >
                    <div className="flex items-center justify-between gap-2 text-zinc-400 cursor-help min-w-0">
                        <span className="text-[10px] font-bold uppercase tracking-wider leading-tight truncate">
                            CAS Mutation Ledger
                        </span>
                        <FileDiff size={14} aria-hidden="true" className="text-purple-400 shrink-0" />
                    </div>
                </Tooltip>
                <div className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5 font-mono tabular-nums min-w-0">
                    <span className="text-base font-bold text-zinc-100 leading-tight">{diffs.length}</span>
                    <span className="text-[11px] text-zinc-400 whitespace-nowrap">files changed</span>
                </div>
                <div className="pt-2 border-t border-zinc-800/60 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-[11px] font-mono tabular-nums min-w-0">
                    <span className="text-zinc-400 shrink-0">Diff Lines</span>
                    <Tooltip
                        content={`${total_additions} additions, ${total_deletions} deletions across file mutations`}
                        position="top"
                        class_name="min-w-0 max-w-full"
                    >
                        <span className="inline-flex flex-wrap items-center gap-x-1.5 gap-y-0.5 max-w-full text-zinc-300 cursor-help">
                            <span className="text-emerald-300 font-semibold max-w-full truncate">
                                +{total_additions}
                            </span>
                            <span className="text-rose-300 font-semibold max-w-full truncate">
                                -{total_deletions}
                            </span>
                        </span>
                    </Tooltip>
                </div>
            </article>

            {/* Card 5: Behavioral Drift & Integrity */}
            <article
                aria-label="Agent 99 Behavioral Drift"
                className="min-w-0 overflow-clip p-3.5 rounded-xl bg-zinc-900/60 border border-zinc-800/80 backdrop-blur-md flex flex-col justify-between gap-2"
            >
                <Tooltip
                    content="Cosine similarity metric measuring deviation from mission directive"
                    position="top"
                    class_name="block w-full min-w-0"
                >
                    <div className="flex items-center justify-between gap-2 text-zinc-400 cursor-help min-w-0">
                        <span className="text-[10px] font-bold uppercase tracking-wider leading-tight truncate">
                            Agent 99 Drift
                        </span>
                        <Cpu size={14} aria-hidden="true" className="text-emerald-400 shrink-0" />
                    </div>
                </Tooltip>
                <div className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5 font-mono tabular-nums min-w-0">
                    <span
                        className={`text-base font-bold leading-tight whitespace-nowrap ${
                            drift_val === null
                                ? 'text-zinc-400'
                                : drift_val < 0.15
                                ? 'text-emerald-300'
                                : drift_val < 0.85
                                ? 'text-amber-300'
                                : 'text-rose-300'
                        }`}
                    >
                        {drift_val !== null ? drift_val.toFixed(3) : 'N/A'}
                    </span>
                    <span className="text-[11px] text-zinc-400 max-w-full truncate">
                        {drift_val !== null ? '< 0.850' : 'No Vector Drift'}
                    </span>
                </div>
                <div className="pt-2 border-t border-zinc-800/60 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-[11px] font-mono min-w-0">
                    <span className="text-zinc-400 shrink-0">Integrity</span>
                    <Tooltip
                        content={
                            drift_status === 'NOMINAL'
                                ? 'Execution strictly aligned with sovereign intent (< 0.150)'
                                : drift_status === 'ELEVATED'
                                ? 'Moderate behavioral divergence within sovereign threshold (< 0.850)'
                                : drift_status === 'UNPROFILED'
                                ? 'No behavioral drift vector recorded'
                                : 'Vector drift exceeded sovereign threshold (>= 0.850)'
                        }
                        position="top"
                        class_name="min-w-0 max-w-full"
                    >
                        <span
                            className={`inline-block max-w-full truncate px-2 py-0.5 rounded text-[10px] font-bold cursor-help ${
                                drift_status === 'NOMINAL'
                                    ? 'bg-emerald-500/15 text-emerald-200 border border-emerald-500/30'
                                    : drift_status === 'ELEVATED'
                                    ? 'bg-amber-500/15 text-amber-200 border border-amber-500/30'
                                    : drift_status === 'UNPROFILED'
                                    ? 'bg-zinc-800 text-zinc-200 border border-zinc-700/80'
                                    : 'bg-rose-500/15 text-rose-200 border border-rose-500/30'
                            }`}
                        >
                            {drift_status}
                        </span>
                    </Tooltip>
                </div>
            </article>
        </div>
    );
};

// Metadata: [Metrics_Rollup_Pane]

