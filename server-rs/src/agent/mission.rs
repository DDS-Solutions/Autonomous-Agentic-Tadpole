//! @docs ARCHITECTURE:Persistence
//!
//! ### AI Assist Note
//! **Mission Orchestrator**: Manages the lifecycle and financial tracking of
//! autonomous missions. Enforces **Synchronous Ledgers** (SEC-02) by
//! accumulating neural costs per turn. Orchestrates the **Swarm Knowledge Graph**
//! (Phase 1) by bridging relational SQLite data into a graph format for
//! dynamic visualization. Features **Large Payload Pruning** (SEC-03) to
//! prevent database bloat from excessive LLM output.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[mission]` in tracing logs.
//! - **Failure Path**: SQLite connection pool exhaustion during high-concurrency
//!   logging, invalid status transitions (e.g., Pending -> Completed without Active),
//!   or budget breach detection triggers during turn resolution.
//! - **Trace Scope**: `server-rs::agent::mission`

use crate::agent::types::{GraphEdge, GraphNode, Mission, MissionLog, MissionStatus, SwarmGraph};
use crate::error::AppError;

use chrono::Utc;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

/// ### 🔗 Orchestration: Mission Initialization
/// Creates a new mission in the database and initializes its financial tracking.
/// 
/// This is the entry point for autonomous execution. It registers a unique 
/// mission ID and sets the initial budget cap to prevent unbounded cost 
/// escalation during swarm recruitment.
pub async fn create_mission(
    pool: &SqlitePool,
    agent_id: &str,
    title: &str,
    budget_usd: f64,
) -> Result<Mission, AppError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let mission = create_mission_in_tx(&mut tx, agent_id, title, budget_usd).await?;
    tx.commit().await?;
    Ok(mission)
}

pub(crate) async fn create_mission_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    agent_id: &str,
    title: &str,
    budget_usd: f64,
) -> Result<Mission, AppError> {
    if !budget_usd.is_finite() || budget_usd <= 0.0 {
        return Err(AppError::BadRequest(
            "Mission budget must be strictly positive and finite".to_string(),
        ));
    }

    let mission_id = Uuid::new_v4().to_string();
    let now = Utc::now();

    let mission = Mission {
        id: mission_id,
        agent_id: agent_id.to_string(),
        title: title.to_string(),
        status: MissionStatus::Pending,
        created_at: now,
        updated_at: now,
        budget_usd,
        cost_usd: 0.0,
        is_degraded: None,
        is_pinned: false,
        active_node_id: None,
    };

    // ### 🛡️ Sector Defense: Identity Validation
    // Does the agent exist in the physical registry? 
    // This prevents "Ghost Missions" where an unconfigured agent ID 
    // attempts to consume infrastructure budget.
    let count: i64 =
        sqlx::query_scalar::<sqlx::Sqlite, i64>("SELECT COUNT(*) FROM agents WHERE id = ?")
            .bind(agent_id)
            .fetch_one(&mut **tx)
            .await?;

    if count == 0 {
        return Err(AppError::NotFound(format!(
            "Agent ID '{}' not found in database",
            agent_id
        )));
    }

    sqlx::query::<sqlx::Sqlite>(
        "INSERT INTO mission_history (id, agent_id, title, status, budget_usd, cost_usd, created_at, updated_at, is_degraded, is_pinned)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")
    .bind(&mission.id)
    .bind(&mission.agent_id)
    .bind(&mission.title)
    .bind("pending")
    .bind(mission.budget_usd)
    .bind(mission.cost_usd)
    .bind(mission.created_at)
    .bind(mission.updated_at)
    .bind(mission.is_degraded)
    .bind(mission.is_pinned)
    .execute(&mut **tx)
    .await?;

    Ok(mission)
}

