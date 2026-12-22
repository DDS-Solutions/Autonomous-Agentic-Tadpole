/**
 * @docs ARCHITECTURE:UI
 *
 * ### AI Assist Note
 * **Mission_Control_Bar**: Inline Overlord mid-flight steering control bar for active agents.
 * Dispatches non-destructive steering directives to `POST /v1/agents/{id}/steer` without
 * aborting or restarting the active mission runner.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Agent not active (409), steering queue full (409), or message too large (400).
 * - **Telemetry Link**: Search `[Mission_Control_Bar]` in console logs.
 */

import React, { useState } from 'react';
import { Compass, Send, CheckCircle2, AlertTriangle } from 'lucide-react';
import { mission_history_service } from '../../services/mission_history_service';

interface Mission_Control_BarProps {
    agent_id?: string | null;
    agent_name?: string;
}

export const Mission_Control_Bar: React.FC<Mission_Control_BarProps> = ({
    agent_id,
    agent_name,
}) => {
    const [directive, setDirective] = useState('');
    const [priority, setPriority] = useState<'normal' | 'urgent'>('normal');
    const [sending, setSending] = useState(false);
    const [feedback, setFeedback] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);

    if (!agent_id) return null;

    const handleSteer = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!directive.trim()) return;
        setSending(true);
        setFeedback(null);
        try {
            const res = await mission_history_service.steer_agent(agent_id, directive.trim(), priority);
            setDirective('');
            setFeedback({
                kind: 'ok',
                text: `Steering directive queued for next turn (${res.queued} pending).`,
            });
        } catch (err: unknown) {
            setFeedback({
                kind: 'err',
                text: err instanceof Error ? err.message : 'Unable to steer agent',
            });
        } finally {
            setSending(false);
        }
    };

    return (
        <form
            onSubmit={(e) => void handleSteer(e)}
            data-testid="mission-control-bar"
            className="p-4 rounded-xl bg-zinc-900/70 border border-indigo-500/25 space-y-2.5"
        >
            <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-indigo-300">
                    <Compass className="w-4 h-4" />
                    <span className="text-[11px] font-bold uppercase tracking-widest">
                        Live Mid-Flight Steering · {agent_name || agent_id}
                    </span>
                </div>
                <select
                    value={priority}
                    onChange={(e) => setPriority(e.target.value as 'normal' | 'urgent')}
                    aria-label="Steering directive priority"
                    className="px-2 py-1 rounded-md bg-zinc-950 border border-zinc-800 text-[11px] text-zinc-200"
                >
                    <option value="normal">Normal</option>
                    <option value="urgent">Urgent</option>
                </select>
            </div>

            <div className="flex items-center gap-2">
                <input
                    type="text"
                    value={directive}
                    onChange={(e) => setDirective(e.target.value)}
                    placeholder="Steer active agent on its next turn (e.g. 'Skip docs for now, fix unit test first')..."
                    aria-label="Live steering directive"
                    className="flex-1 bg-zinc-950 border border-zinc-800 rounded-lg px-3 py-2 text-xs text-zinc-100 placeholder-zinc-500 focus:outline-none focus:border-indigo-500"
                />
                <button
                    type="submit"
                    disabled={sending || !directive.trim()}
                    className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-lg text-xs font-semibold bg-indigo-500/20 hover:bg-indigo-500/30 text-indigo-200 border border-indigo-500/40 disabled:opacity-40 transition-colors"
                >
                    <Send className="w-3.5 h-3.5" />
                    <span>{sending ? 'Sending...' : 'Steer'}</span>
                </button>
            </div>

            {feedback && (
                <div
                    role={feedback.kind === 'err' ? 'alert' : 'status'}
                    className={`flex items-center gap-1.5 text-[11px] ${
                        feedback.kind === 'ok' ? 'text-emerald-300' : 'text-rose-300'
                    }`}
                >
                    {feedback.kind === 'ok' ? (
                        <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                    ) : (
                        <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
                    )}
                    <span>{feedback.text}</span>
                </div>
            )}
        </form>
    );
};

// Metadata: [Mission_Control_Bar]
