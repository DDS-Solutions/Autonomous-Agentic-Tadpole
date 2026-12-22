/**
 * @docs ARCHITECTURE:Interface
 * 
 * ### AI Assist Note
 * **Root View**: Global configuration and environmental tuning hub. 
 * Orchestrates system-wide settings, UI themes, and persistence layer connectivity via `settings_store`.
 * 
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Settings persistence failure (local storage quota), or theme flashing on page reload.
 * - **Telemetry Link**: Search for `[Settings]` or `SETTINGS_UPDATE` in UI logs.
 */

import React, { useEffect, useRef, useState } from 'react';
import { Save, Cpu, Store, ExternalLink, Zap } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { use_model_store } from '../stores/model_store';
import { get_settings, save_settings } from '../stores/settings_store';
import { system_api_service } from '../services/system_api_service';
import { Tooltip } from '../components/ui';
import { i18n } from '../i18n';
import {
    Settings_Section_Shell,
    Settings_Toggle_Pill
} from '../components/settings/Settings_Primitives';
import {
    Connection_Section,
    Appearance_Section,
    Governance_Section,
    Swarm_Architecture_Section
} from '../components/settings/Settings_Sections';


const SETTINGS_JSON_LD = JSON.stringify({
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: 'Tadpole OS System Settings',
    description:
        'Global configuration and environmental tuning hub for the Tadpole OS. Manage neural preferences, API vault synchronization, and governance caps.',
    author: { '@type': 'Organization', name: 'Sovereign Engineering' },
    applicationCategory: 'Configuration Tool',
    operatingSystem: 'Tadpole OS'
});

/**
 * Settings Page
 * 
 * ### ⚙️ System Configuration
 * The central orchestration hub for environmental variables and engine tuning. 
 * - **Persistence**: Synchronizes local state with `localStorage` and the 
 *   backend `GovernanceHub` via `system_api_service`.
 * - **Telemetry Tuning**: Adjusts budget caps, max swarm depth, and 
 *   model temperatures.
 */
