//! @docs ARCHITECTURE:Security
//!
//! ### AI Assist Note
//! **Zero-Trust Path Canonicalization & Traversal Defense**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `security_path`.
//! - **Telemetry Link**: Search `[security_path]` in tracing logs.

use crate::error::AppError;
use std::path::{Path, PathBuf};

/// A non-forgeable wrapper around a validated path.
/// Can only be created through successful validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafePath(PathBuf);

impl SafePath {
    /// Public: Validates a path relative to a base directory.
    #[allow(dead_code)]
    pub fn validate(base: &Path, user_path: &str) -> Result<Self, AppError> {
        validate_path(base, user_path)
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    #[allow(dead_code)]
    pub fn to_path_buf(&self) -> PathBuf {
        self.0.clone()
    }
}

impl AsRef<Path> for SafePath {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for SafePath {
    type Target = Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Sanitizes and validates a path to prevent directory traversal.
pub fn validate_path(base: &Path, user_path: &str) -> Result<SafePath, AppError> {
    let base_raw = if base.is_absolute() {
        base.to_path_buf()
    } else {
        std::env::current_dir()?.join(base)
    };

    fn normalize(p: &Path) -> PathBuf {
        let mut components = Vec::new();
        for component in p.components() {
            match component {
                std::path::Component::Prefix(prefix) => components.push(std::path::Component::Prefix(prefix)),
                std::path::Component::RootDir => components.push(std::path::Component::RootDir),
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    if let Some(std::path::Component::Normal(_)) = components.last() {
                        components.pop();
                    }
                }
                std::path::Component::Normal(c) => components.push(std::path::Component::Normal(c)),
            }
        }
        components.iter().collect()
    }

    fn strip_unc(p: PathBuf) -> PathBuf {
        let p_str = p.to_string_lossy();
        if let Some(unc_rest) = p_str.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{}", unc_rest))
        } else if let Some(stripped) = p_str.strip_prefix(r"\\?\") {
            PathBuf::from(stripped)
        } else {
            p
        }
    }

    if user_path.contains('\0') {
        return Err(AppError::Forbidden("Null byte detected in path".to_string()));
    }

    let components_match = |a: &std::path::Component<'_>, b: &std::path::Component<'_>| -> bool {
        #[cfg(windows)]
        {
            match (a, b) {
                (std::path::Component::Normal(sa), std::path::Component::Normal(sb)) => {
                    sa.to_string_lossy().eq_ignore_ascii_case(&sb.to_string_lossy())
                }
                _ => a == b,
            }
        }
        #[cfg(not(windows))]
        {
            a == b
        }
    };

    let is_within_base = |candidate: &Path, base: &Path| -> bool {
        let base_comps: Vec<_> = base.components().collect();
        let cand_comps: Vec<_> = candidate.components().collect();
        cand_comps.len() >= base_comps.len()
            && cand_comps
                .iter()
                .zip(&base_comps)
                .all(|(a, b)| components_match(a, b))
    };

    // 🛡️ [Traversal Hardening] Canonicalize the base directory (which must exist)
    let base_abs = strip_unc(base_raw.canonicalize().unwrap_or_else(|_| normalize(&base_raw)));

    // Reject alternate-drive or UNC Windows paths BEFORE probing disk
    let raw_user_p = Path::new(user_path);
    let user_p = normalize(raw_user_p);
    let has_prefix = raw_user_p
        .components()
        .any(|c| matches!(c, std::path::Component::Prefix(_)));
    if has_prefix && !is_within_base(&user_p, &base_abs) {
        return Err(AppError::Forbidden(
            "Path traversal detected: cross-drive or UNC path outside authorized base".to_string(),
        ));
    }

    // If user_path is already absolute and within base_abs, do not strip and re-join
    let joined = if user_p.is_absolute() && is_within_base(&user_p, &base_abs) {
        user_p
    } else {
        // Strip leading path separators to ensure Path::join never replaces base_abs
        let clean_user_path = user_path.trim_start_matches(['/', '\\']);
        let candidate = normalize(&base_abs.join(clean_user_path));
        if !is_within_base(&candidate, &base_abs) {
            return Err(AppError::Forbidden(
                "Path traversal detected: outside authorized base".to_string(),
            ));
        }
        candidate
    };

    // Walk upward using symlink_metadata (does NOT follow symlinks!) so dangling symlinks are caught.
    let mut ancestor = joined.as_path();
    let mut suffix = PathBuf::new();
    while std::fs::symlink_metadata(ancestor).is_err() {
        if let Some(parent) = ancestor.parent() {
            if let Some(name) = ancestor.file_name() {
                let mut new_suffix = PathBuf::from(name);
                new_suffix.push(&suffix);
                suffix = new_suffix;
            }
            ancestor = parent;
        } else {
            break;
        }
    }

    // If the closest existing entry (or any intermediate component inside base_abs) is a dangling symlink,
    // canonicalize() will fail — fail CLOSED instead of falling back to lexical normalization!
    if let Ok(meta) = std::fs::symlink_metadata(ancestor) {
        if meta.file_type().is_symlink() && ancestor.canonicalize().is_err() {
            return Err(AppError::Forbidden(
                "Path traversal detected: dangling symlink inside workspace path".to_string(),
            ));
        }
    }

    // Canonicalize the closest existing ancestor to resolve physical symlink destinations.
    // Fail CLOSED if an existing entry cannot be canonicalized (dangling symlink, broken junction, permissions).
    let canonical_ancestor = if std::fs::symlink_metadata(ancestor).is_ok() {
        let canon = ancestor.canonicalize().map_err(|_| {
            AppError::Forbidden(
                "Path traversal detected: ancestor path could not be safely canonicalized".to_string(),
            )
        })?;
        strip_unc(canon)
    } else {
        strip_unc(normalize(ancestor))
    };
    let resolved_path = canonical_ancestor.join(suffix);
    let result = normalize(&resolved_path);

    // Component-wise containment check (H44)
    if !is_within_base(&result, &base_abs) {
        return Err(AppError::Forbidden("Path traversal detected: outside authorized base".to_string()));
    }

    Ok(SafePath(result))
}

/// Canonical credential/secret path classifier shared across all filesystem, codebase,
/// and grep tools. Allows legitimate engine source files (`tokenizer.rs`, `secret_redactor.rs`,
/// `key.rs`, `.env.example`, `.env.schema`) while blocking real secret files and databases.
pub fn is_prohibited_secret_path(path_str: &str) -> bool {
    let norm = path_str.replace('\\', "/").to_lowercase();
    let file_name = norm.rsplit('/').next().unwrap_or(&norm);

    // Public non-secret templates are explicitly readable
    if matches!(file_name, ".env.example" | ".env.schema" | ".env.template") {
        return false;
    }

    if crate::adapter::worktree::WorktreeSandbox::is_sensitive_snapshot_path(&norm) {
        return true;
    }

    file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.starts_with(".env_")
        || file_name == ".npmrc"
        || file_name == ".netrc"
        || norm.ends_with(".aws/credentials")
        || norm.contains("/.aws/credentials")
        || file_name == "credentials.json"
        || file_name == "token.json"
        || file_name == "secrets.json"
        || file_name == "client_secret.json"
        || file_name.starts_with("id_rsa")
        || file_name.starts_with("id_ed25519")
        || file_name.starts_with("id_ecdsa")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || file_name.ends_with(".jks")
        || file_name.ends_with(".db")
        || file_name.ends_with(".db-wal")
        || file_name.ends_with(".db-shm")
        || file_name.ends_with(".sqlite")
        || file_name.ends_with(".sqlite3")
}

// Metadata: [security_path]
