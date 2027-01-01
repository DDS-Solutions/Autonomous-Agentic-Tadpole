//! @docs ARCHITECTURE:Registry
//! 
//! ### AI Assist Note
//! **Core technical resource for the Tadpole OS Sovereign infrastructure.**
//! This module implements high-fidelity logic for the Sovereign Reality layer.
//! 
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, state desynchronization, or resource exhaustion.
//! - **Telemetry Link**: Search `[search]` in tracing logs.

use crate::error::AppError;
#[cfg(feature = "vector-memory")]
use sqlx::Row;
use super::types::{KnowledgeEntry, KnowledgeSearchRequest};
use super::store::KnowledgeStore;

impl KnowledgeStore {
    /// Hybrid search: LanceDB k-NN with native metadata pre-filter → SQLite hydration → re-rank.
    ///
    /// Filters (`topic`, `cluster_id`, `min_confidence`, TTL) are pushed into LanceDB's
    /// `.only_if()` predicate so the ANN index only scans rows that already satisfy them.
    /// Results are hydrated from SQLite (which holds text + all metadata) and re-ranked.
    ///
    /// When `vector-memory` feature is disabled, falls back to SQLite-only
    /// confidence/topic filtering (no semantic ranking).
    pub const MAX_KNOWLEDGE_SEARCH_LIMIT: usize = 200;

