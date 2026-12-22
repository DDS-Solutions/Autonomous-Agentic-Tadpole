/**
 * @docs ARCHITECTURE:Utils
 *
 * ### AI Assist Note
 * **mission_format**: Pure display formatting utilities for mission titles and
 * Flight Recorder metadata. Strips internal Socratic Gate HTML comments and raw
 * Markdown heading markers before presentation.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Empty or punctuation-only mission titles falling back cleanly.
 * - **Telemetry Link**: Search `[mission_format]` in console logs.
 */

/** Default display title used when a mission title is empty or contains only internal metadata. */
export const UNTITLED_MISSION_FALLBACK = 'Untitled Sovereign Mission';

/**
 * Strips paired `SOCRATIC_GATE_ENVELOPE` blocks and any closed or unclosed HTML comments
 * in strictly linear O(n) time (no backtracking regexes).
 */
function strip_socratic_and_comments(input: string): string {
    let result = '';
    let cursor = 0;
    let no_more_closing_envelopes = false;

    while (cursor < input.length) {
        const start = input.indexOf('<!--', cursor);
        if (start === -1) {
            result += input.slice(cursor);
            break;
        }
        result += input.slice(cursor, start) + ' ';

        const after_open = input.slice(start + 4, start + 64).trimStart().toLowerCase();
        if (!no_more_closing_envelopes && after_open.startsWith('socratic_gate_envelope')) {
            let scan = start + 4;
            let matched_close_end = -1;
            while (scan < input.length) {
                const next_comment = input.indexOf('<!--', scan);
                if (next_comment === -1) break;
                const tag_preview = input.slice(next_comment + 4, next_comment + 64).trimStart().toLowerCase();
                if (tag_preview.startsWith('/socratic_gate_envelope')) {
                    const close_end = input.indexOf('-->', next_comment + 4);
                    if (close_end !== -1) {
                        matched_close_end = close_end + 3;
                    }
                    break;
                }
                scan = next_comment + 4;
            }
            if (matched_close_end !== -1) {
                cursor = matched_close_end;
                continue;
            }
            no_more_closing_envelopes = true;
        }

        const end = input.indexOf('-->', start + 4);
        if (end === -1) {
            // Unclosed HTML comment: discard the remainder in O(n) time
            break;
        }
        cursor = end + 3;
    }

    return result;
}

/** Strips internal Socratic Gate envelopes, HTML comments, and Markdown prefixes from mission titles. */
export function format_mission_title(raw?: string | null): string {
    if (!raw) return UNTITLED_MISSION_FALLBACK;

    const stripped = strip_socratic_and_comments(raw);
    for (const raw_line of stripped.split(/\r?\n/)) {
        const line = raw_line
            .trim()
            .replace(/^[#>*\-\s]+/, '')
            .replace(/^(?:[^\p{L}\p{N}]*\s*)?MISSION\s+OBJECTIVE:\s*/iu, '')
            .replace(/\s+/g, ' ')
            .trim();

        if (!line || !/[\p{L}\p{N}]/u.test(line)) {
            continue;
        }
        if (/^(?:[^\p{L}\p{N}]*\s*)?pre-injected\s+socratic\s+context\s+contract/iu.test(line)) {
            continue;
        }
        return line;
    }

    return UNTITLED_MISSION_FALLBACK;
}

// Metadata: [mission_format]
