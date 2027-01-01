//! @docs ARCHITECTURE:State
//!
//! ### AI Assist Note
//! **AppState Mock & Test Pool Constructors**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `boot_mock`.
//! - **Telemetry Link**: Search `[boot_mock]` in tracing logs.

use dashmap::DashMap;
use parking_lot::RwLock;
use sqlx::SqlitePool;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize};
use std::sync::Arc;
use tokio::sync::OnceCell;
use crate::services::parser::SymbolParser;
use crate::state::hubs::comm::CommunicationHub;
use crate::state::hubs::gov::GovernanceHub;
use crate::state::hubs::reg::RegistryHub;
use crate::state::hubs::res::ResourceHub;
use crate::state::hubs::sec::SecurityHub;
use crate::state::AppState;
use crate::types::SubsystemStatus;

impl AppState {
    /// Mock constructor for unit tests
    #[allow(dead_code)]
    pub async fn new_mock() -> Self {
        Self::new_mock_ext(false).await
    }

    /// Lighter mock constructor that skips database seeding and non-essential subsystems.
    /// Ideal for high-performance unit tests.
    #[allow(dead_code)]
    pub async fn new_minimal_mock() -> Self {
        Self::new_mock_ext(true).await
    }

    /// Creates an AppState using a provided pool. Useful for testing.
    #[allow(dead_code)]
    pub async fn with_pool(pool: SqlitePool) -> Self {
        let (tx, _) = tokio::sync::broadcast::channel(5000);
        let (event_tx, _) = tokio::sync::broadcast::channel(5000);
        let (audio_stream_tx, _) = tokio::sync::broadcast::channel(5000);
        let (telemetry_tx, _) = tokio::sync::broadcast::channel(5000);
        let (pulse_tx, _) = tokio::sync::broadcast::channel(5000);

        // SEC: Use unique temporary directories for test base_dir to avoid shared-state
        // race conditions in parallel unit tests (INFRA-01).
        let base_dir = std::env::temp_dir().join(format!("tadpole-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base_dir).ok();

        let comms = Arc::new(CommunicationHub {
            tx,
            event_tx,
            telemetry_tx: telemetry_tx.clone(),
            audio_stream_tx,
            pulse_tx,
            oversight_queue: DashMap::new(),
            oversight_resolvers: DashMap::new(),
            oversight_answers: DashMap::new(),
            mission_leases: DashMap::new(),
            steering_queues: DashMap::new(),
            escalation_resolvers: DashMap::new(),
            active_runners: DashMap::new(),
            mission_contexts: DashMap::new(),
            mission_handles: DashMap::new(),
            blackboard: Arc::new(crate::agent::blackboard::SharedBlackboard::new()),
            event_sequence: std::sync::atomic::AtomicU64::new(0),
        });

        let governance = Arc::new(GovernanceHub {
            auto_approve_safe_skills: AtomicBool::new(true),
            max_agents: AtomicU32::new(10),
            max_clusters: AtomicU32::new(5),
            max_swarm_depth: AtomicU32::new(3),
            max_task_length: AtomicUsize::new(4096),
            default_budget_usd: RwLock::new(0.50),
            active_agents: AtomicU32::new(0),
            recruit_count: AtomicU32::new(0),
            tpm_accumulator: AtomicUsize::new(0),
            privacy_mode: AtomicBool::new(false),
            observed_max_depth: AtomicU32::new(0),
        });

        let permission_policy = Arc::new(crate::security::permissions::PermissionPolicy::new(
            pool.clone(),
        ));

        let secret_redactor = Arc::new(crate::secret_redactor::SecretRedactor::noop());

        let registry = Arc::new(RegistryHub {
            lifecycle_locks: crate::state::hubs::reg::lifecycle_locks(),
            agents: DashMap::new(),
            providers: DashMap::new(),
            provider_health: DashMap::new(),
            provider_failures: DashMap::new(),
            models: DashMap::new(),
            nodes: DashMap::new(),
            skills: Arc::new(crate::agent::script_skills::ScriptSkillsRegistry::mock(
                base_dir.clone(),
            )),
            skill_registry: Arc::new(crate::agent::skill_manifest::SkillRegistry::new()),
            mcp_host: Arc::new(crate::agent::mcp::McpHost::new(
                telemetry_tx,
                None,
                permission_policy.clone(),
                secret_redactor.clone(),
            )),
            hooks: Arc::new(crate::agent::hooks::HooksManager::new(&base_dir)),
            tool_registry: Arc::new(
                crate::agent::runner::tools::dispatcher::Dispatcher::new().registry,
            ),
        });

        let _ = sqlx::query(
            "CREATE TABLE IF NOT EXISTS agent_quotas (
                id TEXT PRIMARY KEY NOT NULL,
                entity_id TEXT NOT NULL UNIQUE,
                budget_usd REAL NOT NULL DEFAULT 0.50,
                used_usd REAL NOT NULL DEFAULT 0.0,
                reset_period TEXT NOT NULL DEFAULT 'daily',
                last_reset_at DATETIME NOT NULL,
                next_reset_at DATETIME NOT NULL
            )",
        )
        .execute(&pool)
        .await;
        let _ = sqlx::query(
            "CREATE TABLE IF NOT EXISTS mission_quotas (
                id TEXT PRIMARY KEY NOT NULL,
                cluster_id TEXT NOT NULL UNIQUE,
                budget_usd REAL NOT NULL DEFAULT 5.0,
                used_usd REAL NOT NULL DEFAULT 0.0,
                reset_period TEXT NOT NULL DEFAULT 'daily',
                last_reset_at DATETIME NOT NULL,
                next_reset_at DATETIME NOT NULL
            )",
        )
        .execute(&pool)
        .await;

        let security = Arc::new(SecurityHub {
            audit_trail: Arc::new(
                crate::security::audit::MerkleAuditTrail::with_pool(pool.clone()).await,
            ),
            budget_guard: Arc::new(crate::security::metering::BudgetGuard::new(pool.clone())),
            shell_scanner: Arc::new(crate::security::scanner::ShellScanner::new(
                secret_redactor.clone(),
            )),
            secret_redactor,
            system_monitor: Arc::new(crate::security::monitoring::SecurityMonitor::new())
                as Arc<dyn crate::agent::runner::service_traits::SystemMonitorTrait>,
            permission_policy,
            verification_gate: Arc::new(
                crate::agent::verification_gate::VerificationGate::default(),
            ),
            deploy_token: "test-token".to_string(),
            admin_token: None,
            readonly_token: None,
            deploy_token_old: None,
            deploy_token_new: None,
            token_rotated_at: None,
            token_grace_secs: None,
            conflict: Arc::new(crate::security::conflict::ConflictManager::new()),
        });

        let inference_permits = if std::env::var("PRIVACY_MODE")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false)
        {
            1
        } else {
            std::env::var("INFERENCE_CONCURRENCY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(if cfg!(test) { 32 } else { 4 })
        };

        let (boot_tx, boot_rx) = tokio::sync::watch::channel(false);

        Self {
            comms,
            governance,
            registry,
            security,
            resources: Arc::new(ResourceHub {
                pool,
                http_client: Arc::new(reqwest::Client::new()),
                audio_engine: OnceCell::new(),
                audio_cache: Arc::new(crate::agent::audio_cache::BunkerCache::mock()),
                code_graph: OnceCell::new(),
                symbol_graph: OnceCell::new(),
                tokenizer_bpe: OnceCell::new(),
                identity_context: OnceCell::new(),
                memory_context: OnceCell::new(),
                knowledge_store: OnceCell::new(),
                #[cfg(feature = "vector-memory")]
                vector_memory: OnceCell::new(),
                #[cfg(feature = "vector-memory")]
                swarm_vault: OnceCell::new(),
                rate_limiters: DashMap::new(),
                initialization_registry: DashMap::new(),
                hardware_profiler: Arc::new(crate::system::profiler::HardwareProfiler::new()),
                acl: Arc::new(crate::services::acl_service::AclService),
                renderer: Arc::new(crate::agent::runner::prompt_renderer::PromptRenderer),
                base_dir: base_dir.clone(),
                arbiter: Arc::new(tokio::sync::Semaphore::new(4)),
                continuity_arbiter: Arc::new(crate::agent::continuity::ContextArbiter::new(
                    Arc::new(crate::agent::continuity::SSDManager::new(
                        base_dir.join("data").join("cache").join("context"),
                    )),
                )),
                parser: Arc::new(SymbolParser::new()),
                obfuscation_salt: uuid::Uuid::new_v4().to_string(),
                git_path: which::which("git").ok(),
                is_rebuilding_symbol_graph: AtomicBool::new(false),
                tool_cache: Arc::new(parking_lot::Mutex::new(
                    crate::agent::runner::tools::cache::SharedToolCache::new(),
                )),
                inference_semaphore: Arc::new(tokio::sync::Semaphore::new(inference_permits)),
                worktree_merge_lock: Arc::new(tokio::sync::Mutex::new(())),
            }),
            base_dir,
            actors: OnceCell::new(),
            boot_gate: (boot_tx, boot_rx),
            hot_reload_tx: tokio::sync::watch::channel(false).0,
            event_bus: Arc::new(crate::system::event_bus::SystemEventBus::new()),
            start_time: chrono::Utc::now(),
        }
    }

    async fn new_mock_ext(minimal: bool) -> Self {
        let database_url = if minimal {
            "sqlite::memory:?skip_seed=true"
        } else {
            "sqlite::memory:"
        };

        let pool = crate::db::init_db(database_url)
            .await
            .map_err(|e| {
                eprintln!("🚨 CRITICAL: Failed to init test DB: {:?}", e);
                e
            })
            .unwrap_or_else(|_| panic!("Failed to initialize in-memory test database"));

        let state = Self::with_pool(pool).await;
        state
            .resources
            .set_subsystem_status("Database", SubsystemStatus::Ready);
        state
            .resources
            .set_subsystem_status("Agents", SubsystemStatus::Ready);
        state
            .resources
            .set_subsystem_status("MCP", SubsystemStatus::Ready);
        state
    }
}

// Metadata: [boot_mock]
