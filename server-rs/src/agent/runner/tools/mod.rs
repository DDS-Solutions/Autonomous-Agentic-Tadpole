//! @docs ARCHITECTURE:Runner
//!
//! ### AI Assist Note
//! **Tool Dispatcher Facade**: Entry module for the Zero-Trust tool execution subsystem,
//! organizing security pipeline orchestration (`pipeline`), dynamic script skills
//! (`dynamic_skills`), sandboxed shell & script builder (`shell`), working memory and
//! blackboard facets (`blackboard_tools`), and pure helper utilities.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, security gate rejection, or unknown tool lookup.
//! - **Telemetry Link**: Search `[mod]` or `ToolExecution` in tracing logs.

pub mod blackboard_tools;
pub mod cache;
pub mod capability;
pub mod dispatcher;
pub mod dynamic_skills;
pub mod error;
pub mod manifest;
pub mod pipeline;
pub mod registry;
pub mod security;
pub mod shell;
pub mod trait_tool;

#[cfg(test)]
mod tests;

pub use cache::SharedToolCache;
pub use capability::{CapabilityToken, ZeroTrustGuard};
pub use crate::agent::types::ToolContext;
pub use trait_tool::Tool;

/// Normalizes raw tool names passed by LLMs by stripping path prefixes and script extensions.
pub fn normalize_tool_name(raw: &str) -> String {
    static PREFIXES: &[&str] = &[
        "./",
        "execution/",
        "execution\\",
        "agent_generated/skills/",
        "agent_generated\\skills\\",
        "skills/",
        "skills\\",
        "directives/",
        "directives\\",
    ];
    static SUFFIXES: &[&str] = &[".py", ".sh", ".ps1", ".bat", ".exe"];

    let mut s = raw.trim();
    for prefix in PREFIXES {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
        }
    }
    for suffix in SUFFIXES {
        if let Some(rest) = s.strip_suffix(suffix) {
            s = rest;
        }
    }
    s.to_string()
}

/// Canonical path-argument alias list inspected identically by security gates,
/// oversight diff previews, lease matchers, and filesystem handlers.
pub const PATH_ARG_ALIASES: &[&str] = &[
    "path",
    "file_path",
    "target_path",
    "filename",
    "file_name",
    "file",
];

/// Extracts the primary target file path from heterogeneous tool call JSON arguments.
pub fn extract_target_path(args: &serde_json::Value) -> Option<&str> {
    for key in PATH_ARG_ALIASES {
        if let Some(val) = args.get(*key).and_then(|v| v.as_str()).map(str::trim) {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

/// Detects parameter smuggling where multiple path/directory aliases (`path`, `filename`,
/// `file_path`, `dir`, `directory`, etc.) are supplied simultaneously with distinct values.
pub fn has_conflicting_path_aliases(args: &serde_json::Value) -> Option<(String, String)> {
    const ALL_PATH_OR_DIR_ALIASES: &[&str] = &[
        "path",
        "file_path",
        "target_path",
        "filename",
        "file_name",
        "file",
        "dir",
        "directory",
    ];
    let mut first_norm: Option<(String, String)> = None;
    for key in ALL_PATH_OR_DIR_ALIASES {
        if let Some(val) = args.get(*key).and_then(|v| v.as_str()).map(str::trim) {
            if val.is_empty() {
                continue;
            }
            let norm = val.replace('\\', "/");
            if let Some((ref prev_raw, ref prev_norm)) = first_norm {
                if *prev_norm != norm {
                    return Some((prev_raw.clone(), val.to_string()));
                }
            } else {
                first_norm = Some((val.to_string(), norm));
            }
        }
    }
    None
}

/// Recursively merges a patch JSON object into a target JSON value.
pub fn recursive_merge_json(target: &mut serde_json::Value, patch: &serde_json::Value) {
    match (target, patch) {
        (serde_json::Value::Object(target_obj), serde_json::Value::Object(patch_obj)) => {
            for (key, val) in patch_obj {
                if let Some(existing) = target_obj.get_mut(key) {
                    recursive_merge_json(existing, val);
                } else {
                    target_obj.insert(key.clone(), val.clone());
                }
            }
        }
        (target_val, patch_val) => {
            *target_val = patch_val.clone();
        }
    }
}

// Metadata: [mod]
