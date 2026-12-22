/**
 * @docs ARCHITECTURE:Interface
 * @docs design:Components
 *
 * ### AI Assist Note
 * **Settings Sections**: Modular domain sections (`Connection_Section`, `Appearance_Section`,
 * `Governance_Section`, `Swarm_Architecture_Section`) decomposed from `Settings.tsx` to preserve
 * single-responsibility boundaries and Neural Glass styling.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Validation error feedback on malformed engine URLs or numeric bounds.
 * - **Telemetry Link**: Search `[Settings_Sections]` in UI logs.
 */

import React from 'react';
import { Server, Monitor, Shield, Cpu } from 'lucide-react';
import type { Tadpole_OS_Settings } from '../../stores/settings_store';
import { Tooltip } from '../ui';
import { i18n } from '../../i18n';
import { parse_numeric_setting } from './settings_helpers';
import {
    Settings_Section_Shell,
    Settings_Range_Slider
} from './Settings_Primitives';

export interface Section_Props {
    settings_state: Tadpole_OS_Settings;
    on_change: (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) => void;
}

export function Connection_Section({
    settings_state,
    on_change,
    validation_error
}: Section_Props & { validation_error: string | null }): React.ReactElement {
    return (
        <Settings_Section_Shell title={i18n.t('settings.header_connection')} icon={<Server size={80} />}>
            <div className="space-y-3 z-10 relative">
                <Tooltip content={i18n.t('settings.tooltip_api_url')} position="top">
                    <label htmlFor="tadpole_os_url" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                        {i18n.t('settings.label_api_url')}
                    </label>
                </Tooltip>
                <input
                    id="tadpole_os_url"
                    type="text"
                    name="tadpole_os_url"
                    value={settings_state.tadpole_os_url}
                    onChange={on_change}
                    className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-3 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 focus:ring-1 focus:ring-emerald-500/20 transition-colors font-mono shadow-inner"
                    placeholder={i18n.t('settings.placeholder_api_url')}
                />
                <p className="text-xs text-zinc-500 leading-relaxed">{i18n.t('settings.desc_api_url')}</p>
                {validation_error && (
                    <p className="text-xs text-red-400 font-medium mt-1">{validation_error}</p>
                )}
            </div>
            <div className="space-y-3 z-10 relative">
                <Tooltip content={i18n.t('settings.tooltip_api_token')} position="top">
                    <label htmlFor="tadpole_os_api_key" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                        {i18n.t('settings.label_api_token')}
                    </label>
                </Tooltip>
                <input
                    id="tadpole_os_api_key"
                    type="password"
                    name="tadpole_os_api_key"
                    value={settings_state.tadpole_os_api_key}
                    onChange={on_change}
                    className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-3 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 focus:ring-1 focus:ring-emerald-500/20 transition-colors font-mono shadow-inner"
                    placeholder={i18n.t('settings.placeholder_api_token')}
                />
                <p className="text-xs text-zinc-500 leading-relaxed">{i18n.t('settings.desc_api_token')}</p>
            </div>
        </Settings_Section_Shell>
    );
}

export function Appearance_Section({ settings_state, on_change }: Section_Props): React.ReactElement {
    return (
        <Settings_Section_Shell title={i18n.t('settings.header_appearance')} icon={<Monitor size={80} />}>
            <div className="space-y-3 z-10 relative">
                <Tooltip content={i18n.t('settings.tooltip_theme')} position="top">
                    <label htmlFor="theme" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                        {i18n.t('settings.label_theme')}
                    </label>
                </Tooltip>
                <select
                    id="theme"
                    name="theme"
                    value={settings_state.theme}
                    onChange={on_change}
                    className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-3 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 transition-colors cursor-pointer"
                >
                    <option value="zinc">{i18n.t('settings.theme_zinc')}</option>
                    <option value="slate">{i18n.t('settings.theme_slate')}</option>
                    <option value="neutral">{i18n.t('settings.theme_neutral')}</option>
                </select>
            </div>
            <div className="space-y-3 z-10 relative">
                <Tooltip content={i18n.t('settings.tooltip_density')} position="top">
                    <label htmlFor="density" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                        {i18n.t('settings.label_density')}
                    </label>
                </Tooltip>
                <select
                    id="density"
                    name="density"
                    value={settings_state.density}
                    onChange={on_change}
                    className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-3 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 transition-colors cursor-pointer"
                >
                    <option value="compact">{i18n.t('settings.density_compact')}</option>
                    <option value="comfortable">{i18n.t('settings.density_comfortable')}</option>
                </select>
            </div>
            <div className="space-y-3 z-10 relative">
                <Tooltip content={i18n.t('settings.tooltip_backdrop_theme')} position="top">
                    <label htmlFor="backdrop_theme" className="text-sm font-bold text-zinc-300 block cursor-help w-max">
                        {i18n.t('settings.label_backdrop_theme')}
                    </label>
                </Tooltip>
                <select
                    id="backdrop_theme"
                    name="backdrop_theme"
                    value={settings_state.backdrop_theme}
                    onChange={on_change}
                    className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-3 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 transition-colors cursor-pointer"
                >
                    <option value="cyan">{i18n.t('settings.theme_cyan')}</option>
                    <option value="emerald">{i18n.t('settings.theme_emerald')}</option>
                    <option value="nebula">{i18n.t('settings.theme_nebula')}</option>
                    <option value="slate">{i18n.t('settings.theme_slate')}</option>
                    <option value="amber">{i18n.t('settings.theme_amber')}</option>
                </select>
            </div>
        </Settings_Section_Shell>
    );
}

