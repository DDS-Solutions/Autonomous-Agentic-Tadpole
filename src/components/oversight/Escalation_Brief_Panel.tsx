/**
 * @docs ARCHITECTURE:UI
 *
 * ### AI Assist Note
 * **Escalation_Brief_Panel**: Surfaces structured inter-agent and runtime escalations
 * (`budget_envelope`, `doom_loop`, `file_lease_conflict`, `verifier_disagreement`) with
 * one-click Admin budget top-up, guided resume, or mission abort controls.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Escalation resolution conflict (409) or Admin scope required on top-up (403).
 * - **Telemetry Link**: Search `[Escalation_Brief_Panel]` in console logs.
 */

import React, { useEffect, useState, useCallback } from 'react';
import { AlertOctagon, DollarSign, Play, XOctagon, RefreshCcw } from 'lucide-react';
import {
    oversight_api_service,
    type EscalationRecord,
} from '../../services/oversight_api_service';

export const Escalation_Brief_Panel: React.FC = () => {
    const [escalations, setEscalations] = useState<EscalationRecord[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [notesMap, setNotesMap] = useState<Record<string, string>>({});
    const [topUpMap, setTopUpMap] = useState<Record<string, string>>({});
    const [busyId, setBusyId] = useState<string | null>(null);

    const fetchEscalations = useCallback(async (showError = false) => {
        setLoading(true);
        if (showError) setError(null);
        try {
            const list = await oversight_api_service.list_escalations('open');
            setEscalations(list);
            setError(null);
        } catch (err: unknown) {
            if (showError) {
                setError(err instanceof Error ? err.message : 'Unable to fetch escalations');
            }
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        void Promise.resolve().then(() => fetchEscalations(false));
    }, [fetchEscalations]);

    const handleResolve = async (
        item: EscalationRecord,
        action: 'resume' | 'abort' | 'top_up_budget'
    ) => {
        setBusyId(item.id);
        setError(null);
        try {
            const topUpVal = Number.parseFloat(topUpMap[item.id] ?? '5.0');
            await oversight_api_service.resolve_escalation(item.id, {
                action,
                notes: notesMap[item.id]?.trim() || undefined,
                top_up_usd: action === 'top_up_budget' && Number.isFinite(topUpVal) ? topUpVal : undefined,
            });
            await fetchEscalations(false);
        } catch (err: unknown) {
            setError(err instanceof Error ? err.message : 'Failed to resolve escalation');
        } finally {
            setBusyId(null);
        }
    };

    if (!loading && escalations.length === 0 && !error) {
        return null;
    }

    return (
        <div
            data-testid="escalation-brief-panel"
            className="rounded-2xl border border-amber-500/35 bg-zinc-950/95 p-5 space-y-4"
        >
            <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2.5">
                    <AlertOctagon className="w-4 h-4 text-amber-400" />
                    <div>
                        <h3 className="text-xs font-bold uppercase tracking-widest text-amber-200">
                            Active Escalation Briefs ({escalations.length})
                        </h3>
                        <p className="text-[11px] text-zinc-400">
                            Paused missions awaiting Overlord top-up, conflict arbitration, or abort directive.
                        </p>
                    </div>
                </div>
                <button
                    type="button"
                    onClick={() => void fetchEscalations(true)}
                    aria-label="Refresh escalation briefs"
                    className="p-2 rounded-lg border border-zinc-800 hover:bg-zinc-900 text-zinc-300 transition-colors"
                >
                    <RefreshCcw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
                </button>
            </div>

            {error && (
                <div role="alert" className="px-3 py-2 rounded-lg bg-rose-500/10 border border-rose-500/30 text-xs text-rose-200">
                    {error}
                </div>
            )}

            <div className="space-y-3">
                {escalations.map((item) => (
                    <div
                        key={item.id}
                        data-testid={`escalation-item-${item.id}`}
                        className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4 space-y-3"
                    >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-2">
                                <span className="px-2 py-0.5 rounded border border-amber-500/40 bg-amber-500/15 text-[10px] font-bold uppercase text-amber-200">
                                    {item.reason.replace(/_/g, ' ')}
                                </span>
                                <span className="font-mono text-xs text-zinc-300">
                                    Mission: {item.mission_id} · Agent: {item.agent_id}
                                </span>
                            </div>
                        </div>

                        <p className="text-xs text-zinc-200 leading-relaxed">{item.summary}</p>
                        {item.recommended_action && (
                            <p className="text-[11px] font-mono text-cyan-300">
                                Recommended: {item.recommended_action}
                            </p>
                        )}

                        <div className="flex flex-wrap items-center gap-2 pt-1">
                            <input
                                type="text"
                                value={notesMap[item.id] ?? ''}
                                onChange={(e) => setNotesMap((prev) => ({ ...prev, [item.id]: e.target.value }))}
                                placeholder="Optional steering notes..."
                                aria-label={`Resolution notes for escalation ${item.id}`}
                                className="flex-1 min-w-[180px] px-3 py-1.5 rounded-lg bg-zinc-950 border border-zinc-800 text-xs text-zinc-100 placeholder-zinc-500"
                            />

                            {item.reason === 'budget_envelope' ? (
                                <>
                                    <input
                                        type="number"
                                        step="1"
                                        min="0.5"
                                        value={topUpMap[item.id] ?? '5.00'}
                                        onChange={(e) => setTopUpMap((prev) => ({ ...prev, [item.id]: e.target.value }))}
                                        aria-label={`Budget top-up USD for escalation ${item.id}`}
                                        className="w-24 px-2.5 py-1.5 rounded-lg bg-zinc-950 border border-zinc-800 text-xs font-mono text-emerald-200"
                                    />
                                    <button
                                        type="button"
                                        disabled={busyId === item.id}
                                        onClick={() => void handleResolve(item, 'top_up_budget')}
                                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold bg-emerald-500/15 hover:bg-emerald-500/25 text-emerald-200 border border-emerald-500/40 disabled:opacity-40"
                                    >
                                        <DollarSign className="w-3.5 h-3.5" />
                                        <span>Top Up &amp; Resume</span>
                                    </button>
                                </>
                            ) : (
                                <button
                                    type="button"
                                    disabled={busyId === item.id}
                                    onClick={() => void handleResolve(item, 'resume')}
                                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold bg-emerald-500/15 hover:bg-emerald-500/25 text-emerald-200 border border-emerald-500/40 disabled:opacity-40"
                                >
                                    <Play className="w-3.5 h-3.5" />
                                    <span>Resume</span>
                                </button>
                            )}

                            <button
                                type="button"
                                disabled={busyId === item.id}
                                onClick={() => void handleResolve(item, 'abort')}
                                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold bg-rose-500/15 hover:bg-rose-500/25 text-rose-200 border border-rose-500/40 disabled:opacity-40"
                            >
                                <XOctagon className="w-3.5 h-3.5" />
                                <span>Abort Mission</span>
                            </button>
                        </div>
                    </div>
                ))}
            </div>
        </div>
    );
};

// Metadata: [Escalation_Brief_Panel]
