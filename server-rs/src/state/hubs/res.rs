//! @docs ARCHITECTURE:State
//!
//! ### AI Assist Note
//! **Infrastructure Engine**: Manages thread-safe access to heavy system
//! resources. Features **Lazy-Loaded Subsystems** (ONNX Audio, Vector
//! Memory, Code Graph) via `OnceCell` to minimize initial startup
//! footprint. Tracks warmup progress in the **Initialization Registry**
//! for real-time telemetry broadcasts.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: 200MB+ RAM spikes during ONNX model loading,
//!   LanceDB connection timeout, or deadlocks in the `CodeGraph`
//!   (parking_lot::RwLock) during workspace-wide scans.
//! - **Trace Scope**: `server-rs::state::hubs::res`
//! - **Telemetry Link**: Search `[res]` in tracing logs.

use std::sync::Arc;

use crate::agent::audio::NeuralAudioEngine;
use crate::agent::audio_cache::BunkerCache;
#[cfg(feature = "vector-memory")]
use crate::agent::memory::VectorMemory;
use crate::agent::rate_limiter::RateLimiter;
use crate::types::SubsystemStatus;
use crate::utils::graph::CodeGraph;
use crate::intelligence::graph::CodeSymbolGraph;
use crate::services::parser::SymbolParser;
use dashmap::DashMap;
use parking_lot::RwLock;
use reqwest::Client;
use sqlx::SqlitePool;
use tokio::sync::OnceCell;

/// Cached `LONG_TERM_MEMORY.md` snapshot keyed by `(mtime, byte_len, content)` for zero-cost hot reload.
pub type CachedMemoryContext = (Option<std::time::SystemTime>, Option<u64>, String);

/// Hub for heavy infrastructure resources and shared mission context.
///
/// This hub manages thread-safe access to core engines and persistence layers.
/// To minimize startup footprint, heavy components are loaded lazily via `OnceCell`.
///
/// ### AI Assist Note
/// This is the primary point of failure for dependency-related bugs.
/// Always check the `initialization_registry` or subsystem getters for `Ready` status.
///
/// @docs ARCHITECTURE:ResourceHub
pub struct ResourceHub {
    /// SQLite connection pool for persistent storage.
    pub pool: SqlitePool,
    /// Shared HTTP client with optimized connection pooling.
    pub http_client: Arc<Client>,
    /// Native engine for local audio synthesis (PCM) and transcription.
    /// @state: Deferred (Loaded lazily to save 200MB+ RAM)
    pub audio_engine: OnceCell<Arc<NeuralAudioEngine>>,
    /// Zero-latency semantic audio replicate cache for frequent phrases.
    #[allow(dead_code)]
    pub audio_cache: Arc<BunkerCache>,
    /// Graph of code relationships for RAG-enhanced tool search.
    /// @state: Deferred (Warmed up lazily to prevent CPU/RAM spikes)
    pub code_graph: OnceCell<Arc<RwLock<CodeGraph>>>,
    /// Symbol-level knowledge graph for blast radius analysis.
    pub symbol_graph: OnceCell<Arc<arc_swap::ArcSwap<CodeSymbolGraph>>>,
    /// Cached tiktoken BPE core.
    pub tokenizer_bpe: OnceCell<Option<Arc<tiktoken_rs::CoreBPE>>>,
    /// Global system identity context loaded from `directives/IDENTITY.md`.
    /// @state: Deferred
    pub identity_context: OnceCell<String>,
    /// Global long-term memory context loaded from `directives/LONG_TERM_MEMORY.md`.
    /// Cached with file `(mtime, len)` validation so Agent 99 post-mission updates hot-reload automatically.
    /// @state: Deferred
    pub memory_context: RwLock<Option<CachedMemoryContext>>,
    /// High-performance vector storage engine for long-term RAG.
    /// @state: Deferred
    #[cfg(feature = "vector-memory")]
    pub vector_memory: OnceCell<Arc<VectorMemory>>,
    /// Global swarm-wide knowledge vault for cross-mission intelligence.
    /// @state: Deferred
    #[cfg(feature = "vector-memory")]
    pub swarm_vault: OnceCell<Arc<VectorMemory>>,
    /// Persistent cross-cluster Institutional Knowledge Store.
    /// Durable, curated facts that survive restarts and cluster migrations.
    /// @state: Deferred
    pub knowledge_store: OnceCell<Arc<crate::agent::knowledge_store::KnowledgeStore>>,
    /// Cached rate limiters partitioned by model and provider.
    pub rate_limiters: DashMap<String, Arc<RateLimiter>>,
    /// Tracks the initialization status of all subsystems (Phase 3).
    /// @telemetry: engine:health broadcasts this registry.
    pub initialization_registry: DashMap<String, SubsystemStatus>,
    /// System hardware profiler for sovereign compute telemetry.
    pub hardware_profiler: Arc<crate::system::profiler::HardwareProfiler>,
    /// Global Access Control List service for tool governance.
    pub acl: Arc<dyn crate::agent::runner::service_traits::AclServiceTrait>,
    /// System prompt template renderer.
    pub renderer: Arc<dyn crate::agent::runner::service_traits::PromptRendererTrait>,
    /// Base directory for relative path resolution.
    pub base_dir: std::path::PathBuf,
    /// Global resource arbiter to prevent thread-pool exhaustion during heavy I/O.
    pub arbiter: Arc<tokio::sync::Semaphore>,
    /// Sovereign Context Protocol (SSCP) arbiter for SSD tiering.
    pub continuity_arbiter: Arc<crate::agent::continuity::ContextArbiter>,
    /// High-fidelity code parser for symbol extraction.
    pub parser: Arc<SymbolParser>,
    /// Dynamic boot-time cryptographically secure salt. Used for path obfuscation.
    pub obfuscation_salt: String,
    /// Absolute path to git binary, resolved at boot.
    pub git_path: Option<std::path::PathBuf>,
    /// Atomic concurrency gate to prevent simultaneous symbol graph rebuilds.
    pub is_rebuilding_symbol_graph: std::sync::atomic::AtomicBool,
    /// Shared in-memory tool cache with mtime and file size invalidation.
    pub tool_cache: Arc<parking_lot::Mutex<crate::agent::runner::tools::cache::SharedToolCache>>,
    /// Sovereign inference concurrency governor (serializes local model execution under privacy mode).
    pub inference_semaphore: Arc<tokio::sync::Semaphore>,
    /// Process-wide mutex serializing Git worktree merges into the main repository HEAD.
    pub worktree_merge_lock: Arc<tokio::sync::Mutex<()>>,
}