export function Governance_Section({ settings_state, on_change }: Section_Props): React.ReactElement {
    return (
        <Settings_Section_Shell title={i18n.t('settings.header_governance')} icon={<Shield size={80} />}>
            <div className="space-y-3 z-10 relative">
                <div className="flex items-center justify-between">
                    <Tooltip content={i18n.t('settings.tooltip_auto_approve')} position="top">
                        <label htmlFor="auto_approve_safe_skills" className="text-sm font-bold text-zinc-300 cursor-help w-max">
                            {i18n.t('settings.label_auto_approve')}
                        </label>
                    </Tooltip>
                    <input
                        id="auto_approve_safe_skills"
                        type="checkbox"
                        name="auto_approve_safe_skills"
                        checked={settings_state.auto_approve_safe_skills}
                        onChange={on_change}
                        className="w-5 h-5 rounded border-zinc-700 bg-zinc-950 text-emerald-500 focus:ring-emerald-500/20 cursor-pointer"
                    />
                </div>
                <p className="text-xs text-zinc-500 leading-relaxed">
                    {i18n.t('settings.desc_auto_approve', { skills: 'weather, reasoning' })}
                </p>
            </div>

            {/* Privacy Shield Logic: Enables "Air-Gap Simulation" by stripping bulky system prompts and enforcing strict data-residency policies within the agent execution loop. */}
            <div className="space-y-3 z-10 relative p-4 bg-zinc-950/50 rounded-lg border border-zinc-800 group/shield">
                <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                        <div className={`p-1.5 rounded ${settings_state.privacy_mode ? 'bg-emerald-500/20 text-emerald-400' : 'bg-zinc-800 text-zinc-500'}`}>
                            <Shield size={14} className={settings_state.privacy_mode ? 'animate-pulse' : ''} />
                        </div>
                        <Tooltip content={i18n.t('settings.tooltip_privacy_mode')} position="top">
                            <label htmlFor="privacy_mode" className="text-sm font-bold text-zinc-300 cursor-help w-max">
                                {i18n.t('settings.label_privacy_mode')}
                            </label>
                        </Tooltip>
                        {settings_state.privacy_mode && (
                            <span className="text-[10px] font-bold bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 px-1.5 py-0.5 rounded uppercase tracking-tighter">
                                {i18n.t('settings.badge_air_gap')}
                            </span>
                        )}
                    </div>
                    <input
                        id="privacy_mode"
                        type="checkbox"
                        name="privacy_mode"
                        checked={settings_state.privacy_mode}
                        onChange={on_change}
                        className="w-5 h-5 rounded border-zinc-700 bg-zinc-950 text-emerald-500 focus:ring-emerald-500/20 cursor-pointer"
                    />
                </div>
                <p className="text-[11px] text-zinc-500 leading-relaxed italic">
                    {settings_state.privacy_mode
                        ? i18n.t('settings.desc_privacy_mode_on')
                        : i18n.t('settings.desc_privacy_mode_off')}
                </p>
                {settings_state.privacy_mode && (
                    <div className="mt-2 text-[10px] flex items-center gap-1.5 text-emerald-500/80 font-bold uppercase tracking-widest">
                        <div className="w-1 h-1 rounded-full bg-emerald-500 animate-ping" />
                        {i18n.t('settings.status_active_verification')}
                    </div>
                )}
            </div>
        </Settings_Section_Shell>
    );
}

