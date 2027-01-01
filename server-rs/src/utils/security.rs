//! @docs ARCHITECTURE:Core
//! 
//! ### AI Assist Note
//! **! Security Foundation & Hardening Utilities**
//! This module implements high-fidelity logic for the Sovereign Reality layer.
//! 
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime logic error, state desynchronization, or resource exhaustion.
//! - **Telemetry Link**: Search `[security]` in tracing logs.
//! 
//! Security Foundation & Hardening Utilities
//!
//! Provides the core primitives for path validation, sensitive-ID
//! sanitization, and regex-based secret redaction (PII/Key protection).
//! Implements **SEC-03** and **SEC-04** zero-trust models.

mod path;
mod redact;
mod shell;

pub use path::{is_prohibited_secret_path, validate_path, SafePath};
pub use redact::{redact_secrets, sanitize_id};
pub use shell::{
    is_network_capable_mcp_tool, validate_shell_command, validate_tokenized_command,
};
#[cfg(test)]
#[allow(unused_imports)]
use shell::{is_secret_env_file, tokenize_shell_command};

#[cfg(test)]
mod tests;



// Metadata: [security]
