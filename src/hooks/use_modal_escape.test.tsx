/**
 * @docs ARCHITECTURE:Interface
 *
 * ### AI Assist Note
 * **Modal Escape Regression Suite**: Three-path unit tests verifying single-dialog Escape
 * dismissal, inactive/non-Escape isolation, and topmost-only stacked dialog behavior.
 *
 * ### 🔍 Debugging & Observability
 * - **Telemetry Link**: Search `[use_modal_escape_test]` in Vitest output.
 */

import { useRef } from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, fireEvent } from '@testing-library/react';
import { useModalEscape } from './use_modal_escape';

function Test_Modal({
    id,
    active = true,
    on_close,
}: {
    id: string;
    active?: boolean;
    on_close: () => void;
}) {
    const ref = useRef<HTMLDivElement>(null);
    useModalEscape(active, on_close, ref);
    if (!active) return null;
    return (
        <div ref={ref} role="dialog" aria-modal="true" data-testid={id}>
            <input aria-label={`${id}-input`} />
        </div>
    );
}

describe('use_modal_escape', () => {
    it('closes a single active dialog when Escape is pressed (Happy Path)', () => {
        const on_close = vi.fn();
        render(<Test_Modal id="single" on_close={on_close} />);

        fireEvent.keyDown(document, { key: 'Escape' });
        expect(on_close).toHaveBeenCalledTimes(1);
    });

    it('ignores non-Escape keys and inactive dialogs (Failure Path)', () => {
        const on_close_active = vi.fn();
        const on_close_inactive = vi.fn();
        render(
            <>
                <Test_Modal id="active" active={true} on_close={on_close_active} />
                <Test_Modal id="inactive" active={false} on_close={on_close_inactive} />
            </>
        );

        fireEvent.keyDown(document, { key: 'Enter' });
        expect(on_close_active).not.toHaveBeenCalled();
        expect(on_close_inactive).not.toHaveBeenCalled();

        fireEvent.keyDown(document, { key: 'Escape' });
        expect(on_close_active).toHaveBeenCalledTimes(1);
        expect(on_close_inactive).not.toHaveBeenCalled();
    });

    it('dismisses only the topmost dialog when modals are stacked (Edge Case Path)', () => {
        const on_close_editor = vi.fn();
        const on_close_confirm = vi.fn();
        render(
            <>
                <Test_Modal id="editor" on_close={on_close_editor} />
                <Test_Modal id="confirm" on_close={on_close_confirm} />
            </>
        );

        fireEvent.keyDown(document, { key: 'Escape' });
        expect(on_close_confirm).toHaveBeenCalledTimes(1);
        expect(on_close_editor).not.toHaveBeenCalled();
    });
});

// Metadata: [use_modal_escape_test]