export function Swarm_Architecture_Section({
    settings_state,
    on_numeric_change
}: {
    settings_state: Tadpole_OS_Settings;
    on_numeric_change: (name: string, value: number) => void;
}): React.ReactElement {
    return (
        <Settings_Section_Shell
            title={i18n.t('settings.header_architecture')}
            icon={<Cpu size={80} />}
            className="space-y-4 pb-12"
        >
            <div className="space-y-4 z-10 relative">
                <Settings_Range_Slider
                    id="max_agents"
                    label={i18n.t('settings.label_max_agents')}
                    tooltip={i18n.t('settings.tooltip_max_agents')}
                    min={1}
                    max={200}
                    value={settings_state.max_agents}
                    accent_class="accent-emerald-500"
                    on_change={(val) => on_numeric_change('max_agents', val)}
                />
                <Settings_Range_Slider
                    id="max_clusters"
                    label={i18n.t('settings.label_max_clusters')}
                    tooltip={i18n.t('settings.tooltip_max_clusters')}
                    min={1}
                    max={50}
                    value={settings_state.max_clusters}
                    accent_class="accent-cyan-500"
                    on_change={(val) => on_numeric_change('max_clusters', val)}
                />
                <Settings_Range_Slider
                    id="max_swarm_depth"
                    label={i18n.t('settings.label_max_depth')}
                    tooltip={i18n.t('settings.tooltip_max_depth')}
                    min={1}
                    max={10}
                    value={settings_state.max_swarm_depth}
                    accent_class="accent-amber-500"
                    on_change={(val) => on_numeric_change('max_swarm_depth', val)}
                />
            </div>

            <div className="space-y-4 z-10 relative">
                <div className="space-y-2">
                    <Tooltip content={i18n.t('settings.tooltip_max_tokens')} position="top">
                        <label htmlFor="max_task_length" className="text-sm font-bold text-zinc-300 cursor-help w-max">
                            {i18n.t('settings.label_max_tokens')}
                        </label>
                    </Tooltip>
                    <input
                        id="max_task_length"
                        type="number"
                        name="max_task_length"
                        value={settings_state.max_task_length}
                        onChange={(e) =>
                            on_numeric_change(
                                'max_task_length',
                                parse_numeric_setting(e.target.value, settings_state.max_task_length, false)
                            )
                        }
                        className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-2 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 font-mono"
                    />
                </div>

                <div className="space-y-2">
                    <Tooltip content={i18n.t('settings.tooltip_mission_budget')} position="top">
                        <label htmlFor="default_budget_usd" className="text-sm font-bold text-zinc-300 cursor-help w-max">
                            {i18n.t('settings.label_mission_budget', { symbol: i18n.t('agent_config.fiscal_symbol') })}
                        </label>
                    </Tooltip>
                    <div className="relative">
                        <span className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500 text-xs">
                            {i18n.t('agent_config.fiscal_symbol')}
                        </span>
                        <input
                            id="default_budget_usd"
                            type="number"
                            name="default_budget_usd"
                            step="0.1"
                            value={settings_state.default_budget_usd}
                            onChange={(e) =>
                                on_numeric_change(
                                    'default_budget_usd',
                                    parse_numeric_setting(e.target.value, settings_state.default_budget_usd, true)
                                )
                            }
                            className="w-full bg-zinc-950 border border-zinc-700 rounded-lg p-2 pl-6 text-sm text-zinc-100 focus:outline-none focus:border-emerald-500 font-mono"
                        />
                    </div>
                </div>

                <div className="p-3 bg-zinc-800/50 rounded-lg border border-zinc-700/50 mt-2">
                    <p className="text-[10px] text-zinc-500 leading-tight uppercase tracking-wider font-bold">
                        {i18n.t('settings.alert_architecture')}
                    </p>
                    <p className="text-[10px] text-zinc-400 mt-1 leading-relaxed">
                        {i18n.t('settings.desc_architecture_alert')}
                    </p>
                </div>
            </div>
        </Settings_Section_Shell>
    );
}

// Metadata: [Settings_Sections]
