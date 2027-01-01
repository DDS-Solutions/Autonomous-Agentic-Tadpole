//! @docs ARCHITECTURE:Services:RAG
//!
//! ### AI Assist Note
//! **Reciprocal Rank Fusion (RRF) RAG Engine**: Unifies the Hybrid RAG Triad
//! (LanceDB Vector + BM25 Lexical + TrustGraph Entity/GraphRAG) into a single,
//! highly calibrated ranking. Eliminates prompt context dilution and boosts
//! search precision.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Score tie resolution, empty candidate lists, or identifier collisions.
//! - **Telemetry Link**: Search `[rag_fusion]` in tracing logs.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

type Bm25CacheEntry = (
    Instant,
    Arc<crate::services::bm25_memory::Bm25MemoryEngine>,
);

static BM25_ENGINE_CACHE: Lazy<RwLock<HashMap<PathBuf, Bm25CacheEntry>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

/// Returns a cached, base_dir-keyed zero-cloud BM25 memory engine over
/// `.agent/memory`, `directives`, `docs`, and `execution`.
pub async fn get_or_create_bm25_engine(
    base_dir: &Path,
) -> Arc<crate::services::bm25_memory::Bm25MemoryEngine> {
    const TTL: Duration = Duration::from_secs(60);
    const MAX_CACHE_ENTRIES: usize = 16;
    let key = base_dir.to_path_buf();

    {
        let read_guard = BM25_ENGINE_CACHE.read().await;
        if let Some((created_at, engine)) = read_guard.get(&key) {
            if created_at.elapsed() < TTL {
                return Arc::clone(engine);
            }
        }
    }

    let mut write_guard = BM25_ENGINE_CACHE.write().await;
    if let Some((created_at, engine)) = write_guard.get(&key) {
        if created_at.elapsed() < TTL {
            return Arc::clone(engine);
        }
    }

    if write_guard.len() >= MAX_CACHE_ENTRIES {
        write_guard.retain(|_, (created_at, _)| created_at.elapsed() < TTL);
        if write_guard.len() >= MAX_CACHE_ENTRIES {
            if let Some(oldest_key) = write_guard
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            {
                write_guard.remove(&oldest_key);
            }
        }
    }

    let root_dirs = vec![
        base_dir.join(".agent").join("memory"),
        base_dir.join("directives"),
        base_dir.join("docs"),
        base_dir.join("execution"),
    ];
    let engine = Arc::new(crate::services::bm25_memory::Bm25MemoryEngine::new(
        root_dirs,
    ));
    write_guard.insert(key, (Instant::now(), Arc::clone(&engine)));
    engine
}

/// Extracts up to 4 high-signal normalized search tokens for parameterized SQLite LIKE queries,
/// prioritizing code identifiers (`_`, `-`, digits) and longer domain terms over boilerplate verbs.
pub(crate) fn extract_search_tokens(query: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "the", "and", "for", "with", "that", "this", "from", "into", "what", "when", "where",
        "how", "why", "are", "was", "were", "have", "has", "had", "not", "but", "can", "will",
        "please", "review", "check", "update", "inspect", "audit", "help", "make", "need",
        "want", "about", "should", "would", "could", "using", "files", "file", "codebase",
        "code", "repo", "repository", "project", "system", "current", "existing", "all",
    ];
    let mut scored: Vec<(usize, usize, String)> = Vec::new();
    for (idx, raw) in query
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .enumerate()
    {
        let lower = raw.to_lowercase();
        if lower.len() < 3 || STOPWORDS.contains(&lower.as_str()) {
            continue;
        }
        if scored.iter().any(|(_, _, t)| t == &lower) {
            continue;
        }
        // Score identifier-like terms (`_`, `-`, CamelCase, digits) and longer domain nouns highest
        let has_ident_marker = raw.contains('_')
            || raw.contains('-')
            || raw.chars().any(|c| c.is_ascii_digit())
            || (raw.chars().any(|c| c.is_uppercase()) && raw.chars().any(|c| c.is_lowercase()));
        let priority = lower.len() + if has_ident_marker { 12 } else { 0 };
        scored.push((priority, idx, lower));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut tokens: Vec<String> = scored.into_iter().take(4).map(|(_, _, t)| t).collect();

    if tokens.is_empty() {
        let trimmed = query.trim().to_lowercase();
        if !trimmed.is_empty() {
            tokens.push(trimmed);
        }
    }
    tokens
}

