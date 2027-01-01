//! @docs ARCHITECTURE:Security
//!
//! ### AI Assist Note
//! **Zero-Trust Shell & MCP Command Validation**.
//!
//! ### 🔍 Debugging & Observability
//! - **Failure Path**: Runtime error or invariant violation in `security_shell`.
//! - **Telemetry Link**: Search `[security_shell]` in tracing logs.

use crate::error::AppError;

/// Quote-aware tokenizer that strips outer single/double quotes and rejects unmatched quotes
/// as well as shell escape obfuscation (`\` in POSIX `sh -c`, `^` in Windows `cmd`).
pub(super) fn tokenize_shell_command(command: &str) -> Result<Vec<String>, AppError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = command.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            '\\' if !in_single && !in_double => {
                return Err(AppError::Forbidden(
                    "Unquoted backslash escape prohibited in shell command".to_string(),
                ));
            }
            '^' if !in_single && !in_double => {
                return Err(AppError::Forbidden(
                    "Unquoted caret escape prohibited in shell command".to_string(),
                ));
            }
            '\\' if in_double => {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err(AppError::Forbidden("Unterminated escape in command".to_string()));
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }

    if in_single || in_double {
        return Err(AppError::Forbidden("Unmatched quote detected in command".to_string()));
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    Ok(tokens)
}

/// Checks a single CLI argument for interpreter escape-hatch flags, including
/// combined short-flag bundles (e.g., `python -ic`, `node -pe`) and `=` long forms.
fn validate_binary_arg(lower_bin: &str, lower_arg: &str) -> Result<(), AppError> {
    let is_short_flag_bundle =
        lower_arg.starts_with('-') && !lower_arg.starts_with("--") && lower_arg.len() > 1;

    match lower_bin {
        "python" | "python3" | "py" => {
            if lower_arg == "-"
                || lower_arg == "--command"
                || lower_arg.starts_with("--command=")
                || (is_short_flag_bundle
                    && lower_arg[1..].chars().any(|c| c == 'c' || c == 'm' || c == 'i'))
            {
                return Err(AppError::Forbidden(
                    "Arbitrary code execution flag detected in python argument".to_string(),
                ));
            }
        }
        "node" => {
            if lower_arg == "-"
                || lower_arg == "--eval"
                || lower_arg.starts_with("--eval=")
                || lower_arg == "--print"
                || lower_arg.starts_with("--print=")
                || lower_arg == "--require"
                || lower_arg.starts_with("--require=")
                || lower_arg == "--import"
                || lower_arg.starts_with("--import=")
                || lower_arg == "--loader"
                || lower_arg.starts_with("--loader=")
                || lower_arg == "--experimental-loader"
                || lower_arg.starts_with("--experimental-loader=")
                || lower_arg == "--run"
                || lower_arg.starts_with("--run=")
                || lower_arg == "--env-file"
                || lower_arg.starts_with("--env-file=")
                || lower_arg == "--env-file-if-exists"
                || lower_arg.starts_with("--env-file-if-exists=")
                || (is_short_flag_bundle
                    && lower_arg[1..]
                        .chars()
                        .any(|c| c == 'e' || c == 'p' || c == 'r' || c == 'i'))
            {
                return Err(AppError::Forbidden(
                    "Arbitrary code execution or secret-loading flag detected in node argument".to_string(),
                ));
            }
        }
        "npm" => {
            if matches!(
                lower_arg,
                "exec"
                    | "x"
                    | "run"
                    | "run-script"
                    | "rum"
                    | "urn"
                    | "init"
                    | "create"
                    | "install"
                    | "i"
                    | "it"
                    | "ci"
                    | "publish"
                    | "start"
                    | "stop"
                    | "restart"
                    | "rebuild"
                    | "rb"
                    | "pack"
                    | "version"
                    | "config"
                    | "explore"
                    | "add"
                    | "update"
                    | "up"
                    | "link"
                    | "set-script"
                    | "pkg"
                    | "c"
                    | "rm"
                    | "r"
                    | "un"
                    | "uninstall"
            ) || lower_arg.starts_with("--script-shell")
                || lower_arg.starts_with("--userconfig")
                || lower_arg.starts_with("--globalconfig")
                || lower_arg.starts_with("--prefix")
            {
                return Err(AppError::Forbidden(
                    "Dangerous npm subcommand or config flag prohibited in command".to_string(),
                ));
            }
        }
        "cargo" => {
            if matches!(lower_arg, "run" | "install" | "publish" | "login")
                || lower_arg == "--config"
                || lower_arg.starts_with("--config=")
                || lower_arg == "-z"
                || lower_arg.starts_with("-z")
                || lower_arg.contains("rustc-wrapper")
                || lower_arg.contains("rustc_wrapper")
            {
                return Err(AppError::Forbidden(
                    "Dangerous cargo subcommand or configuration override flag detected".to_string(),
                ));
            }
        }
        "rustc" => {
            if lower_arg == "-z"
                || lower_arg.starts_with("-z")
                || lower_arg.starts_with('@')
            {
                return Err(AppError::Forbidden(
                    "Dangerous rustc compiler flag detected".to_string(),
                ));
            }
        }
        "git" => {
            if lower_arg == "config"
                || lower_arg == "difftool"
                || lower_arg == "mergetool"
                || lower_arg == "rebase"
                || lower_arg == "bisect"
                || lower_arg == "-c"
                || lower_arg.starts_with("-c")
                || lower_arg == "-x"
                || lower_arg == "-u"
                || lower_arg == "--exec"
                || lower_arg.starts_with("--exec=")
                || lower_arg == "--template"
                || lower_arg.starts_with("--template=")
                || lower_arg == "--config"
                || lower_arg.starts_with("--config=")
                || lower_arg == "--config-env"
                || lower_arg.starts_with("--config-env=")
                || lower_arg == "--upload-pack"
                || lower_arg.starts_with("--upload-pack=")
                || lower_arg == "--receive-pack"
                || lower_arg.starts_with("--receive-pack=")
                || lower_arg == "--exec-path"
                || lower_arg.starts_with("--exec-path=")
                || lower_arg == "--git-dir"
                || lower_arg.starts_with("--git-dir=")
                || lower_arg == "--work-tree"
                || lower_arg.starts_with("--work-tree=")
                || lower_arg == "--extcmd"
                || lower_arg.starts_with("--extcmd=")
                || lower_arg.contains("alias.")
                || lower_arg.contains('!')
            {
                return Err(AppError::Forbidden(
                    "Dangerous git configuration, repository redirect, or alias flag detected".to_string(),
                ));
            }
        }
        "find"
            if matches!(
                lower_arg,
                "-exec"
                    | "-execdir"
                    | "-ok"
                    | "-okdir"
                    | "-delete"
                    | "-fprint"
                    | "-fprint0"
                    | "-fprintf"
                    | "-fls"
            ) =>
        {
            return Err(AppError::Forbidden(
                "Arbitrary execution or file-write flag detected in find argument".to_string(),
            ));
        }
        _ => {}
    }

    Ok(())
}