export default function Settings(): React.ReactElement {
    const navigate = useNavigate();
    const models = use_model_store(state => state.models);

    // Local state for settings form
    const [settings_state, set_settings_state] = useState(() => get_settings());
    const [is_saved, set_is_saved] = useState(false);
    const [validation_error, set_validation_error] = useState<string | null>(null);
    const [sync_error, set_sync_error] = useState<string | null>(null);
    const save_timer_ref = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
        return () => {
            if (save_timer_ref.current) {
                clearTimeout(save_timer_ref.current);
            }
        };
    }, []);

    const handle_change = (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>): void => {
        const { name, value, type } = e.target;
        const val = type === 'checkbox' ? (e.target as HTMLInputElement).checked : value;

        set_settings_state(prev => ({
            ...prev,
            [name]: val
        }));
        set_is_saved(false);
        set_validation_error(null);
        set_sync_error(null);
    };

    /** Typed handler for numeric inputs (range, number) that coerces values before updating state. */
    const handle_numeric_change = (name: string, value: number): void => {
        set_settings_state(prev => ({ ...prev, [name]: value }));
        set_is_saved(false);
        set_validation_error(null);
        set_sync_error(null);
    };

    /**
     * Persists settings to local storage and synchronizes with the engine.
     */
    const handle_save = async (): Promise<void> => {
        // Step 1: Validate & persist locally — this is always the source of truth.
        const error = save_settings(settings_state);
        if (error) {
            set_validation_error(error);
            return;
        }

        // Step 2: Apply appearance preferences immediately (local, no network).
        document.documentElement.setAttribute('data-theme', settings_state.theme);
        document.documentElement.setAttribute('data-density', settings_state.density);

        // Step 3: Always show the local save success — this must not be gated on backend sync.
        set_is_saved(true);
        set_validation_error(null);
        set_sync_error(null);
        if (save_timer_ref.current) {
            clearTimeout(save_timer_ref.current);
        }
        save_timer_ref.current = setTimeout(() => {
            save_timer_ref.current = null;
            set_is_saved(false);
        }, 2000);

        // Step 4: Pre-warm sentinel if enabled (local, async side-effect).
        if (settings_state.sentinel_mode) {
            try {
                const { browser_inference_service } = await import('../services/browser_inference');
                browser_inference_service.pre_warm();
            } catch (err) {
                console.warn('[settings] Pre-warming browser inference failed:', err);
            }
        }

        // Step 5: Fire-and-forget backend governance sync.
        const has_api_token = settings_state.tadpole_os_api_key.trim().length > 0;
        if (has_api_token) {
            system_api_service.update_governance_settings({
                auto_approve_safe_skills: settings_state.auto_approve_safe_skills,
                privacy_mode: settings_state.privacy_mode,
                max_agents: settings_state.max_agents,
                max_clusters: settings_state.max_clusters,
                max_swarm_depth: settings_state.max_swarm_depth,
                max_task_length: settings_state.max_task_length,
                default_budget_usd: settings_state.default_budget_usd,
            }).catch((e: unknown) => {
                const msg = e instanceof Error ? e.message : 'Engine sync failed. Verify the Neural Token matches the backend.';
                console.warn('[Settings_View] Non-blocking backend sync error:', msg);
                set_sync_error(i18n.t('settings.error_sync_failed', { defaultValue: 'Local settings saved. Engine sync failed — verify token matches the backend.' }));
            });
        } else {
            console.debug('[Settings_View] Saved local settings without engine sync because NEURAL_TOKEN is not configured.');
        }
    };

    return (
        <div className="max-w-4xl mx-auto p-6 space-y-8 h-full overflow-y-auto custom-scrollbar relative">
            {/* GEO Optimization: Structured Data & Semantic Header */}
            <script type="application/ld+json">{SETTINGS_JSON_LD}</script>
            <h1 className="sr-only">Tadpole OS System Configuration & Environmental Governance</h1>

            <div className="flex flex-col items-end gap-2 pr-2">
                <Tooltip content={i18n.t('settings.tooltip_save')} position="left">
                    <button
                        onClick={handle_save}
                        className={`flex items-center gap-2 px-4 py-2 rounded-lg font-bold transition-all ${is_saved ? 'bg-emerald-500 text-white' : validation_error ? 'bg-red-600 text-white' : 'bg-zinc-100 text-zinc-900 hover:bg-white'}`}
                    >
                        <Save size={16} />
                        {is_saved ? i18n.t('settings.saved') : validation_error ? i18n.t('settings.fix_errors') : i18n.t('settings.save_changes')}
                    </button>
                </Tooltip>
                {sync_error && (
                    <p className="text-xs text-amber-400 font-medium text-right max-w-xs leading-snug">
                        ⚠️ {sync_error}
                    </p>
                )}
            </div>

            <Connection_Section
                settings_state={settings_state}
                on_change={handle_change}
                validation_error={validation_error}
            />

            <Appearance_Section settings_state={settings_state} on_change={handle_change} />

            {/* Agent Defaults */}
            <Settings_Section_Shell title={i18n.t('settings.header_agent_defaults')} icon={<Cpu size={80} />}>
                <div className="space-y-3 z-10 relative">
                    <Tooltip content={i18n.t('settings.tooltip_default_model')} position="top">
                        <label htmlFor="default_model" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                            {i18n.t('settings.label_default_model')}
                        </label>
                    </Tooltip>
                    <select
                        id="default_model"
                        name="default_model"
                        value={settings_state.default_model}
                        onChange={handle_change}
                        className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-3 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 transition-colors cursor-pointer font-mono shadow-sm"
                    >
                        {models.map(model => (
                            <option key={model.id} value={model.name}>{model.name}</option>
                        ))}
                    </select>
                    <p className="text-xs text-zinc-500 leading-relaxed">{i18n.t('settings.desc_default_model')}</p>
                </div>

                <div className="space-y-3 z-10 relative">
                    <div className="flex justify-between items-center">
                        <Tooltip content={i18n.t('settings.tooltip_temperature')} position="top">
                            <label htmlFor="default_temperature" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                                {i18n.t('settings.label_temperature')}
                            </label>
                        </Tooltip>
                        <span className="text-xs font-mono text-zinc-400 bg-zinc-800/50 px-2 py-1 rounded">
                            {settings_state.default_temperature}
                        </span>
                    </div>
                    <input
                        id="default_temperature"
                        type="range"
                        name="default_temperature"
                        min="0"
                        max="2"
                        step="0.1"
                        value={settings_state.default_temperature}
                        onChange={handle_change}
                        className="w-full h-2 bg-zinc-800 rounded-lg appearance-none cursor-pointer accent-green-500 mt-2 hover:bg-zinc-700 transition-colors"
                    />
                    <div className="flex justify-between text-[10px] text-zinc-500 uppercase font-bold tracking-widest mt-1">
                        <span>{i18n.t('settings.temp_precise')}</span>
                        <span>{i18n.t('settings.temp_balanced')}</span>
                        <span>{i18n.t('settings.temp_creative')}</span>
                    </div>
                </div>
            </Settings_Section_Shell>

            <Governance_Section settings_state={settings_state} on_change={handle_change} />

            <Swarm_Architecture_Section
                settings_state={settings_state}
                on_numeric_change={handle_numeric_change}
            />

            {/* Sovereign Intelligence Store (SEC-05) */}
            <div className="space-y-4">
                <h2 className="text-sm font-bold text-zinc-500 uppercase tracking-widest flex items-center gap-2">
                    {i18n.t('settings.header_model_store', { defaultValue: 'Model Marketplace' })}
                </h2>
                <div className="bg-zinc-900/50 border border-zinc-800 rounded-xl p-6 relative overflow-hidden group">
                    <div className="absolute top-0 right-0 p-8 opacity-[0.03] group-hover:opacity-[0.1] transition-opacity">
                        <Store size={120} />
                    </div>
                    <div className="flex items-start justify-between relative z-10">
                        <div className="space-y-2">
                            <div className="flex items-center gap-2">
                                <h3 className="text-xl font-black text-zinc-100 uppercase tracking-tight">
                                    {i18n.t('settings.title_intelligence_store')}
                                </h3>
                                <span className="bg-emerald-500 text-[10px] font-black text-zinc-950 px-2 py-0.5 rounded-full uppercase tracking-widest animate-pulse">
                                    {i18n.t('settings.badge_alpha')}
                                </span>
                            </div>
                            <p className="text-zinc-500 text-xs max-w-md italic leading-relaxed">
                                Deploy high-fidelity LLMs and vision models directly to your local Swarm nodes with one-click orchestration. VRAM-aware and privacy-first.
                            </p>
                            <div className="flex items-center gap-4 mt-6">
                                <button
                                    onClick={() => navigate('/infra/model-store')}
                                    className="flex items-center gap-2 px-6 py-2.5 bg-emerald-600 hover:bg-emerald-500 text-white rounded-xl text-[10px] font-bold uppercase tracking-widest transition-colors active:scale-95"
                                >
                                    <Store size={14} /> {i18n.t('settings.btn_browse_models', { defaultValue: 'Browse Intelligence' })}
                                </button>
                                <div className="h-4 w-px bg-zinc-800" />
                                <div className="text-[10px] text-zinc-500 font-mono uppercase tracking-tighter">
                                    Swarm Discovery Active
                                </div>
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            {/* Sovereign Neural Handoff (IMR-02) */}
            <div className="space-y-4">
                <h2 className="text-sm font-bold text-zinc-500 uppercase tracking-widest flex items-center gap-2">
                    <Zap size={14} className="text-amber-500" />
                    {i18n.t('settings.header_neural_handoff')}
                </h2>
                <div className="bg-zinc-900/50 border border-zinc-800 rounded-xl p-6 space-y-6 relative overflow-hidden group">
                    <div className="absolute top-0 right-0 p-8 opacity-[0.03] group-hover:opacity-[0.1] transition-opacity">
                        <Zap size={120} />
                    </div>

                    <div className="grid grid-cols-1 md:grid-cols-2 gap-6 relative z-10">
                        <div className="space-y-2">
                            <Tooltip content={i18n.t('settings.tooltip_browser_model')} position="top">
                                <label className="text-sm font-bold text-zinc-300 cursor-help w-max">
                                    {i18n.t('settings.label_browser_model')}
                                </label>
                            </Tooltip>
                            <input
                                type="text"
                                name="browser_specialist_model_id"
                                value={settings_state.browser_specialist_model_id}
                                onChange={handle_change}
                                placeholder="onnx-community/Gemma-2b-it-v2"
                                className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-2 text-sm text-zinc-100 focus:outline-none focus:border-amber-500 font-mono"
                            />
                        </div>

                        <div className="space-y-2">
                            <Tooltip content={i18n.t('settings.tooltip_computer_url')} position="top">
                                <label className="text-sm font-bold text-zinc-300 cursor-help w-max">
                                    {i18n.t('settings.label_computer_url')}
                                </label>
                            </Tooltip>
                            <input
                                type="text"
                                name="computer_architect_url"
                                value={settings_state.computer_architect_url}
                                onChange={handle_change}
                                placeholder="http://localhost:11434"
                                className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-2 text-sm text-zinc-100 focus:outline-none focus:border-amber-500 font-mono"
                            />
                        </div>
                    </div>

                    <div className="flex flex-col md:flex-row gap-6 pt-2 relative z-10">
                        <Settings_Toggle_Pill
                            label={i18n.t('settings.label_enable_handoff')}
                            subtitle="Tactical ↔ Strategic Escalation"
                            tooltip={i18n.t('settings.tooltip_enable_handoff')}
                            enabled={settings_state.enable_neural_handoff}
                            active_bg_class="bg-amber-500"
                            on_toggle={() =>
                                set_settings_state(prev => ({
                                    ...prev,
                                    enable_neural_handoff: !prev.enable_neural_handoff
                                }))
                            }
                        />

                        <Settings_Toggle_Pill
                            label={i18n.t('settings.label_sentinel_mode')}
                            subtitle="Real-time UI Integrity"
                            tooltip={i18n.t('settings.tooltip_sentinel_mode')}
                            enabled={settings_state.sentinel_mode}
                            active_bg_class="bg-green-500"
                            on_toggle={() =>
                                set_settings_state(prev => ({
                                    ...prev,
                                    sentinel_mode: !prev.sentinel_mode
                                }))
                            }
                        />
                    </div>
                </div>
            </div>

            {/* Template Distribution */}
            <Settings_Section_Shell
                title={i18n.t('settings.header_templates')}
                icon={<Store size={80} />}
                className="space-y-4 pb-12"
            >
                <div className="space-y-4 z-10 relative md:col-span-2">
                    <div className="flex items-center gap-4">
                        <div className="p-3 bg-green-500/10 rounded-lg text-green-400">
                            <Store size={24} />
                        </div>
                        <div>
                            <h3 className="text-sm font-bold text-zinc-300">{i18n.t('settings.title_template_store')}</h3>
                            <p className="text-xs text-zinc-500 leading-relaxed max-w-xl">
                                {i18n.t('settings.desc_template_store')}
                            </p>
                        </div>
                        <button
                            onClick={() => navigate('/store')}
                            className="ml-auto flex items-center gap-2 px-4 py-2 bg-green-600 hover:bg-green-500 text-white rounded-lg font-bold text-sm transition-colors shadow-lg"
                        >
                            <ExternalLink size={16} />
                            {i18n.t('settings.btn_open_store')}
                        </button>
                    </div>
                </div>
            </Settings_Section_Shell>
        </div>
    );
}

// Metadata: [Settings]
