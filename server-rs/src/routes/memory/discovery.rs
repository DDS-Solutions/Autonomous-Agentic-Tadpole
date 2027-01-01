//! @docs ARCHITECTURE:Networking
//!
//! ### AI Assist Note
//! **Memory Workspace Discovery & LanceDB Escaping**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `memory_discovery`.
//! - **Telemetry Link**: Search `[memory_discovery]` in tracing logs.

#[cfg(any(feature = "vector-memory", test))]
use crate::error::AppError;

/// Escapes single quotes for safe embedding in LanceDB/DataFusion string literals.
#[cfg(any(feature = "vector-memory", test))]
pub(super) fn escape_lancedb_string_literal(value: &str) -> String {
    value.replace('\'', "''")
}

/// Resolves the canonical workspaces root from app state.
#[cfg(any(feature = "vector-memory", test))]
pub(super) fn workspaces_root(base_dir: &std::path::Path) -> Result<std::path::PathBuf, AppError> {
    crate::utils::security::validate_path(base_dir, "data/workspaces").map(|sp| sp.to_path_buf())
}

/// Robustly resolves the path to an agent's memory store by scanning workspaces.
#[cfg(feature = "vector-memory")]
pub(super) async fn resolve_agent_memory_path(base_dir: &std::path::Path, agent_id: &str) -> Option<std::path::PathBuf> {
    let _safe_agent_id = crate::utils::security::sanitize_id(agent_id);
    let workspaces_dir = workspaces_root(base_dir).ok()?;

    if !tokio::fs::try_exists(&workspaces_dir).await.unwrap_or(false) {
        return None;
    }

    // Single-pass resolution using recursive searching or shallow walking
    if let Ok(mut entries) = tokio::fs::read_dir(&workspaces_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                let agents_base = entry_path.join("agents");
                if let Ok(valid_agent_dir) = crate::utils::security::validate_path(&agents_base, &_safe_agent_id) {
                    let potential_path = valid_agent_dir.join("memory.lance");
                    if tokio::fs::try_exists(&potential_path).await.unwrap_or(false) {
                        return Some(potential_path);
                    }
                }
            }
        }
    }
    None
}

/// Lists all valid agent memory paths across all clusters and workspaces.
#[cfg(feature = "vector-memory")]
pub(super) async fn list_all_memory_paths(base_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    let workspaces_dir = match workspaces_root(base_dir) {
        Ok(d) => d,
        Err(_) => return paths,
    };

    if !tokio::fs::try_exists(&workspaces_dir).await.unwrap_or(false) {
        return paths;
    }

    if let Ok(mut workspace_entries) = tokio::fs::read_dir(&workspaces_dir).await {
        while let Ok(Some(workspace)) = workspace_entries.next_entry().await {
            let agents_dir = workspace.path().join("agents");
            if tokio::fs::try_exists(&agents_dir).await.unwrap_or(false) {
                if let Ok(mut agent_entries) = tokio::fs::read_dir(&agents_dir).await {
                    while let Ok(Some(agent)) = agent_entries.next_entry().await {
                        let db_path = agent.path().join("memory.lance");
                        if tokio::fs::try_exists(&db_path).await.unwrap_or(false) {
                            paths.push(db_path);
                        }
                    }
                }
            }
        }
    }
    paths
}

// Metadata: [memory_discovery]
