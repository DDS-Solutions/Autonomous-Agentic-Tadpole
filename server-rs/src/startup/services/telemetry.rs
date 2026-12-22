//! @docs ARCHITECTURE:Core
//! 
//! ### AI Assist Note
//! **Core technical resource for the Tadpole OS Sovereign infrastructure.**
//! This module implements high-fidelity logic for the Sovereign Reality layer.
//! 
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, state desynchronization, or resource exhaustion.
//! - **Telemetry Link**: Search `[telemetry]` in tracing logs.

use crate::startup::{SystemContext, SystemService, StateQuery, StateResponse, ShutdownPhase};
use async_trait::async_trait;

pub struct HeartbeatService;

#[async_trait]
impl SystemService for HeartbeatService {
    fn name(&self) -> &'static str { "Heartbeat" }
    fn is_critical(&self) -> bool { true }
    fn shutdown_phase(&self) -> ShutdownPhase { ShutdownPhase::Phase2TelemetryMonitoring }
    async fn start(
        &self,
        context: SystemContext,
    ) -> Result<(), anyhow::Error> {
        let context_clone = context.clone();
        let mut shutdown_rx = context.shutdown_rx.clone();
        let heartbeat_secs = context.config.heartbeat_secs;
        context.app_state.resources.set_subsystem_status("Heartbeat", crate::types::SubsystemStatus::Ready);
        tokio::spawn(async move {
            let boot_instant = std::time::Instant::now();
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(heartbeat_secs));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_tpm = 0;
            let mut last_recruits = 0;
            let mut last_registry_json = None;
            let mut last_registry_fingerprint = 0u64;
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            tracing::info!("🛑 [Heartbeat] Heartbeat Loop shutting down gracefully.");
                            break;
                        }
                    }
                    _ = interval.tick() => {
                        // Recovery wrapper: execute metrics collection safely
                        if let Err(e) = gather_and_emit_metrics(
                            &context_clone,
                            boot_instant,
                            &mut last_tpm,
                            &mut last_recruits,
                            &mut last_registry_json,
                            &mut last_registry_fingerprint,
                        ).await {
                            tracing::warn!("⚠️  [Heartbeat] Metrics collection failed: {:?}", e);
                        }
                    }
                }
            }
        });
        Ok(())
    }
}

/// Computes a deterministic fingerprint over all `(subsystem, status)` pairs so
/// cache invalidation triggers on *any* state transition (including equal-count swaps
/// like `A: Ready->Failed` + `B: Initializing->Ready`).
fn compute_registry_fingerprint(
    registry: &dashmap::DashMap<String, crate::types::SubsystemStatus>,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut entries: Vec<(String, String)> = registry
        .iter()
        .map(|kv| (kv.key().clone(), format!("{:?}", kv.value())))
        .collect();
    entries.sort_unstable();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    entries.hash(&mut hasher);
    hasher.finish()
}

fn snapshot_initialization_registry(
    registry: &dashmap::DashMap<String, crate::types::SubsystemStatus>,
    last_registry_json: &mut Option<serde_json::Value>,
    last_fingerprint: &mut u64,
) -> serde_json::Value {
    let fingerprint = compute_registry_fingerprint(registry);
    if fingerprint == *last_fingerprint {
        if let Some(cached) = last_registry_json.as_ref() {
            return cached.clone();
        }
    }
    let snapshot: std::collections::HashMap<String, crate::types::SubsystemStatus> = registry
        .iter()
        .map(|kv| (kv.key().clone(), kv.value().clone()))
        .collect();
    let json_val = serde_json::to_value(snapshot).unwrap_or(serde_json::Value::Null);
    *last_fingerprint = fingerprint;
    *last_registry_json = Some(json_val.clone());
    json_val
}