impl ResourceHub {
    /// Updates the status of a specific subsystem.
    ///
    /// ### Side Effects
    /// 1. Updates the internal `initialization_registry` DashMap.
    /// 2. Subsequent `engine:health` heartbeats will reflect this new state.
    ///
    /// ### AI Assist Note
    /// This is the primary method for reporting warmup progress.
    pub fn set_subsystem_status(&self, name: &str, status: SubsystemStatus) {
        self.initialization_registry
            .insert(name.to_string(), status);
    }

    #[allow(dead_code)]
    pub fn get_initialization_snapshot(
        &self,
    ) -> std::collections::HashMap<String, SubsystemStatus> {
        self.initialization_registry
            .iter()
            .map(|entry| (entry.key().clone(), entry.value().clone()))
            .collect()
    }

    /// Lazily initializes and returns the ONNX audio engine.
    #[allow(dead_code)]
    pub async fn get_audio_engine(&self) -> Result<Arc<NeuralAudioEngine>, crate::error::AppError> {
        if self.audio_engine.get().is_none() {
            self.set_subsystem_status("Audio", SubsystemStatus::Warming(0.5));
        }
        let engine = self
            .audio_engine
            .get_or_try_init(|| async {
                let e = NeuralAudioEngine::new().await?;
                Ok::<_, crate::error::AppError>(Arc::new(e))
            })
            .await?;
        self.set_subsystem_status("Audio", SubsystemStatus::Ready);
        Ok(engine.clone())
    }

    /// Lazily initializes and returns the code graph.
    pub async fn get_code_graph(&self) -> Arc<RwLock<CodeGraph>> {
        if self.code_graph.get().is_none() {
            self.set_subsystem_status("CodeGraph", SubsystemStatus::Warming(0.0));
        }
        let graph = self
            .code_graph
            .get_or_init(|| async {
                Arc::new(RwLock::new(CodeGraph::new(std::path::PathBuf::from("."))))
            })
            .await;
        graph.clone()
    }

    /// Lazily initializes and returns the symbol-level knowledge graph.
    pub async fn get_symbol_graph(&self) -> Result<Arc<arc_swap::ArcSwap<CodeSymbolGraph>>, crate::error::AppError> {
        let salt = self.obfuscation_salt.clone();
        let base_dir = self.base_dir.clone();
        let graph = self
            .symbol_graph
            .get_or_init(|| async {
                self.set_subsystem_status("SymbolGraph", SubsystemStatus::Warming(0.0));
                let mut g = CodeSymbolGraph::new(base_dir);
                let result = tokio::task::spawn_blocking(move || {
                    let result = g.build(&salt);
                    (g, result)
                })
                .await;
                let (built_g, status) = match result {
                    Ok((g, Ok(true))) => (g, SubsystemStatus::Ready),
                    Ok((g, Ok(false))) => {
                        if g.graph.node_count() > 0 {
                            tracing::warn!(
                                "[res] Symbol graph hit resource cap ({} nodes, {} edges); serving bounded snapshot.",
                                g.graph.node_count(),
                                g.graph.edge_count()
                            );
                            (g, SubsystemStatus::Ready)
                        } else {
                            (g, SubsystemStatus::Failed("Graph build exceeded its resource bounds".to_string()))
                        }
                    }
                    Ok((g, Err(e))) => {
                        tracing::error!("[res] Symbol graph initialization failed: {}", e);
                        (g, SubsystemStatus::Failed(e.to_string()))
                    }
                    Err(e) => {
                        tracing::error!("[res] Symbol graph initialization task failed: {}", e);
                        (CodeSymbolGraph::new(self.base_dir.clone()), SubsystemStatus::Failed(e.to_string()))
                    }
                };
                self.set_subsystem_status("SymbolGraph", status);
                Arc::new(arc_swap::ArcSwap::new(Arc::new(built_g)))
            })
            .await;
        if let Some(status) = self.initialization_registry.get("SymbolGraph") {
            if let SubsystemStatus::Failed(message) = status.value() {
                return Err(crate::error::AppError::InternalServerError(format!("Symbol graph is unavailable: {message}")));
            }
        }
        Ok(graph.clone())
    }

