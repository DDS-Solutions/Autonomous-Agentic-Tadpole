/**
 * @docs ARCHITECTURE:TestSuites
 *
 * ### AI Assist Note
 * **mission_format.test**: Unit tests for `format_mission_title` covering paired
 * Socratic Gate envelopes, truncated/unclosed HTML comments, emoji-prefixed headings,
 * multi-line prompts, unified fallbacks, and linear-time ReDoS safety.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Raw Socratic metadata leakage or backtracking latency spikes.
 * - **Telemetry Link**: Search `[mission_format_test]` in console logs.
 */

import { describe, it, expect } from 'vitest';
import { format_mission_title, UNTITLED_MISSION_FALLBACK } from './mission_format';

describe('format_mission_title', () => {
    it('passes through clean mission titles unchanged', () => {
        expect(format_mission_title('Audit Swarm Security')).toBe('Audit Swarm Security');
        expect(format_mission_title('  Harden /v1/missions endpoint  ')).toBe(
            'Harden /v1/missions endpoint'
        );
    });

    it('strips full paired SOCRATIC_GATE_ENVELOPE contract blocks and returns the actual objective', () => {
        const full_envelope = [
            '<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED -->',
            '### 🛡️ Pre-Injected Socratic Context Contract (Zero-Stall Gate Pass)',
            '*Target Node: `Alpha` (`commander`) | Mission: Security Audit*',
            '',
            '1. 🎯 **[SCOPE_CONTRACT]**',
            '<!-- /SOCRATIC_GATE_ENVELOPE -->',
            '',
            '### 🛡️ MISSION OBJECTIVE: Audit authentication guardrails',
            'DEPARTMENT: Security',
        ].join('\n');

        expect(format_mission_title(full_envelope)).toBe('Audit authentication guardrails');
    });

    it('strips unpaired single comments, markdown headings, and emoji-prefixed MISSION OBJECTIVE labels', () => {
        expect(
            format_mission_title(
                '<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED --> ### Audit authentication guardrails'
            )
        ).toBe('Audit authentication guardrails');

        expect(format_mission_title('### 🛡️ MISSION OBJECTIVE: Fix CI pipeline')).toBe(
            'Fix CI pipeline'
        );

        expect(
            format_mission_title('<!-- header -->\n<!-- second\nmulti-line -->\n> Verify Merkle chain')
        ).toBe('Verify Merkle chain');
    });

    it('falls back consistently on truncated Socratic headers, unclosed comments, and empty inputs', () => {
        const cases: Array<string | null | undefined> = [
            null,
            undefined,
            '',
            '   \n\t  ',
            '<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED -->\n### 🛡️...',
            '<!-- SOCRATIC_GATE_ENVELOPE: PRE-CLEARED -->\n### 🛡️ Pre-Injected Socratic Context Contract...',
            '<!-- SOCRATIC_GATE_ENVELOPE: P...',
            '<!-- unclosed comment only',
            '### 🛡️ --- ...',
        ];

        for (const input of cases) {
            expect(format_mission_title(input)).toBe(UNTITLED_MISSION_FALLBACK);
        }
    });

    it('runs in strictly linear time on adversarial unclosed and repeated comment payloads', () => {
        const unclosed_flood = '<!--'.repeat(10_000);
        const unpaired_envelope_flood = '<!-- SOCRATIC_GATE_ENVELOPE -->'.repeat(5_000);

        const t0 = performance.now();
        expect(format_mission_title(unclosed_flood)).toBe(UNTITLED_MISSION_FALLBACK);
        expect(format_mission_title(unpaired_envelope_flood)).toBe(UNTITLED_MISSION_FALLBACK);
        const elapsed_ms = performance.now() - t0;

        expect(elapsed_ms).toBeLessThan(50);
    });
});

// Metadata: [mission_format_test]