async fn gather_and_emit_metrics(
    context: &SystemContext,
    boot_instant: std::time::Instant,
    last_tpm: &mut usize,
    last_recruits: &mut u32,
    last_registry_json: &mut Option<serde_json::Value>,
    last_registry_fingerprint: &mut u64,
) -> Result<(), anyhow::Error> {
    let app_state = &context.app_state;
    
    let active_agents = match context.query_state(StateQuery::GetActiveAgents).await {
        StateResponse::ActiveAgents(val) => val,
        _ => 0,
    };
    let swarm_depth = match context.query_state(StateQuery::GetMaxSwarmDepth).await {
        StateResponse::MaxSwarmDepth(val) => val,
        _ => 0,
    };
    let tpm_current = match context.query_state(StateQuery::GetTpmAccumulator).await {
        StateResponse::TpmAccumulator(val) => val,
        _ => 0,
    };
    let recruits_current = match context.query_state(StateQuery::GetRecruitCount).await {
        StateResponse::RecruitCount(val) => val,
        _ => 0,
    };

    // Calculate rates (deltas) non-destructively (SEC-07)
    let tpm = tpm_current.saturating_sub(*last_tpm);
    let recruits = recruits_current.saturating_sub(*last_recruits);

    *last_tpm = tpm_current;
    *last_recruits = recruits_current;

    let profile = app_state.resources.hardware_profiler.get_profile();
    let cpu = profile.cpu_usage;
    let memory_gb = profile.memory_used as f32 / (1024.0 * 1024.0 * 1024.0);
    let total_gb = profile.memory_total as f32 / (1024.0 * 1024.0 * 1024.0);

    // Fingerprint full subsystem status map so equal-count swaps never serve stale telemetry (REL-02)
    let registry_snapshot = snapshot_initialization_registry(
        &app_state.resources.initialization_registry,
        last_registry_json,
        last_registry_fingerprint,
    );

    app_state.emit_event(serde_json::json!({
        "type": "engine:health",
        "uptime": boot_instant.elapsed().as_secs(),
        "agentCount": active_agents,
        "activeAgents": active_agents,
        "maxDepth": swarm_depth,
        "tpm": tpm,
        "recruitCount": recruits,
        "cpu": cpu,
        "memory": memory_gb,
        "maxMemory": total_gb,
        "latency": 42,
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "initialization": registry_snapshot
    }));

    Ok(())
}

pub struct MetricAggregatorService;

#[async_trait]
impl SystemService for MetricAggregatorService {
    fn name(&self) -> &'static str { "MetricAggregator" }
    fn is_critical(&self) -> bool { true }
    fn shutdown_phase(&self) -> ShutdownPhase { ShutdownPhase::Phase2TelemetryMonitoring }
    async fn start(
        &self,
        context: SystemContext,
    ) -> Result<(), anyhow::Error> {
        let app_state = context.app_state;
        let mut shutdown_rx = context.shutdown_rx;
        app_state.resources.set_subsystem_status("MetricAggregator", crate::types::SubsystemStatus::Ready);
        let aggregator_rx = crate::telemetry::TELEMETRY_TX.subscribe();
        let aggregator = crate::telemetry::aggregator::MetricAggregator::new(1000);
        tokio::spawn(async move {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("🛑 [MetricAggregator] Metric Aggregator shutting down gracefully.");
                    }
                }
                _ = aggregator.run(aggregator_rx) => {}
            }
        });
        let _ = app_state;
        Ok(())
    }
}

pub struct SystemHealthMonitorService;

#[async_trait]
impl SystemService for SystemHealthMonitorService {
    fn name(&self) -> &'static str { "SystemHealthMonitor" }
    fn is_critical(&self) -> bool { true }
    fn shutdown_phase(&self) -> ShutdownPhase { ShutdownPhase::Phase2TelemetryMonitoring }
    async fn start(
        &self,
        context: SystemContext,
    ) -> Result<(), anyhow::Error> {
        let app_state = context.app_state;
        let mut shutdown_rx = context.shutdown_rx;
        app_state.resources.set_subsystem_status("SystemHealthMonitor", crate::types::SubsystemStatus::Ready);
        tokio::spawn(async move {
            let boot_instant = std::time::Instant::now();
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            tracing::info!("🛑 [HealthMonitor] System Health Monitor shutting down gracefully.");
                            break;
                        }
                    }
                    _ = interval.tick() => {
                        let is_timeout = boot_instant.elapsed().as_secs() > 30;
                        let critical_subsystems = vec![
                            "Database", "Agents", "MCP", "Heartbeat",
                            "SecurityEviction", "PrivacyGuard", "BudgetFlush"
                        ];

                        let mut failed_detected = false;
                        for sub in critical_subsystems {
                            let status = app_state.resources.initialization_registry.get(sub).map(|r| r.value().clone());
                            match status {
                                Some(crate::types::SubsystemStatus::Failed(e)) => {
                                    tracing::error!("🚨 [HealthMonitor] Critical subsystem '{}' is in failed state: {}", sub, e);
                                    failed_detected = true;
                                }
                                Some(crate::types::SubsystemStatus::Warming(_)) | Some(crate::types::SubsystemStatus::NotStarted) | None if is_timeout => {
                                    let err_msg = "Startup timeout (exceeded 30s in warming state)".to_string();
                                    app_state.resources.set_subsystem_status(sub, crate::types::SubsystemStatus::Failed(err_msg));
                                    tracing::error!("🚨 [HealthMonitor] Critical subsystem '{}' timed out warming up.", sub);
                                    failed_detected = true;
                                }
                                _ => {}
                            }
                        }

                        if failed_detected {
                            let current_max = app_state.governance.max_agents.load(std::sync::atomic::Ordering::Relaxed);
                            if current_max > 2 {
                                tracing::warn!("🚨 [HealthMonitor] Critical failure active. Scaling down max_agents from {} to 2.", current_max);
                                app_state.governance.max_agents.store(2, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                }
            }
        });
        Ok(())
    }
}

