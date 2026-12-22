/**
 * @docs ARCHITECTURE:Interface
 * @docs design:Components
 *
 * ### AI Assist Note
 * **Modal Escape Guard Hook**: Shared document-level `Escape` key handler for dialog overlays.
 * Ensures stacked modals (e.g., `Confirm_Dialog` atop an editor modal) dismiss only the
 * topmost `[role="dialog"]` in DOM order, preventing accidental discard of underlying edits.
 *
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Missing `role="dialog"` on the dialog element prevents topmost-order detection.
 * - **Telemetry Link**: Search `[use_modal_escape]` in UI logs.
 */

import { useEffect, type RefObject } from 'react';

/**
 * Registers a document-level `Escape` listener when `active` is true and invokes `on_close`
 * only if `dialog_ref.current` is the topmost `[role="dialog"]` in the document.
 */
export function useModalEscape(
    active: boolean,
    on_close: () => void,
    dialog_ref: RefObject<HTMLElement | null>
): void {
    useEffect(() => {
        if (!active) return;
        const handle_key_down = (e: KeyboardEvent) => {
            if (e.key !== 'Escape') return;
            const current = dialog_ref.current;
            const dialogs = document.querySelectorAll('[role="dialog"]');
            if (dialogs.length > 0 && current && dialogs[dialogs.length - 1] !== current) {
                return;
            }
            e.preventDefault();
            on_close();
        };
        document.addEventListener('keydown', handle_key_down);
        return () => document.removeEventListener('keydown', handle_key_down);
    }, [active, on_close, dialog_ref]);
}

// Metadata: [use_modal_escape]