/// Updates mission status and increments its cumulative cost.
///
/// This function is called after every agent turn to ensure the financial ledger
/// and mission lifecycle state remain synchronous with reality.
pub async fn update_mission(
    pool: &SqlitePool,
    mission_id: &str,
    status: MissionStatus,
    cost_usd: f64,
) -> Result<(), AppError> {
    // 🛡️ [H1 Validation]: Finite and non-negative cost enforcement
    if !cost_usd.is_finite() || cost_usd < 0.0 {
        return Err(AppError::BadRequest(
            "Mission cost increment must be finite and non-negative".to_string(),
        ));
    }

    // Status transition validation & existence check (H1)
    let existing = get_mission_by_id(pool, mission_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Mission '{}' not found in mission history", mission_id)))?;

    match (&existing.status, &status) {
        (MissionStatus::Completed, new_st) if *new_st != MissionStatus::Completed => {
            return Err(AppError::BadRequest(
                "Invalid state transition: Completed mission cannot transition back to an active state".to_string(),
            ));
        }
        (MissionStatus::Dropped, new_st) if *new_st != MissionStatus::Dropped && *new_st != MissionStatus::Pending => {
            return Err(AppError::BadRequest(
                "Invalid state transition: Dropped mission can only transition to Pending for restart".to_string(),
            ));
        }
        (MissionStatus::Failed, new_st) if *new_st != MissionStatus::Failed && *new_st != MissionStatus::Pending => {
            return Err(AppError::BadRequest(
                "Invalid state transition: Failed mission can only transition to Pending for restart".to_string(),
            ));
        }
        _ => {}
    }

    let status_str = status_to_str(&status);
    let now = Utc::now();

    let res = sqlx::query::<sqlx::Sqlite>(
        "UPDATE mission_history SET status = ?1, cost_usd = cost_usd + ?2, updated_at = ?3 WHERE id = ?4")
    .bind(status_str)
    .bind(cost_usd)
    .bind(now)
    .bind(mission_id)
    .execute(pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Mission '{}' not found in mission history",
            mission_id
        )));
    }

    Ok(())
}

/// Convenience helper that updates a mission's lifecycle status without incrementing cost.
pub async fn update_mission_status(
    pool: &SqlitePool,
    mission_id: &str,
    status: MissionStatus,
) -> Result<(), AppError> {
    update_mission(pool, mission_id, status, 0.0).await
}

/// Sweeps any abandoned missions that were left in `active` state due to a crash or unexpected shutdown,
/// reconciling missions with checkpoints to `suspended` (for resumption) and checkpointless missions to `failed`.
pub async fn sweep_interrupted_missions(pool: &SqlitePool) -> Result<u64, AppError> {
    let now = Utc::now();

    // 1. Reconcile active missions with checkpoints to 'suspended' for safe resumption
    let suspended_res = sqlx::query::<sqlx::Sqlite>(
        "UPDATE mission_history SET status = 'suspended', updated_at = ?1 
         WHERE status = 'active' AND id IN (SELECT DISTINCT mission_id FROM mission_checkpoints)",
    )
    .bind(now)
    .execute(pool)
    .await?;

    let suspended_count = suspended_res.rows_affected();
    if suspended_count > 0 {
        tracing::info!(
            "🌱 [Recovery] Safely suspended {} interrupted mission(s) with durable checkpoints for resumption.",
            suspended_count
        );
    }

    // 2. Reconcile remaining checkpointless active missions to 'failed'
    let failed_res = sqlx::query::<sqlx::Sqlite>(
        "UPDATE mission_history SET status = 'failed', updated_at = ?1 WHERE status = 'active'",
    )
    .bind(now)
    .execute(pool)
    .await?;

    let failed_count = failed_res.rows_affected();
    if failed_count > 0 {
        tracing::warn!(
            "🧹 [Recovery] Reconciled {} uncheckpointed abandoned mission(s) from 'active' to 'failed'.",
            failed_count
        );
    }

    let agent_res = sqlx::query::<sqlx::Sqlite>(
        "UPDATE agents SET status = 'idle', active_mission = NULL, current_task = NULL WHERE status IN ('busy', 'working') OR active_mission IS NOT NULL",
    )
    .execute(pool)
    .await?;
    if agent_res.rows_affected() > 0 {
        tracing::info!(
            "🧹 [Recovery] Reconciled {} orphaned agent status(es) from 'busy'/'working' to 'idle'.",
            agent_res.rows_affected()
        );
    }

    Ok(suspended_count + failed_count)
}

