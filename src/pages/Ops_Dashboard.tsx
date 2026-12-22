/**
 * @docs ARCHITECTURE:Interface
 * @docs OPERATIONS_MANUAL:Navigation
 * 
 * ### AI Assist Note
 * **Root View**: The central command-and-control center for the Tadpole OS agent swarm. 
 * Orchestrates real-time telemetry, swarm visualization, and multi-agent task dispatching. 
 * Integrates `use_dashboard_data` for unified state management and handles complex deployment/skill-triggering logic.
 * 
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Deployment error (logged to `event_bus`), skill trigger timeout (API 408/504), or UI freezing during high-velocity swarm pulses.
 * - **Telemetry Link**: Search for `[OpsDashboard]` in component traces or check `Swarm_Visualizer` health.
 */

import { useState } from 'react';
import { tadpole_os_service } from '../services/tadpoleos_service';
import { resolve_provider, resolve_technical_model_id } from '../utils/model_utils';
import { event_bus } from '../services/event_bus';
import { useDashboardData } from '../hooks/use_dashboard_data';
import { use_dropdown_store, type Dropdown_State } from '../stores/dropdown_store';
import { use_role_store } from '../stores/role_store';
import { use_tab_store } from '../stores/tab_store';
import { i18n } from '../i18n';

import TerminalComponent from '../components/Terminal';
import AgentConfigPanel from '../components/AgentConfigPanel';
import Error_Boundary from '../components/Error_Boundary';

import { Stat_Metrics } from '../components/dashboard/Stat_Metrics';
import { Agent_Status_Grid } from '../components/dashboard/Agent_Status_Grid';
import { KnowledgeGraph } from '../components/intelligence/KnowledgeGraph';
import { Portal_Window, LD_Json } from '../components/ui';
import { ExternalLink, Grid, Map, Rocket, ShieldCheck, Search } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import type { Agent } from '../types';

/**
 * Ops_Dashboard
 * 
 * The central command-and-control center for the Tadpole OS agent swarm.
 */
