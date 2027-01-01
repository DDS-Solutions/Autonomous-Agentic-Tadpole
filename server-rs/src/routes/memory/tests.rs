//! @docs ARCHITECTURE:Tests
//!
//! ### AI Assist Note
//! **Memory Routes Unit Tests**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `memory_routes_tests`.
//! - **Telemetry Link**: Search `[memory_routes_tests]` in tracing logs.

use super::{escape_lancedb_string_literal, workspaces_root};
use std::path::PathBuf;

#[test]
fn escapes_single_quotes_for_predicate_safety() {
    assert_eq!(escape_lancedb_string_literal("abc"), "abc");
    assert_eq!(escape_lancedb_string_literal("a'b"), "a''b");
    assert_eq!(
        escape_lancedb_string_literal("x' OR 1=1 --"),
        "x'' OR 1=1 --"
    );
}

#[test]
fn workspaces_root_anchors_under_base_dir() {
    // validate_path expects absolute path if base is not absolute, 
    // so we use a mock absolute base for the test.
    #[cfg(not(windows))]
    let base_dir = PathBuf::from("/tmp/workspace-root");
    #[cfg(windows)]
    let base_dir = PathBuf::from("C:\\workspace-root");
    
    let expected = base_dir.join("data").join("workspaces");
    assert_eq!(workspaces_root(&base_dir).unwrap(), expected);
}

// Metadata: [memory_routes_tests]