/// Persists a durable delta checkpoint at the end of a reasoning turn.
pub async fn save_mission_checkpoint(
    pool: &SqlitePool,
    mission_id: &str,
    turn_index: i64,
    state_blob: &str,
    active_node_id: Option<&str>,
) -> Result<(), AppError> {
    let id = Uuid::new_v4().to_string();
    sqlx::query::<sqlx::Sqlite>(
        "INSERT INTO mission_checkpoints (id, mission_id, turn_index, state_blob, active_node_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(id)
    .bind(mission_id)
    .bind(turn_index)
    .bind(state_blob)
    .bind(active_node_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Loads the latest durable checkpoint for a mission, if one exists.
pub async fn load_latest_mission_checkpoint(
    pool: &SqlitePool,
    mission_id: &str,
) -> Result<Option<(i64, String, Option<String>)>, AppError> {
    let row = sqlx::query::<sqlx::Sqlite>(
        "SELECT turn_index, state_blob, active_node_id FROM mission_checkpoints
         WHERE mission_id = ?1 ORDER BY turn_index DESC LIMIT 1",
    )
    .bind(mission_id)
    .fetch_optional(pool)
    .await?;

    if let Some(r) = row {
        let turn_index: i64 = r.try_get("turn_index")?;
        let state_blob: String = r.try_get("state_blob")?;
        let active_node_id: Option<String> = r.try_get("active_node_id")?;
        Ok(Some((turn_index, state_blob, active_node_id)))
    } else {
        Ok(None)
    }
}

/// Saves a tool execution result to the idempotency cache.
pub async fn save_tool_result(
    pool: &SqlitePool,
    call_id: &str,
    mission_id: &str,
    turn_index: i64,
    tool_name: &str,
    args_hash: &str,
    result_text: &str,
) -> Result<(), AppError> {
    sqlx::query::<sqlx::Sqlite>(
        "INSERT OR REPLACE INTO tool_results (call_id, mission_id, turn_index, tool_name, args_hash, result_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )
    .bind(call_id)
    .bind(mission_id)
    .bind(turn_index)
    .bind(tool_name)
    .bind(args_hash)
    .bind(result_text)
    .execute(pool)
    .await?;

    Ok(())
}

/// Looks up a cached tool result for idempotency and replay safety.
pub async fn get_tool_result(
    pool: &SqlitePool,
    mission_id: &str,
    tool_name: &str,
    args_hash: &str,
) -> Result<Option<String>, AppError> {
    let row = sqlx::query::<sqlx::Sqlite>(
        "SELECT result_text FROM tool_results
         WHERE mission_id = ?1 AND tool_name = ?2 AND args_hash = ?3",
    )
    .bind(mission_id)
    .bind(tool_name)
    .bind(args_hash)
    .fetch_optional(pool)
    .await?;

    if let Some(r) = row {
        let res: String = r.try_get("result_text")?;
        Ok(Some(res))
    } else {
        Ok(None)
    }
}

/// ### 📡 Telemetry: Structural Mission Logging
/// Atomically records a discrete step in the mission execution graph.
/// 
/// ### 🧬 Logic: Payload Pruning (SEC-03)
/// Swarm reasoning often generates multi-megabyte trace logs. To prevent 
/// database saturation and OOM events during UI rehydration, we prune 
/// `text` fields to a strict 2KB limit before persistence. 
/// Computes SHA-256 Merkle chain hash for a discrete mission log step.
/// Hash format: SHA256(prev_hash + mission_id + agent_id + source + pruned_text + timestamp_iso)
pub fn compute_log_hash(
    prev_hash: Option<&str>,
    mission_id: &str,
    agent_id: &str,
    source: &str,
    text: &str,
    timestamp_iso: &str,
) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    if let Some(ph) = prev_hash {
        hasher.update(ph.as_bytes());
    }
    hasher.update(mission_id.as_bytes());
    hasher.update(agent_id.as_bytes());
    hasher.update(source.as_bytes());
    hasher.update(text.as_bytes());
    hasher.update(timestamp_iso.as_bytes());
    hex::encode(hasher.finalize())
}

pub async fn log_step(
    pool: &SqlitePool,
    mission_id: &str,
    agent_id: &str,
    source: &str,
    text: &str,
    severity: &str,
    metadata: Option<serde_json::Value>,
) -> Result<MissionLog, AppError> {
    let log_id = Uuid::new_v4().to_string();
    let now = Utc::now();

    // SEC-03: Prune large payloads before persistence
    let sanitized_metadata = metadata.map(crate::utils::serialization::sanitize_json);
    let mut text_val = serde_json::Value::String(text.to_string());
    crate::utils::serialization::prune_large_strings(&mut text_val, 2048);
    let pruned_text = text_val.as_str().unwrap_or("").to_string();

    let metadata_json = sanitized_metadata
        .as_ref()
        .map(|m| serde_json::to_string(m).unwrap_or_default());

    let now_iso = now.to_rfc3339();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let prev_hash: Option<String> = sqlx::query_scalar::<sqlx::Sqlite, Option<String>>(
        "SELECT hash FROM mission_logs WHERE mission_id = ?1 ORDER BY rowid DESC LIMIT 1",
    )
    .bind(mission_id)
    .fetch_optional(&mut *tx)
    .await?
    .flatten();

    let hash = compute_log_hash(
        prev_hash.as_deref().filter(|s| !s.is_empty()),
        mission_id,
        agent_id,
        source,
        &pruned_text,
        &now_iso,
    );

    sqlx::query::<sqlx::Sqlite>(
        "INSERT INTO mission_logs (id, mission_id, agent_id, source, text, severity, timestamp, metadata, hash, prev_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")
    .bind(&log_id)
    .bind(mission_id)
    .bind(agent_id)
    .bind(source)
    .bind(&pruned_text)
    .bind(severity)
    .bind(&now_iso)
    .bind(metadata_json)
    .bind(&hash)
    .bind(&prev_hash)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(MissionLog {
        id: log_id,
        mission_id: mission_id.to_string(),
        agent_id: agent_id.to_string(),
        source: source.to_string(),
        text: pruned_text,
        severity: severity.to_string(),
        timestamp: now,
        metadata: sanitized_metadata,
        hash: Some(hash),
        prev_hash,
    })
}

#[allow(dead_code)]
pub async fn get_last_active_mission(pool: &SqlitePool, agent_id: &str) -> Result<Option<Mission>, AppError> {
    let mission = sqlx::query_as::<sqlx::Sqlite, Mission>(
        "SELECT id, agent_id, title, status, created_at, updated_at, budget_usd, cost_usd, is_degraded, is_pinned, active_node_id FROM mission_history WHERE agent_id = ?1 AND status IN ('pending', 'active') ORDER BY created_at DESC LIMIT 1")
    .bind(agent_id)
    .fetch_optional(pool)
    .await?;

    Ok(mission)
}

/// Shares a finding to the swarm context bus.
pub async fn share_finding(
    pool: &SqlitePool,
    mission_id: &str,
    agent_id: &str,
    topic: &str,
    finding: &str,
) -> Result<(), AppError> {
    let id = Uuid::new_v4().to_string();

    // SEC-03: Prune large findings
    let mut finding_val = serde_json::Value::String(finding.to_string());
    crate::utils::serialization::prune_large_strings(&mut finding_val, 2048);
    let pruned_finding = finding_val.as_str().unwrap_or("").to_string();

    sqlx::query::<sqlx::Sqlite>(
        "INSERT INTO swarm_context (id, mission_id, agent_id, topic, finding) VALUES (?1, ?2, ?3, ?4, ?5)")
    .bind(id)
    .bind(mission_id)
    .bind(agent_id)
    .bind(topic)
    .bind(pruned_finding)
    .execute(pool)
    .await?;
    Ok(())
}

/// ### 🧠 Cognitive Context: Memory Palace Resolution
/// Retrieves all findings for a mission to provide semantic context to a 
/// reasoning agent. 
/// 
/// Uses the "Memory Palace" paradigm where findings are grouped by `topic` 
/// (Room) to allow the agent to spatially navigate historical mission data 
/// during multi-turn intelligence cycles.
pub async fn get_mission_context(pool: &SqlitePool, mission_id: &str) -> Result<String, AppError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as::<sqlx::Sqlite, (String, String, String)>(
        "SELECT agent_id, topic, finding FROM swarm_context WHERE mission_id = ?1 ORDER BY topic ASC, timestamp ASC")
    .bind(mission_id)
    .fetch_all(pool)
    .await?;

    let mut context = String::new();
    let mut current_room = String::new();

    for row in rows {
        let (agent_id, topic, finding) = row;

        // SEC: Sanitize findings before LLM injection to prevent second-order prompt injection
        if let crate::agent::sanitizer::SanitizationResult::Alert(msg) =
            crate::agent::sanitizer::Sanitizer::scan(&finding)
        {
            tracing::warn!(
                "🛡️ [Mission] Blocked injected finding from agent '{}' in topic '{}': {}",
                agent_id,
                topic,
                msg
            );
            continue; // Skip the tainted finding
        }

        // Memory Palace: Spatial transition between Rooms
        if topic != current_room {
            current_room = topic.clone();
            context.push_str(&format!("\n--- [ROOM: {}] ---\n", current_room));
        }

        context.push_str(&format!("[{}] >> {}\n", agent_id, finding));
    }

    if context.is_empty() {
        Ok("No spatial findings recorded in this mission's Memory Palace.".to_string())
    } else {
        Ok(context)
    }
}

/// Retrieves a mission by its ID.
pub async fn get_mission_by_id(pool: &SqlitePool, mission_id: &str) -> Result<Option<Mission>, AppError> {
    let mission =
        sqlx::query_as::<sqlx::Sqlite, Mission>("SELECT id, agent_id, title, status, created_at, updated_at, budget_usd, cost_usd, is_degraded, is_pinned, active_node_id FROM mission_history WHERE id = ?1")
            .bind(mission_id)
            .fetch_optional(pool)
            .await?;

    Ok(mission)
}

/// Retrieves recent missions for financial auditing.
pub async fn get_recent_missions(pool: &SqlitePool, limit: i64) -> Result<Vec<Mission>, AppError> {
    let missions = sqlx::query_as::<sqlx::Sqlite, Mission>(
        "SELECT id, agent_id, title, status, created_at, updated_at, budget_usd, cost_usd, is_degraded, is_pinned, active_node_id FROM mission_history ORDER BY updated_at DESC LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(missions)
}

/// Retrieves all logs for a given mission.
pub async fn get_mission_logs(pool: &SqlitePool, mission_id: &str) -> Result<Vec<MissionLog>, AppError> {
    let rows =
        sqlx::query::<sqlx::Sqlite>("SELECT id, mission_id, agent_id, source, text, severity, timestamp, metadata, hash, prev_hash FROM mission_logs WHERE mission_id = ?1 ORDER BY timestamp ASC")
            .bind(mission_id)
            .fetch_all(pool)
            .await?;

    let mut logs = Vec::new();
    for row in rows {
        let metadata_str: Option<String> = row.get("metadata");
        let metadata = metadata_str.and_then(|s| serde_json::from_str(&s).ok());

        logs.push(MissionLog {
            id: row.get("id"),
            mission_id: row.get("mission_id"),
            agent_id: row.get("agent_id"),
            source: row.get("source"),
            text: row.get("text"),
            severity: row.get("severity"),
            timestamp: row.get("timestamp"),
            metadata,
            hash: row.try_get("hash").ok().flatten(),
            prev_hash: row.try_get("prev_hash").ok().flatten(),
        });
    }
    Ok(logs)
}

/// Retrieves the most recent logs for a mission (ascending order).
pub async fn get_recent_mission_logs(
    pool: &SqlitePool,
    mission_id: &str,
    limit: i64,
) -> Result<Vec<MissionLog>, AppError> {
    let rows = sqlx::query::<sqlx::Sqlite>(
        "SELECT id, mission_id, agent_id, source, text, severity, timestamp, metadata, hash, prev_hash
         FROM mission_logs
         WHERE mission_id = ?1
         ORDER BY timestamp DESC
         LIMIT ?2",
    )
    .bind(mission_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let mut logs = Vec::new();
    for row in rows {
        let metadata_str: Option<String> = row.get("metadata");
        let metadata = metadata_str.and_then(|s| serde_json::from_str(&s).ok());

        logs.push(MissionLog {
            id: row.get("id"),
            mission_id: row.get("mission_id"),
            agent_id: row.get("agent_id"),
            source: row.get("source"),
            text: row.get("text"),
            severity: row.get("severity"),
            timestamp: row.get("timestamp"),
            metadata,
            hash: row.try_get("hash").ok().flatten(),
            prev_hash: row.try_get("prev_hash").ok().flatten(),
        });
    }

    logs.reverse();
    Ok(logs)
}

// ─────────────────────────────────────────────────────────
//  HELPERS
// ─────────────────────────────────────────────────────────

fn status_to_str(status: &MissionStatus) -> &'static str {
    match status {
        MissionStatus::Pending => "pending",
        MissionStatus::Active => "active",
        MissionStatus::Completed => "completed",
        MissionStatus::Failed => "failed",
        MissionStatus::Paused => "paused",
        MissionStatus::Suspended => "suspended",
        MissionStatus::Dropped => "dropped",
    }
}

// Relationship logic removed for zero-warning cleanup.

/// ### 📡 Telemetry: Structural Mission Graph (get_swarm_graph)
/// Retrieves the complete swarm knowledge graph for visualization.
/// Bridges the real-time in-memory `RegistryHub` and relational SQLite 
/// mission data into a unified graph format for the React UI.
/// 
/// ### 🧬 Logic: Registry-First Synthesis
/// To ensure 100% UI stability under load, this handler prioritizes 
/// the in-memory registry for agent statuses and active mission links. 
/// This prevents "UI Blackouts" when the database is locked during 
/// high-concurrency swarm recruitment.
pub async fn get_swarm_graph(state: &crate::state::AppState) -> Result<SwarmGraph, AppError> {
    let pool = &state.resources.pool;
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut active_missions_in_registry = std::collections::HashSet::new();

    // 1. Fetch Agents from Registry (Memory-First for speed and concurrency)
    for entry in state.registry.agents.iter() {
        let agent = entry.value();
        
        nodes.push(GraphNode {
            id: agent.identity.id.clone(),
            label: agent.identity.name.clone(),
            r#type: "agent".to_string(),
            status: agent.health.status.clone(),
            metadata: serde_json::to_value(&agent.metadata).unwrap_or(serde_json::json!({})),
        });

        // 2. Derive Edges & Synthesize Mission Nodes from Active Mission links in the Registry
        if let Some(mission) = &agent.state.active_mission {
            if let Some(mid) = mission.get("id").and_then(|v| v.as_str()) {
                let mid_str = mid.to_string();
                if active_missions_in_registry.insert(mid_str.clone()) {
                    let mission_title = mission
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Active Mission");
                    nodes.push(GraphNode {
                        id: mid_str.clone(),
                        label: mission_title.to_string(),
                        r#type: "mission".to_string(),
                        status: "active".to_string(),
                        metadata: serde_json::to_value(mission).unwrap_or(serde_json::json!({})),
                    });
                }
                edges.push(GraphEdge {
                    id: format!("link-{}-{}", agent.identity.id, mid_str),
                    source: agent.identity.id.clone(),
                    target: mid_str,
                    label: "executing".to_string(),
                    metadata: serde_json::json!({}),
                });
            }
        }
    }

    // 3. Fetch Mission Details from DB (Fallback for static info)
    // We only fetch active/pending missions to keep the graph manageable.
    let mission_rows = sqlx::query(
        "SELECT id, title, status FROM mission_history WHERE status IN ('pending', 'active')",
    )
    .fetch_all(pool)
    .await?;

    for row in mission_rows {
        let mid: String = row.get("id");
        let title: String = row.get("title");
        let status: String = row.get("status");

        if active_missions_in_registry.contains(&mid) {
            // Authoritatively update title/status from database record
            if let Some(existing_node) = nodes.iter_mut().find(|n| n.id == mid) {
                existing_node.label = title;
                existing_node.status = status;
            }
        } else {
            nodes.push(GraphNode {
                id: mid,
                label: title,
                r#type: "mission".to_string(),
                status,
                metadata: serde_json::json!({}),
            });
        }
    }

    // 4. Fetch Explicit Relationships (Directives) from DB
    // This maps inter-agent delegation (who spawned whom or who issued a directive).
    // SEC: Only emit edges where both source and target agents exist in the node set
    // to prevent dangling edge references in downstream force simulations.
    let available_node_ids: std::collections::HashSet<String> = nodes.iter().map(|n| n.id.clone()).collect();

    let dir_rows = sqlx::query(
        "SELECT id, source_agent_id, target_agent_id, instruction, status FROM agent_directives LIMIT 500",
    )
    .fetch_all(pool)
    .await?;

    for row in dir_rows {
        let mid: String = row.get("id");
        let src: String = row.get("source_agent_id");
        let tgt: String = row.get("target_agent_id");
        let inst: String = row.get("instruction");
        let stat: String = row.get("status");

        if available_node_ids.contains(&src) && available_node_ids.contains(&tgt) {
            edges.push(GraphEdge {
                id: mid,
                source: src,
                target: tgt,
                label: format!("directive ({})", stat),
                metadata: serde_json::json!({
                    "instruction": inst
                }),
            });
        }
    }

    Ok(SwarmGraph { nodes, edges })
}

#[cfg(test)]
mod tests;





// Metadata: [mission]
