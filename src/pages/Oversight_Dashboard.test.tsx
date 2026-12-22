/*
@docs ARCHITECTURE:UI

### AI Assist Note
**🛡️ Tadpole OS: Oversight Dashboard**
Core system module providing specialized functionality for the agent swarm.

### 🔍 Debugging & Observability
- **Failure Path**: Unexpected execution drift or type compatibility issues.
- **Telemetry Link**: Search `[Oversight_Dashboard_test]` in console logs.
*/

/**
 * @file Oversight_Dashboard.test.tsx
 * @description Suite for the High-Level Governance and Proposal Oversight dashboard.
 */
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { describe, it, expect, vi, beforeEach, type Mock } from 'vitest';
import Oversight_Dashboard from './Oversight_Dashboard';
import { tadpole_os_service } from '../services/tadpoleos_service';
import { use_workspace_store } from '../stores/workspace_store';
import { use_agent_store } from '../stores/agent_store';
import { useEngineStatus } from '../hooks/use_engine_status';

vi.mock('../hooks/use_engine_status', () => ({
    useEngineStatus: vi.fn(),
}));

vi.mock('../stores/workspace_store', () => ({
    use_workspace_store: Object.assign(vi.fn(), {
        getState: vi.fn(),
        subscribe: vi.fn(),
    }),
}));

vi.mock('../stores/agent_store', () => ({
    use_agent_store: Object.assign(vi.fn(), {
        getState: vi.fn(),
        subscribe: vi.fn(),
    }),
}));

vi.mock('../services/tadpoleos_service', () => ({
    tadpole_os_service: {
        send_command: vi.fn(),
        get_pending_oversight: vi.fn(),
        get_oversight_ledger: vi.fn(),
        decide_oversight: vi.fn(),
        kill_agents: vi.fn(),
        shutdown_engine: vi.fn(),
    }
}));

