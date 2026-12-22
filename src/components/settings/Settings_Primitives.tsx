/**
 * @docs ARCHITECTURE:Interface
 * @docs design:Components
 *
 * ### AI Assist Note
 * **Settings Primitives**: Reusable Neural Glass form primitives (`Settings_Section_Shell`,
 * `Settings_Range_Slider`, `Settings_Toggle_Pill`, and `parse_numeric_setting`) powering the
 * system Settings view.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Invalid numeric input parsed as `NaN` (guarded by `parse_numeric_setting`).
 * - **Telemetry Link**: Search `[Settings_Primitives]` in UI logs.
 */

import React from 'react';
import { Tooltip } from '../ui';
import { parse_numeric_setting } from './settings_helpers';

export interface Settings_Section_Shell_Props {
    title: React.ReactNode;
    icon: React.ReactNode;
    className?: string;
    children: React.ReactNode;
}

/**
 * Standard Two-Column Neural Glass Settings Section Card with subtle watermark icon.
 */
export function Settings_Section_Shell({
    title,
    icon,
    className = 'space-y-4',
    children
}: Settings_Section_Shell_Props): React.ReactElement {
    return (
        <div className={className}>
            <h2 className="text-sm font-bold text-zinc-500 uppercase tracking-widest flex items-center gap-2">
                {title}
            </h2>
            <div className="sovereign-panel grid grid-cols-1 md:grid-cols-2 gap-8 p-6 sm:p-8 group">
                <div className="absolute top-0 right-0 p-6 opacity-5 group-hover:opacity-10 transition-opacity pointer-events-none">
                    {icon}
                </div>
                {children}
            </div>
        </div>
    );
}

export interface Settings_Range_Slider_Props {
    id: string;
    label: string;
    tooltip: string;
    min: number;
    max: number;
    value: number;
    accent_class: string;
    on_change: (val: number) => void;
}

/**
 * Reusable numeric range slider with Tooltip label and live JetBrains Mono badge.
 */
export function Settings_Range_Slider({
    id,
    label,
    tooltip,
    min,
    max,
    value,
    accent_class,
    on_change
}: Settings_Range_Slider_Props): React.ReactElement {
    return (
        <div className="space-y-2">
            <div className="flex justify-between items-center">
                <Tooltip content={tooltip} position="top">
                    <label htmlFor={id} className="text-sm font-bold text-zinc-300 cursor-help w-max">
                        {label}
                    </label>
                </Tooltip>
                <span className="text-xs font-mono text-zinc-400 bg-zinc-800/50 px-2 py-1 rounded">{value}</span>
            </div>
            <input
                id={id}
                type="range"
                name={id}
                min={min}
                max={max}
                value={value}
                onChange={(e) => on_change(parse_numeric_setting(e.target.value, value, false))}
                className={`w-full h-1.5 bg-zinc-800 rounded-lg appearance-none cursor-pointer ${accent_class}`}
            />
        </div>
    );
}

export interface Settings_Toggle_Pill_Props {
    label: string;
    subtitle: string;
    tooltip: string;
    enabled: boolean;
    active_bg_class: string;
    on_toggle: () => void;
}

/**
 * Reusable pill toggle switch used in Neural Handoff & Sentinel controls.
 */
export function Settings_Toggle_Pill({
    label,
    subtitle,
    tooltip,
    enabled,
    active_bg_class,
    on_toggle
}: Settings_Toggle_Pill_Props): React.ReactElement {
    return (
        <div className="flex items-center justify-between p-4 bg-zinc-950/40 rounded-xl border border-zinc-800/80 flex-1 group/toggle">
            <div className="flex flex-col">
                <Tooltip content={tooltip} position="top">
                    <span className="text-sm font-bold text-zinc-200 cursor-help">{label}</span>
                </Tooltip>
                <span className="text-[10px] text-zinc-500 uppercase tracking-tighter">{subtitle}</span>
            </div>
            <button
                type="button"
                onClick={on_toggle}
                aria-label={label}
                aria-pressed={enabled}
                className={`w-12 h-6 rounded-full transition-colors relative focus:outline-none focus:ring-2 focus:ring-emerald-500 ${enabled ? active_bg_class : 'bg-zinc-700'}`}
            >
                <div className={`absolute top-1 w-4 h-4 rounded-full bg-zinc-100 transition-all ${enabled ? 'left-7' : 'left-1'}`} />
            </button>
        </div>
    );
}

// Metadata: [Settings_Primitives]
