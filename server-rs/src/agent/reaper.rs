//! @docs ARCHITECTURE:Agent
//!
//! ### AI Assist Note
//! **Swarm Reaper (Data Lifecycle & Idle Actor Hibernation)**: Orchestrates the
//! permanent deletion of mission-specific data to prevent disk saturation and
//! database bloat. Enforces the **48-Hour Retention Policy**: missions older than
//! 48 hours that are not marked as `is_pinned` are purged. Cleans up **Relational
//! Records** (Mission Logs, Context, Relationships) and the **Physical
//! Workspace** on disk (REAP-01).
//! Incorporates **Idle Actor Hibernation** (Infinity pattern): sweeps and transitions
//! inactive idle agents into suspended states to reclaim system resources.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[reaper]` in tracing logs.
//! - **Failure Path**: Filesystem permission errors during workspace purge,
//!   database locks during batch deletion, or incomplete cleanup (orphaned logs).
//! - **Trace Scope**: `server-rs::agent::reaper`

use crate::state::AppState;
use crate::error::AppError;
use chrono::{Duration, Utc};
use std::sync::Arc;
use tokio::time::{sleep, Duration as TokioDuration};

pub struct SwarmReaper;

impl SwarmReaper {
    /// Starts the Swarm Reaper background loop.
    pub async fn start(state: Arc<AppState>) {
        tracing::info!("♻️ [Reaper] Swarm Reaper background service launched (Interval: 1h).");
        
        loop {
            // Wait for the next sweep interval
            sleep(TokioDuration::from_secs(3600)).await;

            if let Err(e) = Self::sweep(&state).await {
                tracing::error!("🚨 [Reaper] Batch sweep failed: {:?}", e);
            }
        }
    }

    /// Performs a single cleanup sweep of the entire system.
    pub async fn sweep(state: &Arc<AppState>) -> Result<(), AppError> {
        let pool = &state.resources.pool;
        let threshold = Utc::now() - Duration::hours(48);
        tracing::info!("🧹 [Reaper] Starting sweep for missions older than {}", threshold);

        // 0a. Sliding-Window Checkpoint Pruning: Retain only the latest 3 turn checkpoints for terminal missions
        let prune_res = sqlx::query(
            "DELETE FROM mission_checkpoints 
             WHERE mission_id IN (SELECT id FROM mission_history WHERE status IN ('completed', 'failed', 'cancelled', 'dropped'))
               AND rowid NOT IN (
                   SELECT rowid FROM (
                       SELECT rowid, ROW_NUMBER() OVER (PARTITION BY mission_id ORDER BY turn_index DESC) as rn
                       FROM mission_checkpoints
                   ) WHERE rn <= 3
               )"
        )
        .execute(pool)
        .await;
        if let Ok(result) = prune_res {
            let pruned_count = result.rows_affected();
            if pruned_count > 0 {
                tracing::info!("♻️ [Reaper] Pruned {} redundant mission checkpoints for terminal missions.", pruned_count);
            }
        }

        // 0b. Actor Idle Reaping & Hibernation Sweep (Infinity Pattern)
        // Transitions stale idle agents (>300s inactive) into suspended/hibernating state
        if let Err(e) = Self::reap_idle_agents(pool, 300).await {
            tracing::warn!("⚠️ [Reaper] Idle agent hibernation sweep encountered error: {:?}", e);
        }

        // 0c. Stale Worktree Proposal TTL Sweep (>24h open proposals, serialized with worktree_merge_lock)
        {
            let _merge_guard = state.resources.worktree_merge_lock.lock().await;
            if let Ok(stale_wts) = sqlx::query_as::<_, (String, String, String)>(
                "SELECT id, branch_name, worktree_path FROM worktree_proposals \
                 WHERE status = 'open' AND created_at < datetime('now', '-24 hours')",
            )
            .fetch_all(pool)
            .await
            {
                for (proposal_id, branch_name, worktree_path) in stale_wts {
                    let res = sqlx::query(
                        "UPDATE worktree_proposals SET status = 'discarded', resolved_at = CURRENT_TIMESTAMP, resolved_by = 'reaper-ttl' WHERE id = ? AND status = 'open'",
                    )
                    .bind(&proposal_id)
                    .execute(pool)
                    .await;
                    if res.is_ok_and(|r| r.rows_affected() > 0) {
                        let repo_root = state.base_dir.clone();
                        let wt_path = std::path::PathBuf::from(worktree_path);
                        let git_bin = state.resources.git_path.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            crate::adapter::worktree::WorktreeSandbox::cleanup_paths(
                                &repo_root,
                                &wt_path,
                                &branch_name,
                                git_bin.as_deref(),
                            );
                        })
                        .await;
                    }
                }
            }

