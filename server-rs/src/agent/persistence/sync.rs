//! @docs ARCHITECTURE:State
//!
//! ### AI Assist Note
//! **Agent Skill Subscription & Sync Manifest Persistence**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `persistence_sync`.
//! - **Telemetry Link**: Search `[persistence_sync]` in tracing logs.

use crate::agent::types::EngineAgent;
use crate::error::AppError;
use sqlx::SqlitePool;

fn is_safe_builtin_skill(skill_id: &str) -> bool {
    matches!(
        skill_id,
        "read_file"
            | "read_codebase_file"
            | "list_files"
            | "list_dir"
            | "grep_search"
            | "get_current_time"
            | "calculate"
            | "share_finding"
            | "update_working_memory"
            | "get_file_contents"
            | "get_project_status"
            | "get_agent_metrics"
            | "get_current_mission_status"
            | "search_global_vault"
            | "list_skill_metadata"
            | "search_mission_knowledge"
            | "list_file_symbols"
            | "get_symbol_body"
    )
}

pub(super) async fn auto_subscribe_agent_skills(
    conn: &mut sqlx::SqliteConnection,
    agent: &EngineAgent,
) -> Result<(), AppError> {
    let now = chrono::Utc::now().timestamp();
    for skill_id in &agent.capabilities.skills {
        let sub_id = format!("sub-{}-{}", skill_id, agent.identity.id);
        use sha2::{Digest, Sha256};
        let is_builtin = crate::agent::runner::tools::registry::BUILTIN_TOOLS.contains(&skill_id.as_str());
        let mut hasher = Sha256::new();
        if is_builtin {
            hasher.update(b"builtin:");
            hasher.update(skill_id.as_bytes());
        } else {
            hasher.update(agent.identity.id.as_bytes());
            hasher.update(b":");
            hasher.update(skill_id.as_bytes());
        }
        let scope_hash = hex::encode(hasher.finalize());
        let is_safe = is_safe_builtin_skill(skill_id);
        let status = if is_safe { "approved" } else { "pending" };
        let notes = if is_safe {
            "Baseline safe system capability auto-approved"
        } else if is_builtin {
            "Built-in mutating/external capability awaiting operator approval"
        } else {
            "Awaiting operator approval"
        };

        sqlx::query(
            "INSERT OR IGNORE INTO skill_subscriptions
             (id, agent_id, skill_id, scope_hash, subscription_status, installed_at, last_updated_at, notes)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&sub_id)
        .bind(&agent.identity.id)
        .bind(skill_id)
        .bind(&scope_hash)
        .bind(status)
        .bind(now)
        .bind(now)
        .bind(notes)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Synchronizes an agent's connector configurations with the `sync_manifest` table.
/// 
/// This ensures that the background data ingestion workers know which URIs to watch
/// for a specific specialist agent. It handles both "Cleanup" (deleting removed URIs)
/// and "Discovery" (adding new URIs).
pub(super) async fn sync_manifests_for_agent(
    conn: &mut sqlx::SqliteConnection,
    agent: &EngineAgent,
) -> Result<(), AppError> {

    // 1. Delete manifests that are no longer in the agent config
    let current_uris: Vec<String> = agent
        .connector_configs
        .iter()
        .map(|c| c.uri.clone())
        .collect();

    sqlx::query("DELETE FROM sync_manifest WHERE agent_id = ? AND source_uri NOT IN (SELECT value FROM json_each(?))")
        .bind(&agent.identity.id)
        .bind(serde_json::to_string(&current_uris).map_err(|e| AppError::InternalServerError(e.to_string()))?)
        .execute(&mut *conn)
        .await?;

    // 2. Add new manifests
    for config in &agent.connector_configs {
        sqlx::query("INSERT OR IGNORE INTO sync_manifest (id, agent_id, source_type, source_uri, status) VALUES (?, ?, ?, ?, 'idle')")
            .bind(format!("{}-{}", agent.identity.id, config.uri))
            .bind(&agent.identity.id)
            .bind(&config.r#type)
            .bind(&config.uri)
            .execute(&mut *conn)
            .await?;
    }

    Ok(())
}

/// Loads all sync manifests from the database.
pub async fn load_sync_manifests(pool: &SqlitePool) -> Result<Vec<crate::agent::SyncManifest>, AppError> {
    let rows = sqlx::query_as::<_, crate::agent::SyncManifest>(
        "SELECT id, agent_id, source_type, source_uri, status, last_sync_at FROM sync_manifest"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Updates the status of a sync manifest.
pub async fn update_sync_status(pool: &SqlitePool, id: &str, status: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE sync_manifest SET status = ? WHERE id = ?")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Records a successful sync completion.
pub async fn complete_sync(
    pool: &SqlitePool,
    id: &str,
    last_sync: chrono::DateTime<chrono::Utc>,
) -> Result<(), AppError> {
    sqlx::query("UPDATE sync_manifest SET last_sync_at = ?, status = 'idle' WHERE id = ?")
        .bind(last_sync)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// Metadata: [persistence_sync]