describe('Oversight_Dashboard Page', () => {
    const mock_pending_actions = [
        { 
            id: 'p1', 
            agent_id: 'agent-1', 
            role: 'Worker', 
            skill: 'file_write', 
            created_at: new Date().toISOString(), 
            timestamp: new Date().toISOString(), 
            tool_call: { 
                name: 'write', 
                params: { data: 'test' }, 
                agent_id: 'agent-1', 
                skill: 'write' 
            } 
        }
    ];

    const setup_mocks = (overrides: any = {}) => {
        (use_workspace_store as unknown as Mock).mockReturnValue({
            clusters: [{ id: 'cluster-1', name: 'Test Cluster', alpha_id: '1' }],
            active_proposals: {
                'cluster-1': {
                    cluster_id: 'cluster-1',
                    timestamp: Date.now(),
                    reasoning: 'TEST_REASONING',
                    changes: [{ agent_id: '1', proposed_role: 'New Role' }]
                }
            },
            apply_proposal: vi.fn(),
            dismiss_proposal: vi.fn(),
            ...overrides.workspace
        });

        (use_agent_store as unknown as Mock).mockReturnValue({
            agents: [{ id: '1', name: 'Alpha Agent', role: 'Worker' }],
            update_agent: vi.fn(),
            ...overrides.agents
        });
    };

    beforeEach(() => {
        vi.clearAllMocks();
        vi.stubGlobal('setInterval', vi.fn());
        
        (useEngineStatus as Mock).mockReturnValue({ is_online: true });
        setup_mocks();

        (tadpole_os_service.get_pending_oversight as Mock).mockResolvedValue(mock_pending_actions);
        (tadpole_os_service.get_oversight_ledger as Mock).mockResolvedValue([]);

        const store: Record<string, string> = {};
        vi.stubGlobal('localStorage', {
            getItem: (key: string) => store[key] || null,
            setItem: (key: string, value: string) => { store[key] = value; },
            clear: () => { Object.keys(store).forEach(k => delete store[k]); },
            removeItem: (key: string) => { delete store[key]; }
        });
    });

    it('renders the dashboard basic components', async () => {
        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);
        expect(await screen.findByRole('heading', { level: 2, name: /Action Ledger/i })).toBeInTheDocument();
    });

    it('approves an action', async () => {
        (tadpole_os_service.decide_oversight as Mock).mockResolvedValue({ status: 'success' });
        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);
        const btn = await screen.findByRole('button', { name: /^Approve$/i });
        fireEvent.click(btn);
        await waitFor(() => {
            expect(tadpole_os_service.decide_oversight).toHaveBeenCalledWith('p1', 'approved');
        });
    });

    it('renders proposals from workspace store', async () => {
        setup_mocks({
            workspace: {
                clusters: [{ id: 'c99', name: 'Cluster Omega', alpha_id: '9' }],
                active_proposals: {
                    'c99': {
                        cluster_id: 'c99',
                        timestamp: Date.now(),
                        reasoning: 'TEST_REASONING',
                        changes: []
                    }
                }
            }
        });

        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);
        expect(await screen.findByText(/Swarm Intelligence/i)).toBeInTheDocument();
        expect(await screen.findByText(/TEST_REASONING/)).toBeInTheDocument();
    });

    it('filters by cluster', async () => {
        setup_mocks({
            workspace: {
                clusters: [{ id: 'c1', name: 'Cluster Omega' }],
                active_proposals: {}
            }
        });

        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);
        const select = await screen.findByRole('combobox');
        await waitFor(() => {
            const options = screen.getAllByRole('option');
            return options.some(opt => opt.textContent === 'Cluster Omega');
        });
        fireEvent.change(select, { target: { value: 'c1' } });
        expect(select).toHaveValue('c1');
    });

    it('displays parent delegation directives indicator in header and item badge', async () => {
        (tadpole_os_service.get_pending_oversight as Mock).mockResolvedValue([
            {
                id: 'p-alpha-1',
                agent_id: 'agent-alpha',
                role: 'Commander',
                skill: 'spawn_subagent',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: {
                    name: 'spawn_subagent',
                    params: { mission: 'Inspect codebase' },
                    agent_id: 'agent-alpha',
                    skill: 'spawn_subagent'
                }
            },
            {
                id: 'p-worker-2',
                agent_id: 'agent-worker',
                role: 'Worker',
                skill: 'read_codebase_file',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: {
                    name: 'read_codebase_file',
                    params: { file_path: 'README.md' },
                    agent_id: 'agent-worker',
                    skill: 'read_codebase_file'
                }
            }
        ]);

        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);

        // Verify header badge displays parent delegation directives info
        const headerBadge = await screen.findByTestId('parent-delegation-header-badge');
        expect(headerBadge).toBeInTheDocument();
        expect(headerBadge).toHaveTextContent(/Parent Delegation Directives \(1\) — Coordinating Complex Multi-Agent Flows/i);

        // Verify priority hint
        expect(screen.getByText(/Prioritize parent delegation directives first/i)).toBeInTheDocument();

        // Verify item-level badge
        const itemBadge = screen.getByTestId('parent-directive-item-badge');
        expect(itemBadge).toBeInTheDocument();
        expect(itemBadge).toHaveTextContent(/Parent Delegation Directive/i);
    });

    it('renders suggested remediation button and populates operator guidance on click', async () => {
        (tadpole_os_service.get_pending_oversight as Mock).mockResolvedValue([
            {
                id: 'p-breaker-1',
                agent_id: 'agent-1',
                role: 'Worker',
                skill: '[CIRCUIT_BREAKER] read_file',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: {
                    name: 'read_file',
                    params: {
                        path: 'invalid.txt',
                        remediation: 'Verify file path or provide alternative parameter.'
                    },
                    agent_id: 'agent-1',
                    skill: '[CIRCUIT_BREAKER] read_file'
                }
            }
        ]);
        (tadpole_os_service.decide_oversight as Mock).mockResolvedValue({ status: 'success' });

        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);

        // Find suggested remediation button
        const remediationBtn = await screen.findByTestId('suggested-remediation-btn-p-breaker-1');
        expect(remediationBtn).toBeInTheDocument();
        expect(remediationBtn).toHaveTextContent(/Verify file path or provide alternative parameter/i);

        // Click suggested remediation button
        fireEvent.click(remediationBtn);

        // Input should now be populated with the remediation
        const guidanceInput = screen.getByTestId('oversight-guidance-input-p-breaker-1');
        expect(guidanceInput).toHaveValue('Verify file path or provide alternative parameter.');

        // Clicking approve should pass the populated guidance to decide_oversight
        const approveBtn = screen.getByRole('button', { name: /^Approve$/i });
        fireEvent.click(approveBtn);

        await waitFor(() => {
            expect(tadpole_os_service.decide_oversight).toHaveBeenCalledWith('p-breaker-1', 'approved', 'Verify file path or provide alternative parameter.');
        });
    });

    it('shows honest connection banner instead of silent fake data on fetch failure', async () => {
        (tadpole_os_service.get_pending_oversight as Mock).mockRejectedValue(new Error('401 Unauthorized'));
        (tadpole_os_service.get_oversight_ledger as Mock).mockRejectedValue(new Error('401 Unauthorized'));

        render(<MemoryRouter><Oversight_Dashboard /></MemoryRouter>);

        const banner = await screen.findByTestId('oversight-connection-banner');
        expect(banner).toBeInTheDocument();
        expect(banner).toHaveTextContent(/Live Oversight Disconnected/i);
        expect(banner).toHaveTextContent(/Preview Demo Data/i);
    });

    it('batch approves ONLY low-risk skills and skips high/medium risk and .env reads', async () => {
        (tadpole_os_service.get_pending_oversight as Mock).mockResolvedValue([
            {
                id: 'p-read',
                agent_id: 'a1',
                role: 'Worker',
                skill: 'read_file',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: { name: 'read_file', params: { path: 'README.md' }, agent_id: 'a1', skill: 'read_file' },
            },
            {
                id: 'p-env',
                agent_id: 'a1',
                role: 'Worker',
                skill: 'read_file',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: { name: 'read_file', params: { path: '.env' }, agent_id: 'a1', skill: 'read_file' },
            },
            {
                id: 'p-shell',
                agent_id: 'a1',
                role: 'Worker',
                skill: 'execute_shell',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: { name: 'execute_shell', params: {}, agent_id: 'a1', skill: 'execute_shell' },
            },
        ]);
        (tadpole_os_service.decide_oversight as Mock).mockResolvedValue({ status: 'success' });

        render(<MemoryRouter initialEntries={['/oversight']}><Oversight_Dashboard /></MemoryRouter>);

        const batchBtn = await screen.findByTestId('batch-approve-low-risk-btn');
        expect(batchBtn).toHaveTextContent(/Approve Low-Risk \(1\)/i);
        fireEvent.click(batchBtn);

        const dialog = await screen.findByRole('dialog');
        const confirmBtn = within(dialog).getByRole('button', { name: /Approve 1 Low-Risk/i });
        fireEvent.click(confirmBtn);

        await waitFor(() => {
            expect(tadpole_os_service.decide_oversight).toHaveBeenCalledTimes(1);
            expect(tadpole_os_service.decide_oversight).toHaveBeenCalledWith('p-read', 'approved');
        });
    });

    it('supports keyboard-first triage ONLY when /oversight is the active route (C3 regression)', async () => {
        (tadpole_os_service.decide_oversight as Mock).mockResolvedValue({ status: 'success' });

        // Mounted invisibly while user is on /dashboard: pressing 'a' MUST NOT approve anything
        const { unmount } = render(<MemoryRouter initialEntries={['/dashboard']}><Oversight_Dashboard /></MemoryRouter>);
        await screen.findByTestId('risk-badge-p1');
        fireEvent.keyDown(window, { key: 'a' });
        fireEvent.keyDown(window, { key: 'r' });
        expect(tadpole_os_service.decide_oversight).not.toHaveBeenCalled();
        unmount();

        // Active on /oversight: pressing 'a' approves focused item
        render(<MemoryRouter initialEntries={['/oversight']}><Oversight_Dashboard /></MemoryRouter>);
        await screen.findByTestId('risk-badge-p1');
        fireEvent.keyDown(window, { key: 'a' });

        await waitFor(() => {
            expect(tadpole_os_service.decide_oversight).toHaveBeenCalledWith('p1', 'approved');
        });
    });

    it('passes { confirm: true } to kill_agents and shutdown_engine via Confirm_Dialog (C4 regression)', async () => {
        (tadpole_os_service.kill_agents as Mock).mockResolvedValue({ success: true });
        (tadpole_os_service.shutdown_engine as Mock).mockResolvedValue({ success: true });

        render(<MemoryRouter initialEntries={['/oversight']}><Oversight_Dashboard /></MemoryRouter>);
        await screen.findByTestId('risk-badge-p1');

        // Halt Agents flow
        fireEvent.click(screen.getByRole('button', { name: /Halt Agents/i }));
        const haltDialog = await screen.findByRole('dialog');
        fireEvent.click(within(haltDialog).getByRole('button', { name: /^Confirm$/i }));
        await waitFor(() => {
            expect(tadpole_os_service.kill_agents).toHaveBeenCalledWith({ confirm: true });
        });

        // Shutdown Engine flow
        fireEvent.click(screen.getByRole('button', { name: /Kill Engine/i }));
        const killDialog = await screen.findByRole('dialog');
        fireEvent.click(within(killDialog).getByRole('button', { name: /^Confirm$/i }));
        await waitFor(() => {
            expect(tadpole_os_service.shutdown_engine).toHaveBeenCalledWith({ confirm: true });
        });
    });

    it('inspects top-level entry.params for secrets and emits warning toast on partial batch failure (H5 regression)', async () => {
        (tadpole_os_service.get_pending_oversight as Mock).mockResolvedValue([
            { id: 'p-safe-1', skill: 'read_file', params: { path: 'README.md' }, agent_id: 'a1', status: 'pending', created_at: new Date().toISOString() },
            { id: 'p-safe-2', skill: 'list_files', params: { dir: 'src' }, agent_id: 'a1', status: 'pending', created_at: new Date().toISOString() },
            { id: 'p-top-secret', skill: 'read_file', params: { path: '.env_local' }, agent_id: 'a1', status: 'pending', created_at: new Date().toISOString() },
        ]);
        (tadpole_os_service.decide_oversight as Mock)
            .mockResolvedValueOnce({ status: 'success' })
            .mockRejectedValueOnce(new Error('503 Unavailable'));

        render(<MemoryRouter initialEntries={['/oversight']}><Oversight_Dashboard /></MemoryRouter>);

        // Top-level .env_local read MUST be classified HIGH (not included in 2 safe low-risk items)
        expect(await screen.findByTestId('risk-badge-p-top-secret')).toHaveTextContent(/HIGH/i);
        const batchBtn = await screen.findByTestId('batch-approve-low-risk-btn');
        expect(batchBtn).toHaveTextContent('Approve Low-Risk (2)');

        fireEvent.click(batchBtn);
        const dialog = await screen.findByRole('dialog');
        fireEvent.click(within(dialog).getByRole('button', { name: /Approve 2 Low-Risk/i }));

        await waitFor(() => {
            expect(tadpole_os_service.decide_oversight).toHaveBeenCalledTimes(2);
            expect(tadpole_os_service.decide_oversight).not.toHaveBeenCalledWith('p-top-secret', 'approved');
        });
    });

    it('blocks hotkey a and batch approve on dual_control_required entries and strips diff_preview from localStorage', async () => {
        const stored: Record<string, string> = {};
        vi.stubGlobal('localStorage', {
            getItem: (key: string) => stored[key] || null,
            setItem: (key: string, value: string) => { stored[key] = value; },
            clear: () => { Object.keys(stored).forEach((k) => delete stored[k]); },
            removeItem: (key: string) => { delete stored[key]; },
        });

        (tadpole_os_service.get_pending_oversight as Mock).mockResolvedValue([
            {
                id: 'p-dual',
                agent_id: 'a1',
                role: 'Worker',
                skill: 'read_file',
                created_at: new Date().toISOString(),
                timestamp: new Date().toISOString(),
                tool_call: { name: 'read_file', params: { path: 'server-rs/src/middleware/auth.rs' }, agent_id: 'a1', skill: 'read_file' },
                decision_context: {
                    diff_preview: '+HUGE_SENSITIVE_DIFF_PREVIEW',
                    blast_radius_callers: 6,
                    impacted_tests: ['server-rs/src/middleware/auth.rs'],
                    dual_control_required: true,
                },
            },
        ]);
        (tadpole_os_service.decide_oversight as Mock).mockResolvedValue({ status: 'success' });

        render(<MemoryRouter initialEntries={['/oversight']}><Oversight_Dashboard /></MemoryRouter>);

        expect(await screen.findByTestId('dual-control-badge-p-dual')).toBeInTheDocument();
        expect(screen.queryByTestId('batch-approve-low-risk-btn')).not.toBeInTheDocument();

        // Single-key 'a' MUST NOT approve dual-control entries
        fireEvent.keyDown(window, { key: 'a' });
        expect(tadpole_os_service.decide_oversight).not.toHaveBeenCalled();

        // localStorage snapshot MUST strip diff_preview
        const serialized = stored['tadpole_oversight_pending'] || '';
        expect(serialized).not.toContain('HUGE_SENSITIVE_DIFF_PREVIEW');
    });
});





// Metadata: [Oversight_Dashboard_test]
