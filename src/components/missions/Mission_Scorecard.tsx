/**
 * @docs ARCHITECTURE:UI
 *
 * ### AI Assist Note
 * **Mission_Scorecard**: Displays deterministic Mandate Definition-of-Done (DoD)
 * verification checks (`CargoCheck`, `NpmLint`, `NpmTest`, `ParityGuard`, `SecurityScan`)
 * and CAS branch time-travel Replay/Revert controls inside the Mission Flight Dossier.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Missing scorecard data or CAS node replay rejection.
 * - **Telemetry Link**: Search `[Mission_Scorecard]` in console logs.
 */

import React, { useState, useEffect, useCallback } from 'react';
import { CheckCircle2, XCircle, ShieldCheck, GitFork, RotateCcw } from 'lucide-react';
import type { MandateScorecard } from '../../types/mission_dossier';
import { mission_history_service } from '../../services/mission_history_service';

interface Mission_ScorecardProps {
    mission_id: string;
    scorecard?: MandateScorecard;
}

export const Mission_Scorecard: React.FC<Mission_ScorecardProps> = ({
    mission_id,
    scorecard,
}) => {
    const [leaves, setLeaves] = useState<Array<{ id: string; role: string; content: string; created_at?: string }>>([]);
    const [replayPrompt, setReplayPrompt] = useState('');
    const [actionMsg, setActionMsg] = useState<string | null>(null);
    const [busyNode, setBusyNode] = useState<string | null>(null);

    const loadLeaves = useCallback(async () => {
        try {
            const list = await mission_history_service.fetch_mission_leaves(mission_id);
            setLeaves(list);
        } catch {
            // Optional CAS leaves; ignore if mission has no session nodes yet
        }
    }, [mission_id]);

    useEffect(() => {
        void Promise.resolve().then(() => loadLeaves());
    }, [loadLeaves]);

    const handleRevert = async (nodeId: string) => {
        setBusyNode(nodeId);
        setActionMsg(null);
        try {
            await mission_history_service.revert_mission_node(mission_id, nodeId);
            setActionMsg(`Reverted active mission tip to node ${nodeId.slice(0, 8)}.`);
        } catch (err: unknown) {
            setActionMsg(err instanceof Error ? err.message : 'Revert failed');
        } finally {
            setBusyNode(null);
        }
    };

    const handleReplay = async (nodeId: string) => {
        setBusyNode(nodeId);
        setActionMsg(null);
        try {
            const res = await mission_history_service.replay_mission_node(mission_id, nodeId, replayPrompt);
            setReplayPrompt('');
            setActionMsg(`Dispatched CAS branch replay on agent ${res.agent_id} from node ${nodeId.slice(0, 8)}.`);
        } catch (err: unknown) {
            setActionMsg(err instanceof Error ? err.message : 'Replay failed');
        } finally {
            setBusyNode(null);
        }
    };

    const hasChecks = (scorecard?.check_results?.length ?? 0) > 0;
    if (!hasChecks && leaves.length === 0) return null;

    return (
        <div
            data-testid="mission-scorecard"
            className="mx-5 mt-3 rounded-xl border border-zinc-800 bg-zinc-900/40 p-4 space-y-3"
        >
            {hasChecks && scorecard && (
                <div className="space-y-2">
                    <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-widest text-zinc-200">
                            <ShieldCheck className="w-4 h-4 text-emerald-400" />
                            <span>Mandate Verification Scorecard</span>
                        </div>
                        <span
                            className={`px-2 py-0.5 rounded border text-[10px] font-bold uppercase ${
                                scorecard.all_passed
                                    ? 'bg-emerald-500/15 border-emerald-500/40 text-emerald-300'
                                    : 'bg-rose-500/15 border-rose-500/40 text-rose-300'
                            }`}
                        >
                            {scorecard.all_passed ? 'ALL CHECKS PASSED' : 'VERIFICATION GATED'}
                        </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                        {scorecard.check_results.map((chk, idx) => (
                            <div
                                key={`${chk.check}-${idx}`}
                                className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg border text-[11px] font-mono ${
                                    chk.passed
                                        ? 'bg-emerald-500/10 border-emerald-500/30 text-emerald-200'
                                        : 'bg-rose-500/10 border-rose-500/30 text-rose-200'
                                }`}
                                title={chk.summary}
                            >
                                {chk.passed ? (
                                    <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
                                ) : (
                                    <XCircle className="w-3.5 h-3.5 text-rose-400" />
                                )}
                                <span>{chk.check}</span>
                            </div>
                        ))}
                    </div>
                </div>
            )}

            {leaves.length > 0 && (
                <div className="pt-2 border-t border-zinc-800/70 space-y-2">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-[11px] font-bold uppercase tracking-widest text-cyan-300">
                            CAS Branch Time-Travel ({leaves.length === 1 ? '1 Leaf' : `${leaves.length} Leaves`})
                        </span>
                        <input
                            type="text"
                            value={replayPrompt}
                            onChange={(e) => setReplayPrompt(e.target.value)}
                            placeholder="Optional steering prompt for branch replay..."
                            aria-label="CAS replay steering prompt"
                            className="w-full sm:w-72 px-2.5 py-1 rounded-lg bg-zinc-950 border border-zinc-800 text-[11px] text-zinc-100 placeholder-zinc-500"
                        />
                    </div>
                    <div className="space-y-1.5">
                        {leaves.slice(0, 4).map((leaf) => {
                            const leaf_summary = `[${leaf.role}] ${leaf.content.replace(/\s+/g, ' ').trim()}`;
                            return (
                                <div
                                    key={leaf.id}
                                    className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 rounded-lg bg-zinc-950/70 border border-zinc-800/80 text-xs overflow-hidden"
                                >
                                    <div className="flex items-center gap-2 min-w-[min(100%,220px)] flex-1 overflow-hidden">
                                        <span className="font-mono text-[10px] text-cyan-300 shrink-0">
                                            {leaf.id.slice(0, 8)}
                                        </span>
                                        <span
                                            title={leaf_summary}
                                            className="min-w-0 flex-1 text-[11px] text-zinc-300 truncate"
                                        >
                                            {leaf_summary}
                                        </span>
                                    </div>
                                    <div className="flex items-center gap-1.5 flex-wrap shrink-0">
                                        <button
                                            type="button"
                                            disabled={busyNode === leaf.id}
                                            onClick={() => void handleRevert(leaf.id)}
                                            className="inline-flex items-center gap-1 px-2.5 py-1 rounded border border-zinc-700 bg-zinc-900 hover:bg-zinc-800 text-[11px] font-medium whitespace-nowrap text-zinc-100 disabled:opacity-40 transition-colors"
                                        >
                                            <RotateCcw className="w-3 h-3 shrink-0" aria-hidden="true" />
                                            <span>Revert</span>
                                        </button>
                                        <button
                                            type="button"
                                            disabled={busyNode === leaf.id}
                                            onClick={() => void handleReplay(leaf.id)}
                                            className="inline-flex items-center gap-1 px-2.5 py-1 rounded border border-cyan-500/50 bg-cyan-950/90 hover:bg-cyan-900/90 text-[11px] font-medium whitespace-nowrap text-cyan-100 disabled:opacity-40 transition-colors"
                                        >
                                            <GitFork className="w-3 h-3 shrink-0" aria-hidden="true" />
                                            <span>Fork &amp; Replay</span>
                                        </button>
                                    </div>
                                </div>
                            );
                        })}
                    </div>
                </div>
            )}

            {actionMsg && (
                <div role="status" className="text-[11px] font-mono text-cyan-300">
                    {actionMsg}
                </div>
            )}
        </div>
    );
};

// Metadata: [Mission_Scorecard]