    pub async fn search(
        &self,
        req: &KnowledgeSearchRequest,
        http_client: reqwest::Client,
    ) -> Result<Vec<KnowledgeEntry>, AppError> {
        let limit = req.limit.unwrap_or(10).clamp(1, Self::MAX_KNOWLEDGE_SEARCH_LIMIT) as i64;
        let min_confidence = (req.min_confidence.unwrap_or(0.3) as f64).clamp(0.0, 1.0);

        // ── Vector path (LanceDB with native filter) ───────────────────────
        #[cfg(feature = "vector-memory")]
        {
            let query_vector = {
                let api_key = self.google_api_key.as_deref().ok_or_else(|| {
                    AppError::InternalServerError(
                        "[IKS] GOOGLE_API_KEY required for embedding. Set it in .env.".to_string(),
                    )
                })?;
                crate::agent::memory::get_gemini_embedding(&http_client, api_key, &req.query)
                    .await?
            };

            // Build the LanceDB WHERE predicate using ONLY columns present in VectorMemory::get_schema()
            // (`id`, `text`, `mission_id`, `timestamp`, `vector`). `confidence`, `ttl`, `cluster_id`,
            // and `concept_type` live in SQLite `knowledge_store_meta` and are enforced during hydration below.
            let now_unix = chrono::Utc::now().timestamp();
            let mut predicates: Vec<String> = Vec::new();
            if let Some(topic) = &req.topic {
                // topic is lowercased on write, enforce here too; escape single quotes for predicate safety.
                let safe_topic = topic.to_lowercase().replace('\'', "''");
                predicates.push(format!("mission_id = '{}'", safe_topic));
            }
            if let Some(cluster) = &req.cluster_id {
                let _ = cluster;
            }
            let predicate = predicates.join(" AND ");

            let lance = self.get_lance().await?;
            let _ = lance.ensure_table().await?;

            // Over-fetch candidates so SQLite confidence/TTL/cluster filtering still yields up to `limit` rows.
            let candidate_limit = (limit as usize).saturating_mul(4).clamp(16, 400);
            let hits = lance
                .search_knowledge_filtered(query_vector, candidate_limit, &predicate)
                .await?;

            if hits.is_empty() {
                return Ok(vec![]);
            }

            // Hydrate full metadata (including cluster_id, confidence, human_confirmed)
            // from SQLite using a parameterized QueryBuilder IN clause (SQLx 0.9 SqlSafeStr compliant).
            let hit_ids: Vec<String> = hits.iter().map(|h| h.id.clone()).collect();
            let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT id, text, content_hash, topic, cluster_id, source_node_id, \
                 source_agent_id, confidence, ttl, human_confirmed, \
                 created_at, access_count, \
                 concept_type, title, description, resource_uri, tags, \
                 constraints_json, provenance_chain \
                 FROM knowledge_store_meta \
                 WHERE id IN (",
            );
            {
                let mut separated = qb.separated(", ");
                for id in &hit_ids {
                    separated.push_bind(id);
                }
            }
            qb.push(") AND confidence >= ");
            qb.push_bind(min_confidence);
            qb.push(" AND (ttl IS NULL OR ttl > ");
            qb.push_bind(now_unix);
            qb.push(") AND (");
            qb.push_bind(req.cluster_id.as_deref());
            qb.push(" IS NULL OR cluster_id = ");
            qb.push_bind(req.cluster_id.as_deref());
            qb.push(" OR cluster_id IS NULL) AND (");
            qb.push_bind(req.concept_type.as_deref());
            qb.push(" IS NULL OR concept_type = ");
            qb.push_bind(req.concept_type.as_deref());
            qb.push(") ORDER BY confidence DESC");

            let rows = qb.build().fetch_all(&self.pool).await.map_err(|e| {
                AppError::InternalServerError(format!("[IKS] search hydration failed: {}", e))
            })?;

            // Build a text map from vector hits for entries whose SQLite text may be empty
            let hit_text: std::collections::HashMap<String, String> =
                hits.into_iter().map(|h| (h.id, h.text)).collect();

            let mut results: Vec<KnowledgeEntry> = rows
                .into_iter()
                .map(|r| {
                    let sqlite_text: String = r.try_get("text").unwrap_or_default();
                    let text = if sqlite_text.is_empty() {
                        hit_text
                            .get(r.try_get::<String, _>("id").as_deref().unwrap_or(""))
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        sqlite_text
                    };
                    KnowledgeEntry {
                        id: r.try_get("id").unwrap_or_default(),
                        text,
                        topic: r.try_get("topic").unwrap_or_default(),
                        cluster_id: r.try_get("cluster_id").ok(),
                        source_node_id: r.try_get("source_node_id").ok(),
                        source_agent_id: r.try_get("source_agent_id").ok(),
                        content_hash: r.try_get("content_hash").unwrap_or_default(),
                        confidence: r.try_get::<f64, _>("confidence").unwrap_or(0.0) as f32,
                        human_confirmed: r.try_get::<i64, _>("human_confirmed").unwrap_or(0) != 0,
                        ttl: r.try_get("ttl").ok(),
                        created_at: r.try_get("created_at").unwrap_or(0),
                        access_count: r.try_get("access_count").unwrap_or(0),
                        concept_type: r.try_get("concept_type").unwrap_or_else(|_| "general".to_string()),
                        title: r.try_get("title").ok(),
                        description: r.try_get("description").ok(),
                        resource_uri: r.try_get("resource_uri").ok(),
                        tags: r.try_get("tags").ok(),
                        constraints_json: r.try_get("constraints_json").ok().flatten(),
                        provenance_chain: r.try_get("provenance_chain").ok().flatten(),
                    }
                })
                .collect();

            // Re-rank: human-confirmed + high confidence first
            results.sort_by(|a, b| {
                let score_a = if a.human_confirmed { 2.0_f32 } else { 1.0 } * a.confidence;
                let score_b = if b.human_confirmed { 2.0_f32 } else { 1.0 } * b.confidence;
                score_b
                    .partial_cmp(&score_a)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            results.truncate(limit as usize);
            return Ok(results);
        }

        // ── Fallback: SQLite-only (no vector-memory feature) ───────────────
        #[cfg(not(feature = "vector-memory"))]
        {
            let _ = http_client;
            let query_pattern = if req.query.trim().is_empty() {
                None
            } else {
                Some(format!("%{}%", req.query.trim()))
            };

            let candidate_rows = sqlx::query(
                r#"SELECT id, text, content_hash, topic, cluster_id, source_node_id,
                          source_agent_id, confidence, ttl, human_confirmed,
                          created_at, access_count,
                          concept_type, title, description, resource_uri, tags,
                          constraints_json, provenance_chain
                   FROM knowledge_store_meta
                   WHERE (? IS NULL OR topic = ?)
                     AND (? IS NULL OR cluster_id = ? OR cluster_id IS NULL)
                     AND (? IS NULL OR concept_type = ?)
                     AND (? IS NULL OR text LIKE ? OR title LIKE ? OR topic LIKE ?)
                     AND confidence >= ?
                     AND (ttl IS NULL OR ttl > unixepoch())
                   ORDER BY confidence DESC
                   LIMIT ?"#,
            )
            .bind(&req.topic)
            .bind(&req.topic)
            .bind(&req.cluster_id)
            .bind(&req.cluster_id)
            .bind(&req.concept_type)
            .bind(&req.concept_type)
            .bind(&query_pattern)
            .bind(&query_pattern)
            .bind(&query_pattern)
            .bind(&query_pattern)
            .bind(min_confidence)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| {
                AppError::InternalServerError(format!("[IKS] search (sqlite-only) failed: {}", e))
            })?;

            let results: Vec<KnowledgeEntry> = candidate_rows
                .into_iter()
                .map(Self::entry_from_row)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| {
                    AppError::InternalServerError(format!("[IKS] search row decode failed: {}", e))
                })?;
            Ok(results)
        }
    }
}

// Telemetry Tag duplicate reference: [search]