            // H-4: Sweep orphan `.tmp/worktrees/*` directories older than 24h without a DB row
            let orphan_dir = state.base_dir.join(".tmp").join("worktrees");
            if orphan_dir.exists() {
                let repo_root = state.base_dir.clone();
                let git_bin = state.resources.git_path.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let cutoff = std::time::SystemTime::now()
                        .checked_sub(std::time::Duration::from_secs(24 * 3600));
                    if let (Ok(entries), Some(cutoff_time)) = (std::fs::read_dir(&orphan_dir), cutoff) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.is_dir() {
                                let is_stale = entry
                                    .metadata()
                                    .and_then(|m| m.modified())
                                    .is_ok_and(|mtime| mtime < cutoff_time);
                                if is_stale {
                                    let task_id = entry.file_name().to_string_lossy().to_string();
                                    let branch_name = format!("agent-worktree-{}", task_id);
                                    crate::adapter::worktree::WorktreeSandbox::cleanup_paths(
                                        &repo_root,
                                        &path,
                                        &branch_name,
                                        git_bin.as_deref(),
                                    );
                                }
                            }
                        }
                    }
                })
                .await;
            }
        }

        // 1. Identify candidate missions for reaping
        let missions: Vec<(String,)> = sqlx::query_as(
            "SELECT id FROM mission_history 
             WHERE updated_at < ? AND is_pinned = 0
               AND id NOT IN (
                   SELECT json_extract(active_mission, '$.id') 
                    FROM agents 
                    WHERE status IN ('busy', 'working') AND active_mission IS NOT NULL
                )"
        )
        .bind(threshold)
        .fetch_all(pool)
        .await
        .map_err(AppError::Sqlx)?;

        if missions.is_empty() {
            tracing::info!("🧹 [Reaper] Sweep complete. No stale missions found.");
            return Ok(());
        }

        let total_count = missions.len();
        tracing::info!("🧹 [Reaper] Found {} stale missions to harvest.", total_count);

        for (mission_id,) in missions {
            // Guard: Never harvest a mission whose agent is still actively running
            let is_agent_active = state.registry.agents.iter().any(|entry| {
                let is_current = entry
                    .state
                    .active_mission
                    .as_ref()
                    .and_then(|m| m.get("id"))
                    .and_then(|v| v.as_str())
                    == Some(&mission_id);
                is_current && (
                    entry.health.status == "busy" 
                    || entry.health.status == "working" 
                    || state.comms.active_runners.contains_key(&entry.identity.id)
                )
            });

            if is_agent_active {
                tracing::warn!("🛡️ [Reaper] Skipping harvest for mission {} — agent is currently active.", mission_id);
                continue;
            }

            tracing::debug!("🧹 [Reaper] Harvesting mission: {}", mission_id);

            // 2. Clear Database Records (Manual cascade since schema lacks FK CASCADE)
            // SEC: Order matters to maintain referential integrity during the sweep.
            let mut tx = pool.begin().await.map_err(AppError::Sqlx)?;

            sqlx::query("DELETE FROM mission_logs WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM swarm_context WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM oversight_log WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM agent_directives WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM peer_reviews WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM mission_nodes WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            let mission_worktrees: Vec<(String, String)> = sqlx::query_as(
                "SELECT worktree_path, branch_name FROM worktree_proposals WHERE mission_id = ?",
            )
            .bind(&mission_id)
            .fetch_all(&mut *tx)
            .await
            .unwrap_or_default();

            sqlx::query("DELETE FROM mission_checkpoints WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM file_revisions WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM worktree_proposals WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            sqlx::query("DELETE FROM oversight_escalations WHERE mission_id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;
            
            sqlx::query("DELETE FROM mission_history WHERE id = ?").bind(&mission_id).execute(&mut *tx).await.map_err(AppError::Sqlx)?;

            tx.commit().await.map_err(AppError::Sqlx)?;

            if !mission_worktrees.is_empty() {
                let repo_root = state.base_dir.clone();
                let git_bin = state.resources.git_path.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    for (wt_path_str, branch_name) in mission_worktrees {
                        crate::adapter::worktree::WorktreeSandbox::cleanup_paths(
                            &repo_root,
                            std::path::Path::new(&wt_path_str),
                            &branch_name,
                            git_bin.as_deref(),
                        );
                    }
                })
                .await;
            }

            // 4. Clear stale active_mission pointers from in-memory registry (II-04)
            // Prevents agents that remain live from holding a dangling DB reference.
            state.registry.agents.iter_mut().for_each(|mut entry| {
                let is_stale = entry
                    .state
                    .active_mission
                    .as_ref()
                    .and_then(|m| m.get("id"))
                    .and_then(|v| v.as_str())
                    == Some(&mission_id);
                if is_stale {
                    entry.state.active_mission = None;
                    tracing::debug!("🧹 [Reaper] Cleared stale active_mission for agent {}", entry.identity.id);
                }
            });

            // 5. Purge Physical Workspace
            // Logic: data/workspaces/{cluster}/missions/{mission_id}
            Self::purge_workspace_files(&mission_id).await;
        }

        tracing::info!("✅ [Reaper] Successfully harvested {} missions.", total_count);
        Ok(())
    }

    /// Reaps inactive idle swarm agents into a suspended/hibernating state,
    /// reclaiming in-memory resources and Tokio scheduler slots (Infinity pattern).
    pub async fn reap_idle_agents(pool: &sqlx::SqlitePool, idle_threshold_seconds: i64) -> Result<u64, AppError> {
        const REAP_IDLE_AGENTS_SQL: &str = "UPDATE agents
             SET status = 'suspended'
             WHERE status = 'idle'
               AND (tokens_used = 0 OR tokens_used IS NULL)
               AND id NOT IN ('1', '2', 'alpha', 'general')
               AND (updated_at IS NULL OR updated_at < datetime('now', '-' || ? || ' seconds'))";
        let mut tx = pool.begin().await.map_err(AppError::Sqlx)?;

        let res = sqlx::query(REAP_IDLE_AGENTS_SQL)
            .bind(idle_threshold_seconds)
            .execute(&mut *tx)
            .await
            .map_err(AppError::Sqlx)?;

        let suspended_count = res.rows_affected();
        tx.commit().await.map_err(AppError::Sqlx)?;

        if suspended_count > 0 {
            tracing::info!(
                "💤 [Reaper] Reaped and suspended {} idle swarm agents (inactivity > {}s).",
                suspended_count,
                idle_threshold_seconds
            );
        }

        Ok(suspended_count)
    }

    /// Purges all physical workspace files associated with a reaped mission.
    async fn purge_workspace_files(mission_id: &str) {
        let base_dir = std::path::Path::new("data/workspaces");
        if !base_dir.exists() {
            return;
        }

        // We iterate through all clusters to find the mission subdirectory.
        // Missions are organized as data/workspaces/{cluster_name}/missions/{mission_id}
        if let Ok(mut entries) = tokio::fs::read_dir(base_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let cluster_mission_path = entry.path().join("missions").join(mission_id);
                if cluster_mission_path.exists() && cluster_mission_path.is_dir() {
                    tracing::info!("📂 [Reaper] Purging physical workspace: {:?}", cluster_mission_path);
                    if let Err(e) = tokio::fs::remove_dir_all(&cluster_mission_path).await {
                        tracing::error!("🚨 [Reaper] Failed to purge workspace {:?}: {}", cluster_mission_path, e);
                    }
                }
            }
        }
    }
}

// Metadata: [reaper]
