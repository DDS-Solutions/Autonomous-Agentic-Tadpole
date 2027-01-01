//! @docs ARCHITECTURE:Security
//!
//! ### AI Assist Note
//! **ID Sanitization & Secret/PII Redaction**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `security_redact`.
//! - **Telemetry Link**: Search `[security_redact]` in tracing logs.

/// Strictly sanitizes a string to be used as a filename or ID.
pub fn sanitize_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

/// Redacts sensitive information from strings.
pub fn redact_secrets(input: &str) -> String {
    use once_cell::sync::Lazy;
    use regex::{Regex, RegexSet};

    struct RedactionRule {
        raw: &'static str,
        replacement: &'static str,
    }

    static PATTERNS: Lazy<(RegexSet, Vec<(Regex, &'static str)>)> = Lazy::new(|| {
        let rules = vec![
            RedactionRule { raw: r"(?i)bearer\s+[a-zA-Z0-9\-\._~+/]+=*", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)authorization:\s*[^\s,]+", replacement: "[REDACTED]" },
            RedactionRule { raw: r#"(?i)("?(?:neural_token|access_token|refresh_token|api_key|secret|password|token|key|credential)"?\s*[:=]\s*)(["'])(?:\\.|[^"'])*(["'])"#, replacement: r#"$1$2[REDACTED]$3"# },
            RedactionRule { raw: r"(?i)\beyJ[a-zA-Z0-9_\-]{10,}\.[a-zA-Z0-9_\-]{10,}\.[a-zA-Z0-9_\-]{10,}\b", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)sk-[a-zA-Z0-9]{20,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)sk-(?:ant|proj|svcacct|admin)-[a-zA-Z0-9_\-]{20,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)x-api-key\s*:\s*[^\s,]+", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)\b(?:neural_token|access_token|refresh_token|[a-zA-Z0-9_]*(?:_api_key|_token|_secret))\b\s*[:=]\s*\S+", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)AIza[0-9A-Za-z_-]{30,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)gsk_[a-zA-Z0-9]{20,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)hf_[a-zA-Z0-9]{20,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)gh[pousr]_[a-zA-Z0-9]{30,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)github_pat_[a-zA-Z0-9_]{22,}", replacement: "[REDACTED]" },
            RedactionRule { raw: r"(?i)AKIA[0-9A-Z]{16}", replacement: "[REDACTED]" },
        ];
        let raw_patterns: Vec<&str> = rules.iter().map(|r| r.raw).collect();
        let set = RegexSet::new(&raw_patterns).expect("Security patterns must be valid regex.");
        let compiled: Vec<(Regex, &'static str)> = rules.iter().map(|r| {
            (Regex::new(r.raw).expect("Individual pattern must compile"), r.replacement)
        }).collect();
        (set, compiled)
    });

    let mut output = input.to_string();
    let (set, compiled) = &*PATTERNS;

    if set.is_match(&output) {
        for (idx, (re, replacement)) in compiled.iter().enumerate() {
            if set.matches(&output).matched(idx) {
                output = re.replace_all(&output, *replacement).to_string();
            }
        }
    }
    output
}

// Metadata: [security_redact]