pub struct RecoverActiveAgentsService;

#[async_trait]
impl SystemService for RecoverActiveAgentsService {
    fn name(&self) -> &'static str { "RecoverActiveAgents" }
    fn is_critical(&self) -> bool { true }
    async fn start(
        &self,
        context: SystemContext,
    ) -> Result<(), anyhow::Error> {
        let app_state = context.app_state.clone();
        let pool = app_state.resources.pool.clone();
        
        tokio::spawn(async move {
            match sqlx::query("UPDATE agent_status_ledger SET last_queue_result = 'none' WHERE last_queue_result = 'executing'")
                .execute(&pool)
                .await 
            {
                Ok(res) => {
                    tracing::info!("🔄 [State Recovery] Cleared {} orphaned executing locks in agent_status_ledger.", res.rows_affected());
                }
                Err(e) => {
                    tracing::error!("❌ [State Recovery] Failed to clear orphaned executing locks: {:?}", e);
                }
            }
            crate::routes::agent::recover_active_agents(app_state).await;
        });
        
        context.app_state.resources.set_subsystem_status("RecoverActiveAgents", crate::types::SubsystemStatus::Ready);
        Ok(())
    }
}

pub struct SpanWatchdogService;

#[async_trait]
impl SystemService for SpanWatchdogService {
    fn name(&self) -> &'static str { "SpanWatchdog" }
    fn is_critical(&self) -> bool { false }
    fn shutdown_phase(&self) -> ShutdownPhase { ShutdownPhase::Phase2TelemetryMonitoring }
    async fn start(
        &self,
        context: SystemContext,
    ) -> Result<(), anyhow::Error> {
        let mut shutdown_rx = context.shutdown_rx.clone();
        context.app_state.resources.set_subsystem_status("SpanWatchdog", crate::types::SubsystemStatus::Ready);
        tokio::spawn(async move {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    tracing::info!("🛑 [SpanWatchdog] SpanWatchdog service shutting down gracefully.");
                }
                _ = crate::telemetry::span_watchdog::SpanWatchdog::start_background_loop() => {}
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SubsystemStatus;
    use dashmap::DashMap;

    #[test]
    fn snapshot_invalidates_on_equal_ready_count_status_swap() {
        let registry: DashMap<String, SubsystemStatus> = DashMap::new();
        registry.insert("A".to_string(), SubsystemStatus::Ready);
        registry.insert("B".to_string(), SubsystemStatus::Warming(0.5));

        let mut cached = None;
        let mut fingerprint = 0u64;

        let snap1 = snapshot_initialization_registry(&registry, &mut cached, &mut fingerprint);
        assert_eq!(snap1["A"], serde_json::json!({ "status": "Ready" }));
        assert_eq!(snap1["B"]["status"], serde_json::json!("Warming"));

        // Flip A -> Failed and B -> Ready: total Ready count remains 1
        registry.insert("A".to_string(), SubsystemStatus::Failed("boom".to_string()));
        registry.insert("B".to_string(), SubsystemStatus::Ready);

        let snap2 = snapshot_initialization_registry(&registry, &mut cached, &mut fingerprint);
        assert_ne!(snap1, snap2, "Cache must invalidate on equal-count status swap");
        assert_eq!(snap2["B"], serde_json::json!({ "status": "Ready" }));
        assert_eq!(snap2["A"]["status"], serde_json::json!("Failed"));
    }

    #[test]
    fn snapshot_handles_empty_registry_and_caches_stable_state() {
        let registry: DashMap<String, SubsystemStatus> = DashMap::new();
        let mut cached = None;
        let mut fingerprint = 0u64;

        let snap1 = snapshot_initialization_registry(&registry, &mut cached, &mut fingerprint);
        assert_eq!(snap1, serde_json::json!({}));
        let fp1 = fingerprint;
        let snap2 = snapshot_initialization_registry(&registry, &mut cached, &mut fingerprint);
        assert_eq!(snap1, snap2);
        assert_eq!(fp1, fingerprint);
    }
}

// Metadata: [telemetry]