/// Checks whether a path or flag-value filename references a secret `.env*` file.
pub(super) fn is_secret_env_file(path_like: &str) -> bool {
    let trimmed = path_like.trim_matches(|c| c == '"' || c == '\'');
    let file_name = trimmed.rsplit('/').next().unwrap_or(trimmed);
    if file_name == ".env" {
        return true;
    }
    if (file_name.starts_with(".env.") || file_name.starts_with(".env_"))
        && file_name != ".env.example"
        && file_name != ".env.schema"
    {
        return true;
    }
    false
}

/// Validates a shell command against a ZERO-TRUST whitelist using tokenized arguments.
/// 
/// ### 🛡️ SEC-03: Tokenized Validation
/// Accepts a binary and an array of arguments to prevent shell meta-character 
/// injection. Validates each token individually against a whitelist.
pub fn validate_tokenized_command(bin: &str, args: &[String]) -> Result<(), AppError> {
    let lower_bin = bin.to_lowercase();

    if bin.contains('\n') || bin.contains('\r') || bin.contains('\0') {
        return Err(AppError::Forbidden("Binary contains control character or null byte".to_string()));
    }

    // 1. Whitelist of Allowed Base Binaries
    let allowed_binaries = [
        "ls", "cd", "pwd", "cat", "echo", "grep", "find",
        "cargo", "npm", "git", "python", "python3", "node", "rustc",
        "mkdir", "cp", "mv", "touch", "test",
    ];

    if !allowed_binaries.contains(&lower_bin.as_str()) {
        return Err(AppError::Forbidden(format!("Binary '{}' is not in the authorized whitelist", bin)));
    }

    // 2. Scan arguments for dangerous patterns and sensitive/system paths
    let dangerous_patterns = ["$(", "`", "${", "|", ">", "<", ";", "&", "\n", "\r", "\0"];
    let restricted_paths = [
        "/etc",
        "/root",
        "/var",
        "/bin",
        "/usr",
        "/tmp",
        "/proc",
        "/sys",
        "c:/windows",
        "c:/users",
        ".ssh",
        "id_rsa",
        "id_ed25519",
        "id_ecdsa",
        "credentials.json",
        "token.json",
        ".aws/credentials",
        ".npmrc",
        ".netrc",
    ];

    for arg in args {
        let stripped_arg = arg.trim_matches(|c| c == '"' || c == '\'');
        let lower_arg = stripped_arg.to_lowercase();
        let normalized_arg = lower_arg.replace('\\', "/");

        if arg.starts_with("\\-") || arg.starts_with("^-") {
            return Err(AppError::Forbidden(format!(
                "Shell escape obfuscation detected in argument: {}",
                arg
            )));
        }

        // Block meta-characters even in arguments (defense in depth)
        for pattern in dangerous_patterns {
            if lower_arg.contains(pattern) {
                return Err(AppError::Forbidden(format!("Dangerous meta-character '{}' detected in argument: {}", pattern, arg)));
            }
        }

        // Block absolute Windows drive-letter paths (e.g., C:/..., D:/...) in shell arguments
        let check_drive = |candidate: &str| -> bool {
            let bytes = candidate.as_bytes();
            bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
        };
        let value_part = normalized_arg
            .split_once('=')
            .map(|(_, v)| v.trim_matches(|c| c == '"' || c == '\''))
            .unwrap_or(&normalized_arg);
        if check_drive(&normalized_arg) || check_drive(value_part) {
            return Err(AppError::Forbidden(format!(
                "Absolute Windows drive path prohibited in shell argument: {}",
                arg
            )));
        }

        // Block access to system paths and secret dotfiles
        for path in restricted_paths {
            if normalized_arg.contains(path) || value_part.contains(path) {
                return Err(AppError::Forbidden(format!("Attempt to access restricted system or secret path: {}", arg)));
            }
        }
        if is_secret_env_file(&normalized_arg)
            || is_secret_env_file(value_part)
            || normalized_arg.ends_with(".pem")
            || normalized_arg.ends_with(".key")
            || value_part.ends_with(".pem")
            || value_part.ends_with(".key")
        {
            return Err(AppError::Forbidden(format!("Attempt to access secret environment or key file: {}", arg)));
        }

        // Block specific dangerous flags
        if lower_arg == "--erase" || lower_arg == "--delete" || lower_arg == "-rf" {
            return Err(AppError::Forbidden(format!("Dangerous flag detected: {}", arg)));
        }

        // Interpreter escape-hatch blocks per binary
        validate_binary_arg(&lower_bin, &lower_arg)?;
    }

    Ok(())
}