    /// Lazily initializes and returns the cached tiktoken BPE core.
    pub async fn get_tokenizer_bpe(&self) -> Option<Arc<tiktoken_rs::CoreBPE>> {
        self.tokenizer_bpe
            .get_or_init(|| async { tiktoken_rs::cl100k_base().ok().map(Arc::new) })
            .await
            .clone()
    }

    /// Lazily initializes and returns the identity context.
    pub async fn get_identity_context(&self) -> Result<String, crate::error::AppError> {
        if self.identity_context.get().is_none() {
            self.set_subsystem_status("Identity", SubsystemStatus::Warming(0.0));
        }
        let identity = self
            .identity_context
            .get_or_try_init(|| async {
                let path = self.base_dir.join("directives/IDENTITY.md");
                tokio::fs::read_to_string(path).await.map_err(crate::error::AppError::Io)
            })
            .await?;
        self.set_subsystem_status("Identity", SubsystemStatus::Ready);
        Ok(identity.clone())
    }

    /// Lazily loads and returns the long-term memory context, automatically reloading
    /// whenever `directives/LONG_TERM_MEMORY.md` changes on disk (`mtime` or byte length check).
    pub async fn get_memory_context(&self) -> Result<String, crate::error::AppError> {
        let path = self.base_dir.join("directives/LONG_TERM_MEMORY.md");
        let meta = tokio::fs::metadata(&path).await.ok();
        let current_mtime = meta.as_ref().and_then(|m| m.modified().ok());
        let current_len = meta.as_ref().map(|m| m.len());

        {
            let guard = self.memory_context.read();
            if let Some((cached_mtime, cached_len, cached_content)) = guard.as_ref() {
                if current_mtime.is_some()
                    && *cached_mtime == current_mtime
                    && *cached_len == current_len
                {
                    return Ok(cached_content.clone());
                }
            } else {
                self.set_subsystem_status("Memory", SubsystemStatus::Warming(0.0));
            }
        }

        let memory = tokio::fs::read_to_string(&path)
            .await
            .map_err(crate::error::AppError::Io)?;
        {
            let mut guard = self.memory_context.write();
            *guard = Some((current_mtime, current_len, memory.clone()));
        }
        self.set_subsystem_status("Memory", SubsystemStatus::Ready);
        Ok(memory)
    }

    /// Lazily initializes and returns the vector memory engine (Phase 3).
    #[cfg(feature = "vector-memory")]
    pub async fn get_vector_memory(&self) -> Result<Arc<VectorMemory>, crate::error::AppError> {
        if self.vector_memory.get().is_none() {
            self.set_subsystem_status("VectorMemory", SubsystemStatus::Warming(0.0));
        }
        let memory = self
            .vector_memory
            .get_or_try_init(|| async {
                let v = VectorMemory::connect("data/memory/global", "memories").await?;
                Ok::<_, crate::error::AppError>(Arc::new(v))
            })
            .await?;
        self.set_subsystem_status("VectorMemory", SubsystemStatus::Ready);
        Ok(memory.clone())
    }

    /// Lazily initializes and returns the swarm knowledge vault (Phase 3).
    #[cfg(feature = "vector-memory")]
    pub async fn get_swarm_vault(&self) -> Result<Arc<VectorMemory>, crate::error::AppError> {
        if self.swarm_vault.get().is_none() {
            self.set_subsystem_status("SwarmVault", SubsystemStatus::Warming(0.0));
        }
        let memory = self
            .swarm_vault
            .get_or_try_init(|| async {
                let v = VectorMemory::connect("data/swarm/global_vault", "vault_entries").await?;
                Ok::<_, crate::error::AppError>(Arc::new(v))
            })
            .await?;
        self.set_subsystem_status("SwarmVault", SubsystemStatus::Ready);
        Ok(memory.clone())
    }

    /// Lazily initializes and returns the Institutional Knowledge Store.
    pub async fn get_knowledge_store(
        &self,
    ) -> Result<Arc<crate::agent::knowledge_store::KnowledgeStore>, crate::error::AppError> {
        if self.knowledge_store.get().is_none() {
            self.set_subsystem_status("KnowledgeStore", SubsystemStatus::Warming(0.0));
        }
        let ks = self
            .knowledge_store
            .get_or_try_init(|| async {
                let store = crate::agent::knowledge_store::KnowledgeStore::new(self.pool.clone());
                Ok::<_, crate::error::AppError>(Arc::new(store))
            })
            .await?;
        self.set_subsystem_status("KnowledgeStore", SubsystemStatus::Ready);
        Ok(ks.clone())
    }
}



// Metadata: [res]
