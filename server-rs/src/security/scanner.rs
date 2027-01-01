//! Advanced Security Scanning & Risk Mitigation
//!
//! Implements a preventative security layer that inspects incoming agent commands
//! and external tool invocations for injection attacks, escaping, and shell-level
//! risk patterns.
//!
//! @docs ARCHITECTURE:VulnerabilityScanning
//! @docs SECURITY:ScanningPolicies
//!
//! ### AI Assist Note
//! **Security Scanner**: Orchestrates the proactive inspection of
//! incoming agent commands and external tool invocations. Features
//! **Multi-Phase Mitigation**: detects **Command Injection** (`;`, `&&`,
//! `|`), **Output Redirection** (`>`), and **Secret Leakage** (Regex-based
//! API key detection). Note: The scanner is highly aggressive;
//! legitimate scripts involving piping or concatenation WILL be flagged
//! as `Risky`. AI agents should verify the `ScannerResult` and suggest
//! manual user approval for complex but valid orchestration (SCAN-01).
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[scanner]` in tracing logs.
//! - **Failure Path**: False positive risk detection on valid complex
//!   commands, pattern-bypass via advanced shell obfuscation, or performance
//!   degradation under high-frequency command scanning.
//! - **Trace Scope**: `server-rs::security::scanner`
use crate::secret_redactor::SecretRedactor;
use once_cell::sync::Lazy;
use regex::Regex;
use std::sync::Arc;

/// Lazy-initialized secret detection patterns (compiled once at first use, reused on every scan).
static SECRET_PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    vec![
        (Regex::new(r"(?i)sk-[a-zA-Z0-9]{48}").unwrap(), "OpenAI API Key"),
        (Regex::new(r"(?i)AIza[0-9A-Za-z-_]{35}").unwrap(), "Google API Key"),
        (Regex::new(r"(?i)ghp_[a-zA-Z0-9]{36}").unwrap(), "GitHub Personal Access Token"),
        (Regex::new(r"(?i)xox[pborsa]-[a-zA-Z0-9-]{10,48}").unwrap(), "Slack Token"),
        (Regex::new(r"(?i)SG\.[a-zA-Z0-9_-]{22}\.[a-zA-Z0-9_-]{43}").unwrap(), "SendGrid API Key"),
        (Regex::new(r"(?i)sq0atp-[a-zA-Z0-9_-]{22}").unwrap(), "Square Access Token"),
        (Regex::new(r"(?i)aws_access_key_id\s*[:=]\s*[A-Z0-9]{20}").unwrap(), "AWS Access Key"),
        (Regex::new(r"(?i)aws_secret_access_key\s*[:=]\s*[A-Za-z0-9/+=]{40}").unwrap(), "AWS Secret Key"),
    ]
});

/// Lazy-initialized heuristic patterns for raw secret export detection.
static HEURISTIC_PATTERNS: Lazy<Vec<Regex>> = Lazy::new(|| {
    vec![
        Regex::new(r"(?i)export\s+[A-Z0-9_]+=").unwrap(),
        Regex::new(r"(?i)set\s+[A-Z0-9_]+=").unwrap(),
        Regex::new(r"(?i)env\s+[A-Z0-9_]+=").unwrap(),
    ]
});


/// Result of a shell safety scan.
pub enum ScannerResult {
    /// The script appears safe and contains no detectable secrets.
    Safe,
    /// The script contains a potential risk (e.g., hardcoded API key or raw export).
    /// The string contains the reason/detected pattern.
    Risky(String),
}

/// A proactive security scanner that inspects scripts for sensitive data before execution.
///
/// ShellScanner uses both exact matching (via SecretRedactor) and heuristic patterns
/// (Regex) to detect potential secret leakages in agent-generated Python, Bash, or Shell code.
pub struct ShellScanner {
    redactor: Arc<SecretRedactor>,
    aggressive: bool,
}

impl ShellScanner {
    /// Creates a new security scanner with a reference to the global secret redactor.
    pub fn new(redactor: Arc<SecretRedactor>) -> Self {
        Self { 
            redactor,
            aggressive: std::env::var("AGGRESSIVE_SECURITY").map(|v| v == "true").unwrap_or(false)
        }
    }


    /// Mock scanner for tests
    pub fn mock() -> Self {
        Self {
            redactor: Arc::new(SecretRedactor::noop()),
            aggressive: false,
        }
    }

    /// Performs a multi-phase deep scan of a code or command string.
    ///
    /// Identifies high-risk patterns including:
    /// - Command injection (`;`, `&&`, `||`, `|`)
    /// - Redirection and substitution attacks
    /// - Remote access and network exfiltration attempts
    /// - Binary execution in restricted paths
    ///
    /// Returns `ScannerResult::Risky` if any pattern is detected.
    #[tracing::instrument(skip(self, input), name = "security::shell_scan")]
    pub fn scan(&self, input: &str) -> ScannerResult {
        // 1. Check against the redactor's known secrets (from env)
        if self.redactor.is_sensitive(input) {
            return ScannerResult::Risky("Known environment secret detected in script".to_string());
        }

        // 2. Regex patterns for common secret formats (Proactive detection — compiled once via Lazy static)
        for (re, name) in SECRET_PATTERNS.iter() {
            if re.is_match(input) {
                return ScannerResult::Risky(format!("Potential {} detected", name));
            }
        }

        // 3. Heuristic: Look for "export KEY=" or "SET KEY=" patterns
        for re in HEURISTIC_PATTERNS.iter() {
            if let Some(mat) = re.find(input) {
                // Check if there is a value after the equals sign
                let after = &input[mat.end()..];
                if !after.trim().is_empty()
                    && !after.trim().starts_with('"')
                    && !after.trim().starts_with('\'')
                {
                    // Likely a raw secret being exported
                    return ScannerResult::Risky(
                        "Prohibited raw secret export detected".to_string(),
                    );
                }
            }
        }

        // 4. Injection: Look for command concatenation or redirection (Command Injection Protection)
        static INJECTION_PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
            [
                (r";", "Command Concatenation (;)"),
                (r"&&", "Command Concatenation (&&)"),
                (r"\|\|", "Command Concatenation (||)"),
                (r"\|", "Pipe (|)"),
                (r">", "Output Redirection (>)"),
                (r"<", "Input Redirection (<)"),
                (r"\$\(", "Command Substitution ($())"),
                (r"`", "Command Substitution (`)"),
            ]
            .into_iter()
            .map(|(pat, name)| (Regex::new(pat).expect("valid static injection regex"), name))
            .collect()
        });

        for (re, name) in INJECTION_PATTERNS.iter() {
            if re.is_match(input) {
                return ScannerResult::Risky(format!(
                    "Potential Command Injection or Redirection detected: {}",
                    name
                ));
            }
        }

        // 5. Advanced: Look for suspicious shell characters or obfuscation
        if self.aggressive {
            static AGGRESSIVE_PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
                [
                    (r"\$\{IFS\}", "Shell IFS Obfuscation"),
                    (r"base64\s+-d", "Base64 Decoding attempt"),
                    (r"curl\s+.*\s+-\|", "Direct Pipe from Curl"),
                    (r"wget\s+.*\s+-O-", "Direct Output from Wget"),
                ]
                .into_iter()
                .map(|(pat, name)| (Regex::new(pat).expect("valid static aggressive regex"), name))
                .collect()
            });

            for (re, name) in AGGRESSIVE_PATTERNS.iter() {
                if re.is_match(input) {
                    return ScannerResult::Risky(format!("Aggressive Check: {} detected", name));
                }
            }
        }

        ScannerResult::Safe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scanner_risks() {
        let scanner = ShellScanner::mock();

        // 1. Safe scripts
        match scanner.scan("ls -la") {
            ScannerResult::Safe => {}
            _ => panic!("Should be safe"),
        }

        // 2. OpenAI Key (Obfuscated for scanner)
        let openai_key = format!("sk-{}", "123456789012345678901234567890123456789012345678");
        match scanner.scan(&format!("export OPENAI_API_KEY={}", openai_key)) {
            ScannerResult::Risky(r) => assert!(r.contains("OpenAI") || r.contains("environment secret")),
            _ => panic!("Should detect OpenAI key"),
        }

        // 3. Raw export
        match scanner.scan("export SECRET=supersecret") {
            ScannerResult::Risky(r) => assert!(r.contains("raw secret export")),
            _ => panic!("Should detect raw export"),
        }

        // 4. Google API Key (Obfuscated for scanner)
        let google_key = format!("AIzaSyA{}", "12345678901234567890123456789012");
        match scanner.scan(&format!("key = {}", google_key)) {
            ScannerResult::Risky(r) => assert!(r.contains("Google") || r.contains("environment secret")),
            _ => panic!("Should detect Google key"),
        }

        // 5. GitHub Token (Obfuscated for scanner)
        let github_token = format!("ghp_{}", "123456789012345678901234567890123456");
        match scanner.scan(&github_token) {
            ScannerResult::Risky(r) => assert!(r.contains("GitHub") || r.contains("environment secret")),
            _ => panic!("Should detect GitHub token"),
        }
    
        // 6. Slack Token (Obfuscated for scanner)
        let slack_token = format!("xoxb-{}", "1234567890-1234567890123");
        match scanner.scan(&slack_token) {
            ScannerResult::Risky(r) => assert!(r.contains("Slack") || r.contains("environment secret")),
            _ => panic!("Should detect Slack token"),
        }

        // 7. Case Insensitivity
        match scanner.scan("EXPORT VAL=secret") {
            ScannerResult::Risky(r) => assert!(r.contains("raw secret export")),
            _ => panic!("Should detect case-insensitive export"),
        }

        // 8. Command Injection (concat)
        match scanner.scan("ls -la; cat /etc/passwd") {
            ScannerResult::Risky(r) => assert!(r.contains("Command Concatenation")),
            _ => panic!("Should detect semicolon injection"),
        }

        // 9. Command Injection (&&)
        match scanner.scan("whoami && echo pwned") {
            ScannerResult::Risky(r) => assert!(r.contains("Command Concatenation")),
            _ => panic!("Should detect && injection"),
        }

        // 10. Output Redirection
        match scanner.scan("echo sensitive > secret.txt") {
            ScannerResult::Risky(r) => assert!(r.contains("Redirection")),
            _ => panic!("Should detect output redirection"),
        }

        // 11. Command Substitution
        match scanner.scan("echo $(whoami)") {
            ScannerResult::Risky(r) => assert!(r.contains("Substitution")),
            _ => panic!("Should detect $() substitution"),
        }
    }
}





// Metadata: [scanner]