export default function Ops_Dashboard() {
    const {
        agents_list, agents_count, active_agents, total_cost, total_tokens, budget_util,
        assigned_agent_ids, available_roles,
        clusters, toggle_cluster_active, update_agent, add_agent, recruit_velocity
    } = useDashboardData();

    const { is_agent_grid_detached, toggle_agent_grid_detachment } = use_tab_store();

    const [config_agent_id, set_config_agent_id] = useState<string | null>(null);

    const close_dropdowns = use_dropdown_store((s: Dropdown_State) => s.close_dropdown);
    const [view_mode, set_view_mode] = useState<'grid' | 'graph'>('grid');
    const navigate = useNavigate();

    const STARTER_MISSIONS = [
        {
            id: 'health-audit',
            title: 'Workspace Health Audit',
            subtitle: 'Check parity, tests & fleet readiness',
            icon: ShieldCheck,
            prompt: 'Run a full workspace health audit: summarize active agents, pending oversight, and any test or parity drift.',
        },
        {
            id: 'bug-triage',
            title: 'Targeted Bug Triage',
            subtitle: 'Trace blast radius & impacted tests',
            icon: Search,
            prompt: 'Inspect recent changes using the code symbol graph, compute blast radius, and list impacted tests.',
        },
        {
            id: 'security-sweep',
            title: 'Security & Budget Sweep',
            subtitle: 'Verify guardrails, tokens & spend caps',
            icon: Rocket,
            prompt: 'Verify security posture, audit chain integrity, and active agent budget utilization.',
        },
    ];

    const handle_launch_starter = async (title: string, prompt: string) => {
        const executive = agents_list.find((a) => a.role.toLowerCase().includes('ceo') || a.role.toLowerCase().includes('coo')) || agents_list[0];
        if (!executive) {
            navigate('/missions');
            return;
        }
        event_bus.emit_log({ text: `[OpsDashboard] Launching starter mission: ${title}`, severity: 'info', source: 'System' });
        try {
            const model_id = executive.model_config?.modelId || executive.model || 'gemma4:e4b';
            const provider = executive.model_config?.provider || 'ollama';
            const exec_cluster = clusters.find((c) => c.collaborators.includes(executive.id));
            await tadpole_os_service.send_command(
                executive.id,
                prompt,
                model_id,
                provider,
                exec_cluster?.id,
                executive.department,
                exec_cluster?.budget_usd
            );
            navigate('/missions');
        } catch (err) {
            event_bus.emit_log({
                text: `[OpsDashboard] Could not dispatch "${title}": ${err instanceof Error ? err.message : 'Engine unreachable'}`,
                severity: 'warning',
                source: 'System',
            });
        }
    };

    // ── Handlers ──────────────────────────────────────────────

    const handle_agent_update = (id: string, updates: Partial<Agent>) => {
        update_agent(id, updates);
    };

    const handle_create_agent = async (params: Partial<Agent>) => {
        try {
            const new_id = `agent-${Math.random().toString(36).substring(2, 11)}`;
            const new_agent: Agent = {
                id: new_id,
                name: params.name || i18n.t('ops.placeholder_name'),
                role: params.role || 'assistant',
                department: params.department || 'Operations',
                status: 'idle',
                tokens_used: 0,
                model: params.model || 'Gemma 4 (Local)',
                skills: params.skills || [],
                workflows: params.workflows || [],
                cost_usd: 0,
                budget_usd: params.budget_usd || 0,
                theme_color: params.theme_color || '#10b981',
                valence: 0.5,
                is_loading: false,
                last_pulse: new Date().toISOString(),
                category: 'user',
                ...params
            } as Agent;

            const success = await add_agent(new_agent);
            if (success) {
                event_bus.emit_log({ text: i18n.t('ops.event_agent_init', { name: new_agent.name }), severity: 'success', source: 'System' });
            }
        } catch (error) {
            console.error('Failed to create agent:', error);
            event_bus.emit_log({ text: i18n.t('ops.event_agent_fail'), severity: 'error', source: 'System' });
        }
    };

    const handle_role_change = (agent_id: string, new_role: string) => {
        const roles = use_role_store.getState().roles;
        const new_actions = roles[new_role] || { skills: [], workflows: [] };
        handle_agent_update(agent_id, {
            role: new_role,
            skills: new_actions.skills,
            workflows: new_actions.workflows
        });
    };

    const handle_skill_trigger = async (agent_id: string, skill: string, slot: 1 | 2 | 3 = 1) => {
        const agent = agents_list.find(a => a.id === agent_id);
        if (!agent) return;

        update_agent(agent_id, {
            status: 'active' as const,
            current_task: i18n.t('ops.event_executing', { skill }),
            active_model_slot: slot
        });

        let model_id = agent.model_config?.modelId || agent.model;
        let provider = agent.model_config?.provider;

        if (slot === 2) {
            model_id = agent.model_config2?.modelId || agent.model_2 || model_id;
            provider = agent.model_config2?.provider || provider;
        } else if (slot === 3) {
            model_id = agent.model_config3?.modelId || agent.model_3 || model_id;
            provider = agent.model_config3?.provider || provider;
        }

        try {
            const agent_cluster = clusters.find(c => c.collaborators.includes(agent_id));
            await tadpole_os_service.send_command(agent_id, skill, model_id || 'gemini-1.5-flash', provider || 'google', agent_cluster?.id, agent.department, agent_cluster?.budget_usd);
        } catch (e) {
            console.error("❌ [Ops_Dashboard] Failed to trigger skill:", e);
            event_bus.emit_log({
                text: i18n.t('ops.event_trigger_fail', { skill, name: agent.name, error: String(e) }),
                severity: 'error',
                source: 'System'
            });
        }
    };

    const handle_model_change = (agent_id: string, new_model: string) => {
        const agent = agents_list.find(a => a.id === agent_id);
        const model_id = resolve_technical_model_id(new_model);
        const provider = resolve_provider(model_id);
        handle_agent_update(agent_id, { 
            model: new_model, 
            model_config: { 
                ...agent?.model_config, 
                modelId: model_id, 
                provider 
            } 
        });
    };

    const handle_model_2_change = (agent_id: string, new_model: string) => {
        const agent = agents_list.find(a => a.id === agent_id);
        const model_id = resolve_technical_model_id(new_model);
        const provider = resolve_provider(model_id);
        handle_agent_update(agent_id, { 
            model_2: new_model, 
            model_config2: { 
                ...agent?.model_config2, 
                modelId: model_id, 
                provider 
            } 
        });
    };

    const handle_model_3_change = (agent_id: string, new_model: string) => {
        const agent = agents_list.find(a => a.id === agent_id);
        const model_id = resolve_technical_model_id(new_model);
        const provider = resolve_provider(model_id);
        handle_agent_update(agent_id, { 
            model_3: new_model, 
            model_config3: { 
                ...agent?.model_config3, 
                modelId: model_id, 
                provider 
            } 
        });
    };


    return (
        <Error_Boundary>
            <div className="flex flex-col h-full gap-6">
                <LD_Json data={{
                  "@context": "https://schema.org",
                  "@type": "SoftwareApplication",
                  "name": "Tadpole OS Operations Dashboard",
                  "description": "Central command-and-control center for real-time telemetry, swarm visualization, and multi-agent task dispatching. Integrated operational oversight.",
                  "author": { "@type": "Organization", "name": "Sovereign Engineering" },
                  "applicationCategory": "Control Center",
                  "operatingSystem": "Tadpole OS"
                }} />
                <h1 className="sr-only">Tadpole OS Operations Command Center</h1>
                <h2 className="sr-only">Swarm Telemetry Visualization</h2>
                <h2 className="sr-only">Multi-Agent Task Dispatching</h2>
                <div 
                    className="flex-1 min-h-0"
                    onClick={() => close_dropdowns()}
                    onKeyDown={(e) => (e.key === 'Enter' || e.key === ' ') && close_dropdowns()}
                    tabIndex={-1}
                    role="presentation"
                >
                    <div className="flex flex-col gap-6 min-h-0 h-full">
                        <Stat_Metrics
                            active_agents={active_agents}
                            agents_count={agents_count}
                            total_cost={total_cost}
                            total_tokens={total_tokens}
                            budget_util={budget_util}
                            recruit_velocity={recruit_velocity}
                        />

                        {/* Overlord Flight Strip — 1-Click Starter Missions (docs/design.md Neural Glass) */}
                        <div className="grid grid-cols-1 md:grid-cols-3 gap-3 px-2" data-testid="overlord-flight-strip">
                            {STARTER_MISSIONS.map((m) => (
                                <button
                                    key={m.id}
                                    type="button"
                                    onClick={() => void handle_launch_starter(m.title, m.prompt)}
                                    title={m.prompt}
                                    aria-label={`Launch ${m.title}`}
                                    className="text-left p-3 rounded-xl border border-zinc-800/80 hover:border-zinc-700 bg-zinc-900/60 backdrop-blur-md transition-colors flex items-center gap-3 group focus:outline-none focus:ring-2 focus:ring-emerald-500"
                                >
                                    <div className="w-8 h-8 rounded-lg bg-zinc-950 border border-zinc-800 flex items-center justify-center shrink-0">
                                        <m.icon size={15} className="text-[#22c55e] group-hover:scale-110 transition-transform" />
                                    </div>
                                    <div className="min-w-0">
                                        <p className="text-xs font-semibold text-zinc-100 truncate">{m.title}</p>
                                        <p className="text-[10px] font-mono text-zinc-500 truncate">{m.subtitle}</p>
                                    </div>
                                </button>
                            ))}
                        </div>

                        <div className="flex items-center justify-between px-2">
                            <div className="flex items-center gap-2">
                                <button 
                                    onClick={() => set_view_mode('grid')}
                                    className={`flex items-center gap-2 px-3 py-1.5 rounded-lg text-[10px] font-bold uppercase tracking-widest transition-all ${view_mode === 'grid' ? 'bg-zinc-100 text-zinc-950' : 'bg-zinc-900 text-zinc-500 hover:text-zinc-300'}`}
                                >
                                    <Grid size={12} />
                                    <span>Agent Grid</span>
                                </button>
                                <button 
                                    onClick={() => set_view_mode('graph')}
                                    className={`flex items-center gap-2 px-3 py-1.5 rounded-lg text-[10px] font-bold uppercase tracking-widest transition-all ${view_mode === 'graph' ? 'bg-zinc-100 text-zinc-950' : 'bg-zinc-900 text-zinc-500 hover:text-zinc-300'}`}
                                >
                                    <Map size={12} />
                                    <span>Neural Map</span>
                                </button>
                            </div>
                        </div>


                        {is_agent_grid_detached ? (
                            <div className="flex-1 bg-zinc-950/20 backdrop-blur-sm border border-zinc-800 rounded-xl overflow-hidden group flex items-center justify-center relative min-h-[400px]">
                                <div className="absolute inset-0 bg-[radial-gradient(circle_at_50%_50%,rgba(59,130,246,0.05),transparent)]" />
                                <div className="text-center space-y-4 relative z-10">
                                    <div className="relative inline-block">
                                        <ExternalLink size={40} className="text-zinc-800 animate-pulse" />
                                        <div className="absolute inset-0 bg-green-500/10 blur-xl rounded-full" />
                                    </div>
                                    <div className="space-y-1">
                                        <h3 className="text-sm font-bold tracking-tight text-zinc-300 uppercase tracking-[0.2em]">{i18n.t('layout.sector_detached') || 'Sector Detached'}</h3>
                                        <p className="text-[10px] text-zinc-500 font-mono uppercase tracking-widest">{i18n.t('layout.link_established') || 'Neural Link Established'} :: AGENT_GRID_DETACHED</p>
                                    </div>
                                    <button 
                                        onClick={toggle_agent_grid_detachment}
                                        className="px-6 py-2.5 bg-zinc-100 text-zinc-950 text-[10px] font-black uppercase tracking-[0.2em] rounded-xl hover:bg-white transition-all shadow-xl active:scale-95"
                                    >
                                        {i18n.t('layout.recall_sector') || 'Recall Agent Grid'}
                                    </button>
                                </div>
                            </div>
                        ) : view_mode === 'graph' ? (
                            <div className="flex-1 min-h-[500px]">
                                <KnowledgeGraph />
                            </div>
                        ) : (
                            <Agent_Status_Grid
                                agents={agents_list}
                                assigned_agent_ids={assigned_agent_ids}
                                available_roles={available_roles}
                                clusters={clusters}
                                on_skill_trigger={handle_skill_trigger}
                                on_model_change={handle_model_change}
                                on_model_2_change={handle_model_2_change}
                                on_model_3_change={handle_model_3_change}
                                on_role_change={handle_role_change}
                                on_configure_click={(id: string) => set_config_agent_id(id)}
                                handle_agent_update={handle_agent_update}
                                on_toggle_cluster={toggle_cluster_active}
                                on_detach={toggle_agent_grid_detachment}
                            />
                        )}

                        {is_agent_grid_detached && (
                            <Portal_Window
                                id="agent-status-grid-detached"
                                title={i18n.t('dashboard.live_status_agent_grid') || 'Live Status Agent Grid'}
                                url="/detached-view?type=agent-status"
                                on_close={toggle_agent_grid_detachment}
                            >
                                {/* 
                                  * [NEURAL_RECOVERY]: We no longer portal children if a URL is used. 
                                  * This prevents double-mounting in React 19 which causes the 'null useState' fault.
                                  */}
                                <div className="hidden" aria-hidden="true" />
                            </Portal_Window>
                        )}
                    </div>
                </div>

                {config_agent_id && (
                    <AgentConfigPanel
                        agent={config_agent_id === 'new' ? undefined : (agents_list.find(a => a.id === config_agent_id) as Agent)} 
                        onClose={() => set_config_agent_id(null)}
                        onUpdate={(id: string, updates: Partial<Agent>) => {
                            if (id === 'new') {
                                // Create new agent logic
                                handle_create_agent(updates);
                            } else {
                                handle_agent_update(id, updates);
                            }
                        }}
                        isNew={config_agent_id === 'new'}
                    />
                )}

                <TerminalComponent agents={agents_list} />
            </div>
        </Error_Boundary>
    );
}


// Metadata: [Ops_Dashboard]
// Metadata: [OpsDashboard]