/// Validates a raw shell command string against a ZERO-TRUST whitelist using quote-aware
/// tokenization routed directly through `validate_tokenized_command`.
pub fn validate_shell_command(command: &str) -> Result<(), AppError> {
    if command.contains('\n') || command.contains('\r') || command.contains('\0') {
        return Err(AppError::Forbidden("Command separator or null byte detected".to_string()));
    }

    let lower = command.to_lowercase();

    // 1. Block Command Substitution, Piping, Redirection, and Chaining unconditionally
    if lower.contains("$(") || lower.contains('`') || lower.contains("${") {
        return Err(AppError::Forbidden("Command substitution or variable expansion detected".to_string()));
    }
    if lower.contains('|') || lower.contains('>') || lower.contains('<') || lower.contains(';') || lower.contains('&') {
        return Err(AppError::Forbidden("Piping, redirection, or multiple commands prohibited".to_string()));
    }

    // 2. Unquote tokens so quote-wrapped flags (e.g., `python "-c"`) cannot bypass validation
    let tokens = tokenize_shell_command(command)?;
    let Some((bin, args)) = tokens.split_first() else {
        return Err(AppError::Forbidden("Command cannot be empty".to_string()));
    };

    validate_tokenized_command(bin, args)
}

/// Shared Privacy Shield classifier for MCP tools across both the JSON-RPC MCP transport
/// (`agent::mcp::transport`) and the REST MCP execution endpoint (`routes::mcp`).
pub fn is_network_capable_mcp_tool(tool_name: &str) -> bool {
    let lower = tool_name.to_ascii_lowercase();
    const NETWORK_INDICATORS: &[&str] = &[
        "search",
        "fetch",
        "web",
        "http",
        "github",
        "brave",
        "openai",
        "anthropic",
        "google",
    ];
    NETWORK_INDICATORS.iter().any(|ind| lower.contains(ind))
}

// Metadata: [security_shell]
