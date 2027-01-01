//! @docs ARCHITECTURE:Core
//!
//! ### AI Assist Note
//! **Intelligence Service**: Exposes business logic for codebase querying,
//! including BFS dependency resolution and blast-radius tracking.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Timeout on large queries, missing paths in obfuscation map.
//! - **Telemetry Link**: Search `[intelligence]` in tracing logs.
//!

use crate::error::AppError;
use crate::intelligence::graph::{CodeSymbolGraph, SymbolNode};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeGraphLink {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphResponse {
    pub nodes: Vec<SymbolNode>,
    pub links: Vec<CodeGraphLink>,
    pub anomalies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebuildSummary {
    pub node_count: usize,
    pub edge_count: usize,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphRebuildResponse {
    pub status: String,
    pub dry_run: bool,
    pub summary: Option<RebuildSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolveResponse {
    pub symbols: Vec<SymbolNode>,
    pub budget: usize,
    pub accumulated_tokens: usize,
    pub truncation_estimate: bool,
}

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub struct IntelligenceService {
    state: Arc<AppState>,
}

impl IntelligenceService {
    pub fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    #[tracing::instrument(skip(self), fields(user_id, request_id))]
    pub async fn list_graph(
        &self,
        path_prefix: Option<String>,
        max_nodes: Option<usize>,
    ) -> Result<GraphResponse, AppError> {
        let workspace_root = self.state.resources.base_dir.clone();
        let prefix_clean = match path_prefix {
            Some(p) => {
                let normalized_input = p.replace('\\', "/");
                let safe_path = crate::utils::security::validate_path(&workspace_root, &normalized_input)
                    .map_err(|_| {
                        AppError::Forbidden(
                            "Invalid path boundary: potential path traversal detected".to_string(),
                        )
                    })?;
                let canon_base = workspace_root
                    .canonicalize()
                    .unwrap_or_else(|_| workspace_root.clone());
                let strip_unc = |path: &std::path::Path| -> std::path::PathBuf {
                    let s = path.to_string_lossy();
                    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
                        std::path::PathBuf::from(format!(r"\\{}", rest))
                    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
                        std::path::PathBuf::from(rest)
                    } else {
                        path.to_path_buf()
                    }
                };
                let base_clean = strip_unc(&canon_base);
                let safe_clean = strip_unc(safe_path.as_path());
                let rel = safe_clean
                    .strip_prefix(&base_clean)
                    .ok()
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|| normalized_input.trim_start_matches("./").to_string());
                if rel.is_empty() || rel == "." {
                    None
                } else {
                    Some(rel)
                }
            }
            None => None,
        };

        let limit = max_nodes
            .unwrap_or(crate::intelligence::graph::constants::MAX_NODES)
            .min(crate::intelligence::graph::constants::MAX_NODES);
        if limit == 0 {
            return Ok(GraphResponse {
                nodes: Vec::new(),
                links: Vec::new(),
                anomalies: Vec::new(),
            });
        }

        let graph_swap = self.state.resources.get_symbol_graph().await?;
        let swap_clone = Arc::clone(&graph_swap);
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let _cancel_guard = CancelOnDrop(Arc::clone(&cancel));

        let task_future = tokio::task::spawn_blocking(move || {
            let guard = swap_clone.load();

            let mut nodes = Vec::new();
            let mut links = Vec::new();
            let mut node_indices = std::collections::HashSet::new();

            // 1. Filter nodes based on optional path prefix (cooperatively cancellable)
            for idx in guard.graph.node_indices() {
                if cancel_worker.load(Ordering::Relaxed) {
                    return (Vec::new(), Vec::new(), Vec::new());
                }
                if let Some(node) = guard.graph.node_weight(idx) {
                    let matches = if let Some(ref prefix) = prefix_clean {
                        let real_path = guard
                            .obfuscated_to_real_path
                            .get(&node.path)
                            .map(|p| p.as_str())
                            .unwrap_or(&node.path);
                        let prefix_dir = if prefix.ends_with('/') {
                            prefix.clone()
                        } else {
                            format!("{}/", prefix)
                        };
                        real_path == prefix.as_str()
                            || real_path.starts_with(&prefix_dir)
                            || &node.path == prefix
                            || node.path.starts_with(&prefix_dir)
                    } else {
                        true
                    };

                    if matches {
                        if nodes.len() >= limit {
                            break;
                        }
                        node_indices.insert(idx);
                        nodes.push(node.clone());
                    }
                }
            }

            // 2. Filter edges: zero string allocations for non-matching edges
            use petgraph::visit::EdgeRef;
            for edge in guard.graph.edge_references() {
                if cancel_worker.load(Ordering::Relaxed) {
                    return (Vec::new(), Vec::new(), Vec::new());
                }
                if !node_indices.contains(&edge.source()) || !node_indices.contains(&edge.target())
                {
                    continue;
                }
                let source = match guard.graph.node_weight(edge.source()) {
                    Some(s) => s,
                    None => continue,
                };
                let target = match guard.graph.node_weight(edge.target()) {
                    Some(t) => t,
                    None => continue,
                };
                links.push(CodeGraphLink {
                    source: format!("{}:{}", source.path, source.name),
                    target: format!("{}:{}", target.path, target.name),
                });
            }

            if cancel_worker.load(Ordering::Relaxed) {
                return (Vec::new(), Vec::new(), Vec::new());
            }
            let filtered_anomalies = guard.find_anomalies_filtered(prefix_clean.as_deref());

            (nodes, links, filtered_anomalies)
        });

        let (nodes, links, anomalies) = match timeout(Duration::from_secs(5), task_future).await {
            Ok(res) => res.map_err(|e| {
                AppError::InternalServerError(format!("Graph processing thread panicked: {}", e))
            })?,
            Err(_) => {
                cancel.store(true, Ordering::Relaxed);
                return Err(AppError::DomainError {
                    code: "GRAPH_TIMEOUT".to_string(),
                    detail: "Code graph serialization timed out after 5 seconds".to_string(),
                    help_link: None,
                });
            }
        };

        Ok(GraphResponse {
            nodes,
            links,
            anomalies,
        })
    }

    #[tracing::instrument(skip(self), fields(user_id, request_id))]
    pub async fn rebuild_graph(&self, dry_run: bool) -> Result<GraphRebuildResponse, AppError> {
        // Atomic concurrency gate: reject concurrent rebuild requests with 409 Conflict
        if self
            .state
            .resources
            .is_rebuilding_symbol_graph
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_err()
        {
            return Err(AppError::Conflict(
                "A symbol graph rebuild is already in progress".to_string(),
            ));
        }

        struct RebuildGuard(Arc<crate::state::hubs::res::ResourceHub>);
        impl Drop for RebuildGuard {
            fn drop(&mut self) {
                self.0
                    .is_rebuilding_symbol_graph
                    .store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let rebuild_guard = RebuildGuard(Arc::clone(&self.state.resources));

        // The worker owns the gate through initialization, build, publication and DB sync.
        // Dropping an HTTP request detaches the task without allowing a second rebuild.
        tokio::spawn(async move {
            let resources = &rebuild_guard.0;
            // A failed initial snapshot can still seed a repair rebuild.
            let graph_swap = match resources.symbol_graph.get() {
                Some(graph) => graph.clone(),
                None => resources.get_symbol_graph().await?,
            };
            let salt = resources.obfuscation_salt.clone();
            let (root, config, repository) = {
                let graph = graph_swap.load();
                (
                    graph.root.clone(),
                    graph.config.clone(),
                    graph.repository.clone(),
                )
            };

            let (temp_graph, summary, success) = tokio::task::spawn_blocking(move || {
                let mut temp_graph = CodeSymbolGraph {
                    graph: petgraph::graph::DiGraph::new(),
                    index: std::collections::HashMap::new(),
                    obfuscated_to_real_path: std::collections::HashMap::new(),
                    repository,
                    config,
                    root,
                };
                let success = temp_graph.build(&salt)?;
                let summary = RebuildSummary {
                    node_count: temp_graph.graph.node_count(),
                    edge_count: temp_graph.graph.edge_count(),
                    file_count: temp_graph.repository.parse_cache.len(),
                };
                Ok::<_, AppError>((temp_graph, summary, success))
            })
            .await
            .map_err(|e| {
                AppError::InternalServerError(format!("Graph rebuild thread panicked: {}", e))
            })??;

            let mut status = if success { "success" } else { "warning" };
            if (success || temp_graph.graph.node_count() > 0) && !dry_run {
                graph_swap.store(Arc::new(temp_graph));
                resources.set_subsystem_status("SymbolGraph", crate::types::SubsystemStatus::Ready);
                let db_root = resources.base_dir.clone();
                let db_path = db_root.join(".code-review-graph").join("graph.db");
                if let Err(e) = crate::intelligence::graph_store::refresh_code_review_graph_db(
                    db_root,
                    db_path,
                    resources.obfuscation_salt.clone(),
                    resources.git_path.clone(),
                )
                .await
                {
                    tracing::warn!("[graph_store] SQLite graph sync failed: {}", e);
                    status = "warning";
                }
            }

            Ok(GraphRebuildResponse {
                status: status.to_string(),
                dry_run,
                summary: Some(summary),
            })
        })
        .await
        .map_err(|e| AppError::InternalServerError(format!("Graph rebuild task panicked: {}", e)))?
    }

    #[tracing::instrument(skip(self), fields(user_id, request_id))]
    pub async fn blast_radius(
        &self,
        name: &str,
        path: &str,
        max_nodes: Option<usize>,
    ) -> Result<Vec<SymbolNode>, AppError> {
        let graph_swap = self.state.resources.get_symbol_graph().await?;
        let snapshot = graph_swap.load_full();
        Ok(self.blast_radius_on_snapshot(snapshot, name, path, max_nodes).await?.0)
    }

    async fn blast_radius_on_snapshot(
        &self,
        snapshot: Arc<CodeSymbolGraph>,
        name: &str,
        path: &str,
        max_nodes: Option<usize>,
    ) -> Result<(Vec<SymbolNode>, bool), AppError> {
        let workspace_root = self.state.resources.base_dir.clone();
        let query_name = name.to_string();
        let query_path = path.replace('\\', "/");
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let _cancel_guard = CancelOnDrop(Arc::clone(&cancel));

        let task_future = tokio::task::spawn_blocking(move || {
            // Verify input path boundary unconditionally first
            if crate::utils::security::validate_path(&workspace_root, &query_path).is_err() {
                return Err(AppError::Forbidden(
                    "Invalid path boundary: potential path traversal detected".to_string(),
                ));
            }

            tracing::debug!(
                "[intelligence] Calculating blast radius for symbol: {}",
                query_name
            );

            // Reverse-resolve the physical raw path from the obfuscated path, or use directly if valid
            let raw_path = snapshot
                .obfuscated_to_real_path
                .get(&query_path)
                .map(|p| p.as_str())
                .unwrap_or(&query_path);

            // Verify resolved path resides within workspace boundary
            if crate::utils::security::validate_path(&workspace_root, raw_path).is_err() {
                return Err(AppError::Forbidden(
                    "Invalid path boundary: potential path traversal detected".to_string(),
                ));
            }

            Ok::<_, AppError>(snapshot.calculate_blast_radius_cancellable(
                &query_name,
                raw_path,
                max_nodes,
                Some(cancel_worker.as_ref()),
            ))
        });

        let affected = match timeout(Duration::from_secs(5), task_future).await {
            Ok(res) => res.map_err(|e| {
                AppError::InternalServerError(format!(
                    "Blast radius processing thread panicked: {}",
                    e
                ))
            })??,
            Err(_) => {
                cancel.store(true, Ordering::Relaxed);
                return Err(AppError::DomainError {
                    code: "BR_TIMEOUT".to_string(),
                    detail: "Blast radius computation timed out after 5 seconds".to_string(),
                    help_link: Some("https://tadpole.os/errors/br-timeout".to_string()),
                });
            }
        };

        Ok(affected)
    }

    #[tracing::instrument(skip(self), fields(user_id, request_id))]
    pub async fn resolve_context(
        &self,
        name: &str,
        path: &str,
        budget: usize,
    ) -> Result<ResolveResponse, AppError> {
        let workspace_root = self.state.resources.base_dir.clone();
        let graph_swap = self.state.resources.get_symbol_graph().await?;
        let swap_clone = Arc::clone(&graph_swap);
        let query_name = name.to_string();
        let query_path = path.replace('\\', "/");
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let _cancel_guard = CancelOnDrop(Arc::clone(&cancel));

        let bpe_arc = self.state.resources.get_tokenizer_bpe().await;
        let truncation_estimate = bpe_arc.is_none();

        let task_future = tokio::task::spawn_blocking(move || {
            // Verify input path boundary unconditionally first
            if crate::utils::security::validate_path(&workspace_root, &query_path).is_err() {
                return Err(AppError::Forbidden(
                    "Invalid path boundary: potential path traversal detected".to_string(),
                ));
            }

            tracing::debug!(
                "[intelligence] Resolving context for symbol: {}",
                query_name
            );
            let guard = swap_clone.load();

            // Reverse-resolve the physical raw path from the obfuscated path, or use directly if valid
            let raw_path = guard
                .obfuscated_to_real_path
                .get(&query_path)
                .map(|p| p.as_str())
                .unwrap_or(&query_path);

            // Verify resolved path resides within workspace boundary
            if crate::utils::security::validate_path(&workspace_root, raw_path).is_err() {
                return Err(AppError::Forbidden(
                    "Invalid path boundary: potential path traversal detected".to_string(),
                ));
            }

            let bpe_ref = bpe_arc.as_deref();
            let symbols = guard.resolve_context_cancellable(
                &query_name,
                raw_path,
                budget,
                bpe_ref,
                Some(cancel_worker.as_ref()),
            );

            // Calculate accumulated tokens
            let accumulated_tokens = symbols.iter().map(|s| s.tokens).sum();

            Ok::<_, AppError>((symbols, accumulated_tokens))
        });

        let (symbols, accumulated_tokens) = match timeout(Duration::from_secs(5), task_future).await
        {
            Ok(res) => res.map_err(|e| {
                AppError::InternalServerError(format!("Context resolution thread panicked: {}", e))
            })??,
            Err(_) => {
                cancel.store(true, Ordering::Relaxed);
                return Err(AppError::DomainError {
                    code: "BR_TIMEOUT".to_string(),
                    detail: "Context resolution computation timed out after 5 seconds".to_string(),
                    help_link: Some("https://tadpole.os/errors/br-timeout".to_string()),
                });
            }
        };

        Ok(ResolveResponse {
            symbols,
            budget,
            accumulated_tokens,
            truncation_estimate,
        })
    }

    #[tracing::instrument(skip(self), fields(user_id, request_id))]
    pub async fn get_impacted_tests(
        &self,
        name: &str,
        path: &str,
    ) -> Result<Vec<String>, AppError> {
        let graph_swap = self.state.resources.get_symbol_graph().await?;
        let snapshot = graph_swap.load_full();
        let (affected, truncated) = self
            .blast_radius_on_snapshot(
                Arc::clone(&snapshot),
                name,
                path,
                Some(crate::intelligence::graph::constants::MAX_NODES),
            )
            .await?;
        if truncated {
            return Err(AppError::DomainError {
                code: "BR_TRUNCATED".to_string(),
                detail: "Impacted-test analysis exceeded traversal bounds; run the full test suite"
                    .to_string(),
                help_link: None,
            });
        }
        let mut tests = std::collections::BTreeSet::new();

        for node in affected {
            let resolved_path = snapshot.resolve_path(&node.path);
            let p = resolved_path.to_lowercase();
            let n = node.name.to_lowercase();
            let k = node.kind.to_lowercase();

            let path_obj = std::path::Path::new(&p);
            let file_name = path_obj.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let is_in_test_dir = p.starts_with("tests/")
                || p.contains("/tests/")
                || p.starts_with("test/")
                || p.contains("/test/");
            let is_test_file = file_name.ends_with(".test.ts")
                || file_name.ends_with(".test.tsx")
                || file_name.ends_with(".test.js")
                || file_name.ends_with(".test.jsx")
                || file_name.ends_with(".spec.ts")
                || file_name.ends_with(".spec.tsx")
                || file_name.ends_with(".spec.js")
                || file_name.ends_with("_test.rs")
                || file_name.ends_with("_tests.rs")
                || file_name.ends_with("_test.py")
                || file_name.starts_with("test_")
                || file_name.starts_with("tests_");
            let is_test_symbol = n.starts_with("test_") || n.ends_with("_test") || k == "test";

            let is_test = is_in_test_dir || is_test_file || is_test_symbol;

            if is_test {
                tests.insert(resolved_path);
            }
        }

        Ok(tests.into_iter().collect())
    }
}



// Metadata: [service]
