//! @docs ARCHITECTURE:Core
//!
//! ### AI Assist Note
//! **constants**: Core technical resource for the Tadpole OS infrastructure.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Unhandled errors, lock contention, or connection staling.
//! - **Telemetry Link**: Search `[constants]` in tracing logs.
//! - **Trace Scope**: `server-rs::intelligence::graph::constants`
//! 
//! Hard upper-bound constants for the `CodeSymbolGraph`.
//!
//! These values guard against resource exhaustion (DoS) caused by
//! abnormally large workspaces or adversarial graph topologies.

/// Maximum number of files to discover in a single workspace.
pub const MAX_DISCOVERED_FILES: usize = 10_000;

/// Maximum number of nodes allowed in the `CodeSymbolGraph`.
pub const MAX_NODES: usize = 20_000;

/// Maximum number of edges allowed in the `CodeSymbolGraph`.
pub const MAX_EDGES: usize = 100_000;

/// Maximum number of distinct definitions a symbol name may have before cross-file
/// name-only edge resolution falls back to same-file resolution. Prevents O(k^2)
/// Cartesian edge explosions on ubiquitous identifiers (`new`, `default`, `run`, `tests`).
pub const MAX_AMBIGUOUS_TARGETS: usize = 25;

/// Maximum number of traversal exploration steps allowed during BFS queries.
pub const MAX_TRAVERSAL_STEPS: usize = 100_000;

// Metadata: [constants]
