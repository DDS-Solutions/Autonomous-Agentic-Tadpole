/**
 * @docs ARCHITECTURE:Interface
 *
 * ### AI Assist Note
 * **Settings Helpers**: Pure numeric parsing utilities shared across modular Settings views.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Blank or non-finite numeric input gracefully reverts to `fallback`.
 * - **Telemetry Link**: Search `[settings_helpers]` in UI logs.
 */

/**
 * Safely parses numeric input strings from `<input type="number" | "range">`,
 * falling back to `fallback` when the input is cleared or non-finite (`NaN`).
 */
export function parse_numeric_setting(raw_value: string, fallback: number, is_float = false): number {
    if (typeof raw_value !== 'string' || raw_value.trim() === '') {
        return fallback;
    }
    const parsed = is_float ? Number.parseFloat(raw_value) : Number.parseInt(raw_value, 10);
    return Number.isFinite(parsed) ? parsed : fallback;
}

// Metadata: [settings_helpers]