fn escape_like_pattern(token: &str) -> String {
    let escaped = token
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{}%", escaped)
}

/// Executes zero-cloud Hybrid RAG retrieval for default local/sandbox builds by fusing:
/// 1. BM25 lexical search across `.agent/memory`, `directives`, `docs`, and `execution`
/// 2. TrustGraph SQLite `graph_entities` lookup
/// 3. Local SQLite institutional & mission memory (`knowledge_store_meta`, `fallback_memories`, `swarm_context`)
///
/// All SQL lookups use parameterized 4-slot LIKE filters (zero SQL interpolation).
pub async fn query_hybrid_local_memory(
    pool: &SqlitePool,
    base_dir: &Path,
    query: &str,
    mission_id: Option<&str>,
    top_k: usize,
) -> Vec<FusedSearchResult> {
    let trimmed = query.trim();
    if trimmed.is_empty() || top_k == 0 {
        return Vec::new();
    }

    let top_k = top_k.clamp(1, 100);
    let candidate_limit = (top_k * 2) as i64;
    let tokens = extract_search_tokens(trimmed);
    if tokens.is_empty() {
        return Vec::new();
    }

    let p1 = tokens.first().map(|t| escape_like_pattern(t));
    let p2 = tokens.get(1).map(|t| escape_like_pattern(t));
    let p3 = tokens.get(2).map(|t| escape_like_pattern(t));
    let p4 = tokens.get(3).map(|t| escape_like_pattern(t));

    // 1. BM25 Lexical Retrieval (offloaded via spawn_blocking to avoid blocking Tokio workers)
    let bm25_engine = get_or_create_bm25_engine(base_dir).await;
    let query_owned = trimmed.to_string();
    let bm25_limit = top_k * 2;
    let bm25_hits = tokio::task::spawn_blocking(move || bm25_engine.search(&query_owned, bm25_limit))
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("⚠️ [rag_fusion] BM25 search worker panicked: {}", e);
            Vec::new()
        });
    let bm25_candidates: Vec<RagCandidate> = bm25_hits
        .into_iter()
        .map(|hit| RagCandidate {
            id: hit.file_path,
            title: hit.title,
            content: hit.snippet,
            relative_path: Some(hit.relative_path),
            source: "bm25".to_string(),
            metadata: None,
        })
        .collect();

    // 2. TrustGraph Entity Retrieval
    let graph_rows = match sqlx::query(
        r#"SELECT id, name, type, description
           FROM graph_entities
           WHERE (?1 IS NOT NULL AND (lower(name) LIKE ?1 ESCAPE '\' OR lower(COALESCE(description, '')) LIKE ?1 ESCAPE '\'))
              OR (?2 IS NOT NULL AND (lower(name) LIKE ?2 ESCAPE '\' OR lower(COALESCE(description, '')) LIKE ?2 ESCAPE '\'))
              OR (?3 IS NOT NULL AND (lower(name) LIKE ?3 ESCAPE '\' OR lower(COALESCE(description, '')) LIKE ?3 ESCAPE '\'))
              OR (?4 IS NOT NULL AND (lower(name) LIKE ?4 ESCAPE '\' OR lower(COALESCE(description, '')) LIKE ?4 ESCAPE '\'))
           LIMIT ?5"#,
    )
    .bind(&p1)
    .bind(&p2)
    .bind(&p3)
    .bind(&p4)
    .bind(candidate_limit)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::warn!("⚠️ [rag_fusion] graph_entities lookup failed: {}", err);
            Vec::new()
        }
    };

    let graph_candidates: Vec<RagCandidate> = graph_rows
        .into_iter()
        .map(|row| {
            let id: String = row.try_get("id").unwrap_or_default();
            let name: String = row.try_get("name").unwrap_or_default();
            let node_type: String = row.try_get("type").unwrap_or_else(|_| "entity".to_string());
            let desc: Option<String> = row.try_get("description").ok().flatten();
            RagCandidate {
                id,
                title: format!("[{}] {}", node_type, name),
                content: desc.unwrap_or_default(),
                relative_path: None,
                source: "trustgraph".to_string(),
                metadata: Some(serde_json::json!({"type": node_type})),
            }
        })
        .collect();

    // 3. Durable Local Institutional + Mission Memory (IKS + fallback_memories + swarm_context)
    let mut local_memory_candidates: Vec<(usize, RagCandidate)> = Vec::new();
    let count_token_hits = |text: &str| -> usize {
        let lower = text.to_lowercase();
        tokens.iter().filter(|t| lower.contains(t.as_str())).count()
    };

    // 3a. Institutional Knowledge Store (SQLite `knowledge_store_meta`)
    let iks_rows = match sqlx::query(
        r#"SELECT id, topic, title, text, confidence, human_confirmed
           FROM knowledge_store_meta
           WHERE (ttl IS NULL OR ttl > unixepoch())
             AND (
                 (?1 IS NOT NULL AND (lower(text) LIKE ?1 ESCAPE '\' OR lower(topic) LIKE ?1 ESCAPE '\' OR lower(COALESCE(title, '')) LIKE ?1 ESCAPE '\'))
              OR (?2 IS NOT NULL AND (lower(text) LIKE ?2 ESCAPE '\' OR lower(topic) LIKE ?2 ESCAPE '\' OR lower(COALESCE(title, '')) LIKE ?2 ESCAPE '\'))
              OR (?3 IS NOT NULL AND (lower(text) LIKE ?3 ESCAPE '\' OR lower(topic) LIKE ?3 ESCAPE '\' OR lower(COALESCE(title, '')) LIKE ?3 ESCAPE '\'))
              OR (?4 IS NOT NULL AND (lower(text) LIKE ?4 ESCAPE '\' OR lower(topic) LIKE ?4 ESCAPE '\' OR lower(COALESCE(title, '')) LIKE ?4 ESCAPE '\'))
             )
           ORDER BY human_confirmed DESC, confidence DESC, updated_at DESC
           LIMIT ?5"#,
    )
    .bind(&p1)
    .bind(&p2)
    .bind(&p3)
    .bind(&p4)
    .bind(candidate_limit)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::warn!("⚠️ [rag_fusion] knowledge_store_meta lookup failed: {}", err);
            Vec::new()
        }
    };

    for row in iks_rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let topic: String = row.try_get("topic").unwrap_or_else(|_| "general".to_string());
        let title: Option<String> = row.try_get("title").ok().flatten();
        let text: String = row.try_get("text").unwrap_or_default();
        let display_title = title.unwrap_or_else(|| format!("IKS: {}", topic));
        let score_boost = count_token_hits(&format!("{} {} {}", topic, display_title, text)) + 1;
        local_memory_candidates.push((
            score_boost,
            RagCandidate {
                id: format!("iks:{}", id),
                title: display_title,
                content: text,
                relative_path: None,
                source: "iks".to_string(),
                metadata: Some(serde_json::json!({"topic": topic})),
            },
        ));
    }

    // 3b. SQLite `fallback_memories`
    let mem_rows = match sqlx::query(
        r#"SELECT id, text, mission_id
           FROM fallback_memories
           WHERE (?1 IS NOT NULL AND lower(text) LIKE ?1 ESCAPE '\')
              OR (?2 IS NOT NULL AND lower(text) LIKE ?2 ESCAPE '\')
              OR (?3 IS NOT NULL AND lower(text) LIKE ?3 ESCAPE '\')
              OR (?4 IS NOT NULL AND lower(text) LIKE ?4 ESCAPE '\')
           ORDER BY created_at DESC
           LIMIT ?5"#,
    )
    .bind(&p1)
    .bind(&p2)
    .bind(&p3)
    .bind(&p4)
    .bind(candidate_limit)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::warn!("⚠️ [rag_fusion] fallback_memories lookup failed: {}", err);
            Vec::new()
        }
    };

    for row in mem_rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let text: String = row.try_get("text").unwrap_or_default();
        let row_mission: Option<String> = row.try_get("mission_id").ok().flatten();
        let mission_boost = usize::from(
            mission_id.is_some() && row_mission.as_deref() == mission_id,
        );
        let score_boost = count_token_hits(&text) + mission_boost;
        local_memory_candidates.push((
            score_boost,
            RagCandidate {
                id,
                title: "Memory Record".to_string(),
                content: text,
                relative_path: None,
                source: "sqlite_memory".to_string(),
                metadata: row_mission.map(|m| serde_json::json!({"mission_id": m})),
            },
        ));
    }

    // 3c. SQLite `swarm_context` (shared mission findings)
    let swarm_rows = match sqlx::query(
        r#"SELECT id, mission_id, agent_id, topic, finding
           FROM swarm_context
           WHERE (?1 IS NOT NULL AND (lower(topic) LIKE ?1 ESCAPE '\' OR lower(finding) LIKE ?1 ESCAPE '\'))
              OR (?2 IS NOT NULL AND (lower(topic) LIKE ?2 ESCAPE '\' OR lower(finding) LIKE ?2 ESCAPE '\'))
              OR (?3 IS NOT NULL AND (lower(topic) LIKE ?3 ESCAPE '\' OR lower(finding) LIKE ?3 ESCAPE '\'))
              OR (?4 IS NOT NULL AND (lower(topic) LIKE ?4 ESCAPE '\' OR lower(finding) LIKE ?4 ESCAPE '\'))
           ORDER BY timestamp DESC
           LIMIT ?5"#,
    )
    .bind(&p1)
    .bind(&p2)
    .bind(&p3)
    .bind(&p4)
    .bind(candidate_limit)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::warn!("⚠️ [rag_fusion] swarm_context lookup failed: {}", err);
            Vec::new()
        }
    };

    for row in swarm_rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let row_mission: String = row.try_get("mission_id").unwrap_or_default();
        let agent_id: String = row.try_get("agent_id").unwrap_or_default();
        let topic: String = row.try_get("topic").unwrap_or_else(|_| "General".to_string());
        let finding: String = row.try_get("finding").unwrap_or_default();
        let mission_boost = usize::from(mission_id == Some(row_mission.as_str())) * 2;
        let score_boost = count_token_hits(&format!("{} {}", topic, finding)) + mission_boost;
        local_memory_candidates.push((
            score_boost,
            RagCandidate {
                id: format!("swarm:{}", id),
                title: format!("[Swarm: {}]", topic),
                content: finding,
                relative_path: None,
                source: "swarm_context".to_string(),
                metadata: Some(serde_json::json!({
                    "mission_id": row_mission,
                    "agent_id": agent_id,
                    "topic": topic
                })),
            },
        ));
    }

    local_memory_candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    let ranked_local_memory: Vec<RagCandidate> = local_memory_candidates
        .into_iter()
        .take(top_k * 2)
        .map(|(_, c)| c)
        .collect();

    fuse_search_results(
        &ranked_local_memory,
        &bm25_candidates,
        &graph_candidates,
        &RagEngineWeights::default(),
        top_k,
    )
}

/// Persists an institutional memory nugget into durable local SQLite storage with
/// zero cloud dependencies and strict foreign-key safety (`fallback_memories` is
/// only written when `agent_id` exists in `agents`).
pub async fn persist_local_institutional_memory(
    pool: &SqlitePool,
    agent_id: &str,
    mission_id: &str,
    topic: &str,
    content: &str,
) -> Result<String, crate::error::AppError> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "Cannot archive empty institutional memory content".to_string(),
        ));
    }

    let safe_topic = if topic.trim().is_empty() {
        "general".to_string()
    } else {
        topic.trim().to_lowercase()
    };
    let nugget_text = format!("[Topic: {}] {}", topic.trim(), trimmed);
    let content_hash = crate::agent::knowledge_store::KnowledgeStore::sha256_hash(&nugget_text);
    let now_unix = chrono::Utc::now().timestamp();
    let entry_id = uuid::Uuid::new_v4().to_string();

    // 1. Primary durable local store: `knowledge_store_meta` (SHA-256 deduplicated, no agents FK)
    let mut persisted = false;
    let mut last_err: Option<String> = None;

    let existing_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM knowledge_store_meta WHERE content_hash = ?1 LIMIT 1",
    )
    .bind(&content_hash)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();

    let final_id = if let Some(existing) = existing_id {
        if sqlx::query(
            "UPDATE knowledge_store_meta SET updated_at = ?1, access_count = access_count + 1 WHERE id = ?2",
        )
        .bind(now_unix)
        .bind(&existing)
        .execute(pool)
        .await
        .is_ok()
        {
            persisted = true;
        }
        existing
    } else {
        let ttl = crate::agent::knowledge_store::KnowledgeStore::compute_ttl(false, None, now_unix);
        match sqlx::query(
            r#"INSERT INTO knowledge_store_meta
               (id, text, content_hash, topic, source_agent_id, confidence, ttl, human_confirmed,
                created_at, updated_at, concept_type, title)
               VALUES (?1, ?2, ?3, ?4, ?5, 1.0, ?6, 0, ?7, ?7, 'mission_nugget', ?8)"#,
        )
        .bind(&entry_id)
        .bind(&nugget_text)
        .bind(&content_hash)
        .bind(&safe_topic)
        .bind(agent_id)
        .bind(ttl)
        .bind(now_unix)
        .bind(format!("Vault: {}", topic.trim()))
        .execute(pool)
        .await
        {
            Ok(_) => persisted = true,
            Err(err) => {
                tracing::warn!(
                    "⚠️ [rag_fusion] knowledge_store_meta write failed ({}); trying fallback_memories",
                    err
                );
                last_err = Some(err.to_string());
            }
        }
        entry_id.clone()
    };

    // 2. Secondary agent-scoped mirror in `fallback_memories` ONLY when `agent_id` exists in `agents`
    //    (honors `FOREIGN KEY (agent_id) REFERENCES agents(id) ON DELETE CASCADE`) and deduplicated.
    let agent_exists: bool = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM agents WHERE id = ?1",
    )
    .bind(agent_id)
    .fetch_one(pool)
    .await
    .unwrap_or(0)
        > 0;

    if agent_exists {
        let already_in_fallback: bool = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM fallback_memories WHERE agent_id = ?1 AND mission_id = ?2 AND text = ?3",
        )
        .bind(agent_id)
        .bind(mission_id)
        .bind(&nugget_text)
        .fetch_one(pool)
        .await
        .unwrap_or(0)
            > 0;

        if already_in_fallback {
            persisted = true;
        } else {
            match sqlx::query(
                "INSERT INTO fallback_memories (id, agent_id, text, mission_id) VALUES (?1, ?2, ?3, ?4)",
            )
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(agent_id)
            .bind(&nugget_text)
            .bind(mission_id)
            .execute(pool)
            .await
            {
                Ok(_) => persisted = true,
                Err(err) => {
                    tracing::warn!("⚠️ [rag_fusion] fallback_memories mirror write failed: {}", err);
                    last_err.get_or_insert_with(|| err.to_string());
                }
            }
        }
    }

    if !persisted {
        return Err(crate::error::AppError::InternalServerError(format!(
            "Failed to persist local institutional memory: {}",
            last_err.unwrap_or_else(|| "no writable local memory table available".to_string())
        )));
    }

    Ok(final_id)
}

/// A retrieval candidate from an individual search engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagCandidate {
    pub id: String,
    pub title: String,
    pub content: String,
    pub relative_path: Option<String>,
    pub source: String,
    pub metadata: Option<serde_json::Value>,
}

/// Configuration weights for the Hybrid RAG Triad.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagEngineWeights {
    pub vector_weight: f32,
    pub bm25_weight: f32,
    pub trustgraph_weight: f32,
    pub k_constant: f32,
}

impl Default for RagEngineWeights {
    fn default() -> Self {
        Self {
            vector_weight: 0.40,
            bm25_weight: 0.35,
            trustgraph_weight: 0.25,
            k_constant: 60.0,
        }
    }
}

/// A unified, deduplicated and score-calibrated search result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FusedSearchResult {
    pub id: String,
    pub title: String,
    pub content: String,
    pub relative_path: Option<String>,
    pub sources: Vec<String>,
    pub rrf_score: f32,
    pub metadata: Option<serde_json::Value>,
}

struct MergedCandidateAccumulator {
    id: String,
    title: String,
    content: String,
    relative_path: Option<String>,
    sources: Vec<String>,
    total_rrf_score: f32,
    metadata: Option<serde_json::Value>,
}

/// Fuses ranked results from Vector, BM25, and TrustGraph engines using Reciprocal Rank Fusion.
///
/// Formula:
/// $$RRF(d) = \sum_{e \in \{Vector, BM25, Graph\}} \frac{w_e}{k + rank_e(d)}$$
pub fn fuse_search_results(
    vector_results: &[RagCandidate],
    bm25_results: &[RagCandidate],
    graph_results: &[RagCandidate],
    weights: &RagEngineWeights,
    top_k: usize,
) -> Vec<FusedSearchResult> {
    let mut accumulator_map: HashMap<String, MergedCandidateAccumulator> = HashMap::new();

    let engines: [(&[RagCandidate], f32, &str); 3] = [
        (vector_results, weights.vector_weight, "vector"),
        (bm25_results, weights.bm25_weight, "bm25"),
        (graph_results, weights.trustgraph_weight, "trustgraph"),
    ];

    for (candidate_list, engine_weight, default_engine_name) in engines {
        for (index, candidate) in candidate_list.iter().enumerate() {
            let rank = (index + 1) as f32; // 1-indexed rank
            let rrf_component = engine_weight / (weights.k_constant + rank);
            let engine_name = if candidate.source.is_empty() {
                default_engine_name.to_string()
            } else {
                candidate.source.clone()
            };

            accumulator_map
                .entry(candidate.id.clone())
                .and_modify(|acc| {
                    acc.total_rrf_score += rrf_component;
                    if !acc.sources.contains(&engine_name) {
                        acc.sources.push(engine_name.clone());
                    }
                    if acc.content.is_empty() && !candidate.content.is_empty() {
                        acc.content = candidate.content.clone();
                    }
                    if acc.title.is_empty() && !candidate.title.is_empty() {
                        acc.title = candidate.title.clone();
                    }
                    if acc.relative_path.is_none() && candidate.relative_path.is_some() {
                        acc.relative_path = candidate.relative_path.clone();
                    }
                })
                .or_insert_with(|| MergedCandidateAccumulator {
                    id: candidate.id.clone(),
                    title: candidate.title.clone(),
                    content: candidate.content.clone(),
                    relative_path: candidate.relative_path.clone(),
                    sources: vec![engine_name],
                    total_rrf_score: rrf_component,
                    metadata: candidate.metadata.clone(),
                });
        }
    }

    let mut fused: Vec<FusedSearchResult> = accumulator_map
        .into_values()
        .map(|acc| FusedSearchResult {
            id: acc.id,
            title: acc.title,
            content: acc.content,
            relative_path: acc.relative_path,
            sources: acc.sources,
            rrf_score: acc.total_rrf_score,
            metadata: acc.metadata,
        })
        .collect();

    // Sort descending by RRF score
    fused.sort_by(|a, b| {
        b.rrf_score
            .partial_cmp(&a.rrf_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    if fused.len() > top_k {
        fused.truncate(top_k);
    }

    fused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rrf_deduplication_boosts_intersecting_items() {
        let weights = RagEngineWeights::default();

        let item_a = RagCandidate {
            id: "doc_a".to_string(),
            title: "Kernel Architecture".to_string(),
            content: "Rust Axum engine details".to_string(),
            relative_path: Some("docs/ARCHITECTURE.md".to_string()),
            source: "vector".to_string(),
            metadata: None,
        };

        let item_b = RagCandidate {
            id: "doc_b".to_string(),
            title: "Actor Supervision".to_string(),
            content: "OTP supervisor patterns".to_string(),
            relative_path: Some("docs/ACTORS.md".to_string()),
            source: "bm25".to_string(),
            metadata: None,
        };

        let item_a_bm25 = RagCandidate {
            id: "doc_a".to_string(),
            title: "Kernel Architecture".to_string(),
            content: "Rust Axum engine details".to_string(),
            relative_path: Some("docs/ARCHITECTURE.md".to_string()),
            source: "bm25".to_string(),
            metadata: None,
        };

        let vector_list = vec![item_a.clone()];
        // In BM25, item_b is rank 1, item_a is rank 2
        let bm25_list = vec![item_b.clone(), item_a_bm25];
        let graph_list = vec![];

        let results = fuse_search_results(&vector_list, &bm25_list, &graph_list, &weights, 10);

        assert_eq!(results.len(), 2);
        // doc_a appeared in BOTH Vector (#1) and BM25 (#2), so its combined score should beat doc_b (only BM25 #1)
        assert_eq!(results[0].id, "doc_a");
        assert_eq!(results[1].id, "doc_b");
        assert_eq!(results[0].sources.len(), 2);
        assert!(results[0].sources.contains(&"vector".to_string()));
        assert!(results[0].sources.contains(&"bm25".to_string()));
    }

    #[test]
    fn test_rrf_top_k_truncation() {
        let weights = RagEngineWeights::default();
        let mut candidates = Vec::new();
        for i in 1..=10 {
            candidates.push(RagCandidate {
                id: format!("doc_{}", i),
                title: format!("Doc {}", i),
                content: format!("Content {}", i),
                relative_path: None,
                source: "bm25".to_string(),
                metadata: None,
            });
        }

        let results = fuse_search_results(&[], &candidates, &[], &weights, 3);
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].id, "doc_1");
        assert_eq!(results[1].id, "doc_2");
        assert_eq!(results[2].id, "doc_3");
    }

    #[test]
    fn test_rrf_triad_three_way_fusion_precedence() {
        let weights = RagEngineWeights::default();

        let triad_item = RagCandidate {
            id: "triad_doc".to_string(),
            title: "Triad Architecture".to_string(),
            content: "Complete 3-way match".to_string(),
            relative_path: Some("docs/TRIAD.md".to_string()),
            source: "".to_string(),
            metadata: Some(serde_json::json!({"triad": true})),
        };

        let vector_only = RagCandidate {
            id: "vector_doc".to_string(),
            title: "Vector Only".to_string(),
            content: "Vector match only".to_string(),
            relative_path: None,
            source: "".to_string(),
            metadata: None,
        };

        let bm25_only = RagCandidate {
            id: "bm25_doc".to_string(),
            title: "BM25 Only".to_string(),
            content: "BM25 match only".to_string(),
            relative_path: None,
            source: "".to_string(),
            metadata: None,
        };

        let vector_list = vec![vector_only, triad_item.clone()];
        let bm25_list = vec![bm25_only, triad_item.clone()];
        let graph_list = vec![triad_item];

        let results = fuse_search_results(&vector_list, &bm25_list, &graph_list, &weights, 5);

        assert_eq!(results.len(), 3);
        // triad_doc appears in all 3 engines, scoring highest
        assert_eq!(results[0].id, "triad_doc");
        assert_eq!(results[0].sources.len(), 3);
        assert!(results[0].sources.contains(&"vector".to_string()));
        assert!(results[0].sources.contains(&"bm25".to_string()));
        assert!(results[0].sources.contains(&"trustgraph".to_string()));
        assert_eq!(results[0].metadata, Some(serde_json::json!({"triad": true})));
    }

    #[test]
    fn test_rrf_empty_inputs_returns_empty() {
        let weights = RagEngineWeights::default();
        let results = fuse_search_results(&[], &[], &[], &weights, 10);
        assert!(results.is_empty(), "Empty input lists must return empty results");
    }

    #[test]
    fn test_rrf_custom_weights_influences_ranking() {
        let lexical_heavy = RagEngineWeights {
            vector_weight: 0.10,
            bm25_weight: 0.80,
            trustgraph_weight: 0.10,
            k_constant: 60.0,
        };

        let vec_doc = RagCandidate {
            id: "vec_doc".to_string(),
            title: "Vector Doc".to_string(),
            content: "Vec".to_string(),
            relative_path: None,
            source: "vector".to_string(),
            metadata: None,
        };

        let bm25_doc = RagCandidate {
            id: "bm25_doc".to_string(),
            title: "BM25 Doc".to_string(),
            content: "BM25".to_string(),
            relative_path: None,
            source: "bm25".to_string(),
            metadata: None,
        };

        let results = fuse_search_results(&[vec_doc], &[bm25_doc], &[], &lexical_heavy, 5);
        assert_eq!(results.len(), 2);
        // With 80% BM25 weight vs 10% Vector weight, bm25_doc must be ranked first
        assert_eq!(results[0].id, "bm25_doc");
        assert_eq!(results[1].id, "vec_doc");
    }
}

// Metadata: [rag_fusion]
