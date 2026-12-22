//! @docs ARCHITECTURE:Infrastructure:Sandboxing
//!
//! ### AI Assist Note
//! **Git Worktree Sandbox Adapter**: Provides lightweight, isolated workspace
//! environments for agent coding and refactoring tasks. Isolates disk mutations
//! in temporary worktrees (`.tmp/worktrees/<task_id>`), supports secret/size-gated
//! snapshot commits, base-ref unified diffs, and serialized atomic merges into `HEAD`.
//!
//! ### 🔍 Debugging & Observability
//! - **Telemetry Link**: Search `[worktree]` in tracing logs.
//! - **Failure Path**: Git command failure, dirty main repo (409), merge conflict (409),
//!   invalid task ID characters, or sensitive/oversized file staging block.
//! - **Trace Scope**: `server-rs::adapter::worktree`

use crate::error::AppError;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use tracing::{error, info, warn};

/// Maximum single file size (2 MiB) allowed in an automated worktree snapshot commit.
pub const MAX_WORKTREE_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum byte length stored for the DB diff preview.
pub const MAX_WORKTREE_DIFF_PREVIEW_BYTES: usize = 128 * 1024;

/// Summary statistics produced by `WorktreeSandbox::commit_snapshot`.
#[derive(Debug, Clone)]
pub struct WorktreeSnapshotStats {
    pub files_changed: usize,
    pub additions: usize,
    pub deletions: usize,
    pub diff_hash: String,
    pub diff_preview: String,
}

/// An isolated Git worktree sandbox for agent-driven code operations.
#[derive(Debug, Clone)]
pub struct WorktreeSandbox {
    pub repo_root: PathBuf,
    pub worktree_path: PathBuf,
    pub branch_name: String,
    pub base_ref: String,
    pub git_bin: PathBuf,
}

impl WorktreeSandbox {
    fn resolve_git(git_bin: Option<PathBuf>) -> PathBuf {
        git_bin.unwrap_or_else(|| PathBuf::from("git"))
    }

    /// Creates a new isolated Git worktree under `.tmp/worktrees/<task_id>` using default `git`.
    #[allow(dead_code)]
    pub fn create(repo_root: &Path, task_id: &str) -> Result<Self, AppError> {
        Self::create_with_git(repo_root, task_id, None)
    }

    /// Creates a new isolated Git worktree under `.tmp/worktrees/<task_id>` using an explicit Git binary path.
    pub fn create_with_git(
        repo_root: &Path,
        task_id: &str,
        git_bin: Option<PathBuf>,
    ) -> Result<Self, AppError> {
        if task_id.is_empty()
            || task_id.len() > 128
            || !task_id
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(AppError::BadRequest(format!(
                "Invalid task_id '{}': only alphanumeric, hyphen, and underscore characters are allowed",
                task_id
            )));
        }

        let git = Self::resolve_git(git_bin);
        let head_out = Command::new(&git)
            .current_dir(repo_root)
            .args(["rev-parse", "HEAD"])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("Failed to execute git rev-parse HEAD: {}", e)))?;
        if !head_out.status.success() {
            let stderr = String::from_utf8_lossy(&head_out.stderr);
            return Err(AppError::BadRequest(format!(
                "Workspace '{}' is not a valid Git repository with commits: {}",
                repo_root.display(),
                stderr.trim()
            )));
        }
        let base_ref = String::from_utf8_lossy(&head_out.stdout).trim().to_string();

        let branch_name = format!("agent-worktree-{}", task_id);
        let worktree_path = repo_root.join(".tmp").join("worktrees").join(task_id);

        if let Some(parent) = worktree_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                AppError::InternalServerError(format!(
                    "Failed to create worktree parent directory: {}",
                    e
                ))
            })?;
        }

        info!(
            "🌳 [worktree] Creating isolated sandbox at '{}' on branch '{}' (base {})",
            worktree_path.display(),
            branch_name,
            &base_ref[..base_ref.len().min(8)]
        );

        let output = Command::new(&git)
            .current_dir(repo_root)
            .args([
                "worktree",
                "add",
                "-b",
                &branch_name,
                worktree_path.to_str().unwrap_or_default(),
                "HEAD",
            ])
            .output()
            .map_err(|e| {
                AppError::InternalServerError(format!("Failed to execute 'git worktree add': {}", e))
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            error!("🚨 [worktree] 'git worktree add' failed: {}", stderr);
            return Err(AppError::InternalServerError(format!(
                "git worktree add failed: {}",
                stderr.trim()
            )));
        }

        Ok(Self {
            repo_root: repo_root.to_path_buf(),
            worktree_path,
            branch_name,
            base_ref,
            git_bin: git,
        })
    }

    /// Returns true if a relative path matches a forbidden secret/credential pattern.
    pub fn is_sensitive_snapshot_path(rel_path: &str) -> bool {
        let norm = rel_path.replace('\\', "/").to_lowercase();
        let file_name = norm.rsplit('/').next().unwrap_or(&norm);
        file_name == ".env"
            || file_name.starts_with(".env.")
            || file_name.ends_with(".pem")
            || file_name.ends_with(".key")
            || file_name == "credentials.json"
            || file_name == "token.json"
            || norm.contains("/.env")
    }

    /// Commits all tracked and untracked changes inside the worktree after enforcing
    /// secret-file and file-size gates, returning unified diff stats & SHA-256 hash.
    pub fn commit_snapshot(&self, message: &str) -> Result<WorktreeSnapshotStats, AppError> {
        let status_out = Command::new(&self.git_bin)
            .current_dir(&self.worktree_path)
            .args(["status", "--porcelain", "-uall"])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git status failed: {}", e)))?;
        if !status_out.status.success() {
            return Err(AppError::InternalServerError(format!(
                "git status failed: {}",
                String::from_utf8_lossy(&status_out.stderr).trim()
            )));
        }

        let status_text = String::from_utf8_lossy(&status_out.stdout);
        let changed_paths: Vec<String> = status_text
            .lines()
            .filter_map(|line| {
                if line.len() < 4 {
                    return None;
                }
                let raw = line[3..].trim();
                let target = raw.split(" -> ").last().unwrap_or(raw).trim_matches('"');
                if target.is_empty() {
                    None
                } else {
                    Some(target.to_string())
                }
            })
            .collect();

        if changed_paths.is_empty() {
            return Ok(WorktreeSnapshotStats {
                files_changed: 0,
                additions: 0,
                deletions: 0,
                diff_hash: hex::encode(Sha256::digest(b"")),
                diff_preview: String::new(),
            });
        }

        // Security & hygiene gate BEFORE `git add -A`
        for rel in &changed_paths {
            if Self::is_sensitive_snapshot_path(rel) {
                return Err(AppError::Forbidden(format!(
                    "Worktree snapshot blocked: sensitive file '{}' cannot be committed into a merge proposal",
                    rel
                )));
            }
            let full_path = self.worktree_path.join(rel);
            if let Ok(meta) = std::fs::metadata(&full_path) {
                if meta.is_file() && meta.len() > MAX_WORKTREE_FILE_BYTES {
                    return Err(AppError::BadRequest(format!(
                        "Worktree snapshot blocked: file '{}' ({} bytes) exceeds 2 MiB limit",
                        rel,
                        meta.len()
                    )));
                }
            }
        }

        let add_out = Command::new(&self.git_bin)
            .current_dir(&self.worktree_path)
            .args(["add", "-A"])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git add failed: {}", e)))?;
        if !add_out.status.success() {
            return Err(AppError::InternalServerError(format!(
                "git add failed: {}",
                String::from_utf8_lossy(&add_out.stderr).trim()
            )));
        }

        let commit_out = Command::new(&self.git_bin)
            .current_dir(&self.worktree_path)
            .env("GIT_AUTHOR_NAME", "Tadpole OS Agent")
            .env("GIT_AUTHOR_EMAIL", "agent@tadpole.os")
            .env("GIT_COMMITTER_NAME", "Tadpole OS Agent")
            .env("GIT_COMMITTER_EMAIL", "agent@tadpole.os")
            .args(["commit", "--no-verify", "--no-gpg-sign", "-m", message])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git commit failed: {}", e)))?;
        if !commit_out.status.success() {
            return Err(AppError::InternalServerError(format!(
                "git commit failed: {}",
                String::from_utf8_lossy(&commit_out.stderr).trim()
            )));
        }

        let full_diff = self.diff_against_base()?;
        let diff_hash = hex::encode(Sha256::digest(full_diff.as_bytes()));

        let mut additions = 0usize;
        let mut deletions = 0usize;
        for line in full_diff.lines() {
            if line.starts_with('+') && !line.starts_with("+++") {
                additions += 1;
            } else if line.starts_with('-') && !line.starts_with("---") {
                deletions += 1;
            }
        }

        let diff_preview = if full_diff.len() <= MAX_WORKTREE_DIFF_PREVIEW_BYTES {
            full_diff
        } else {
            let mut end = MAX_WORKTREE_DIFF_PREVIEW_BYTES;
            while end > 0 && !full_diff.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}\n... [DIFF TRUNCATED]", &full_diff[..end])
        };

        Ok(WorktreeSnapshotStats {
            files_changed: changed_paths.len(),
            additions,
            deletions,
            diff_hash,
            diff_preview,
        })
    }

    /// Computes the uncommitted git diff of changes made inside the sandbox.
    #[allow(dead_code)]
    pub fn diff(&self) -> Result<String, AppError> {
        let output = Command::new(&self.git_bin)
            .current_dir(&self.worktree_path)
            .args(["diff", "HEAD"])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("Failed to run 'git diff': {}", e)))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AppError::InternalServerError(format!(
                "git diff failed: {}",
                stderr.trim()
            )));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Computes the committed unified diff between `base_ref` and `branch_name`.
    pub fn diff_against_base(&self) -> Result<String, AppError> {
        let range = format!("{}..{}", self.base_ref, self.branch_name);
        let output = Command::new(&self.git_bin)
            .current_dir(&self.repo_root)
            .args(["diff", &range])
            .output()
            .map_err(|e| {
                AppError::InternalServerError(format!("Failed to run 'git diff {}': {}", range, e))
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AppError::InternalServerError(format!(
                "git diff {} failed: {}",
                range,
                stderr.trim()
            )));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Serialized, atomic merge of this worktree branch into `repo_root` HEAD.
    /// Rejects dirty working trees and merge conflicts with `409 Conflict` without
    /// leaving half-merged state behind.
    #[allow(dead_code)]
    pub async fn merge_into_head(
        &self,
        merge_lock: &tokio::sync::Mutex<()>,
        proposal_id: &str,
    ) -> Result<String, AppError> {
        let _guard = merge_lock.lock().await;
        self.merge_into_head_with_guard(proposal_id).await
    }

    /// Executes the atomic merge assuming the caller already holds `worktree_merge_lock`
    /// across status validation, Git merge, and DB OCC commit.
    pub async fn merge_into_head_with_guard(
        &self,
        proposal_id: &str,
    ) -> Result<String, AppError> {
        let repo_root = self.repo_root.clone();
        let worktree_path = self.worktree_path.clone();
        let branch_name = self.branch_name.clone();
        let git_bin = self.git_bin.clone();
        let proposal = proposal_id.to_string();

        tokio::task::spawn_blocking(move || {
            Self::merge_into_head_blocking(
                &repo_root,
                &worktree_path,
                &branch_name,
                &git_bin,
                &proposal,
            )
        })
        .await
        .map_err(|e| AppError::InternalServerError(format!("Worktree merge worker panicked: {}", e)))?
    }

    fn merge_into_head_blocking(
        repo_root: &Path,
        worktree_path: &Path,
        branch_name: &str,
        git_bin: &Path,
        proposal_id: &str,
    ) -> Result<String, AppError> {
        // 1. Refuse dirty main working tree (ignore `.tmp/` untracked worktree directory itself)
        let status_out = Command::new(git_bin)
            .current_dir(repo_root)
            .args(["status", "--porcelain", "--untracked-files=no"])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git status failed: {}", e)))?;
        if !status_out.status.success() {
            return Err(AppError::InternalServerError(format!(
                "git status failed: {}",
                String::from_utf8_lossy(&status_out.stderr).trim()
            )));
        }
        if !String::from_utf8_lossy(&status_out.stdout).trim().is_empty() {
            return Err(AppError::Conflict(
                "Main repository working tree has uncommitted tracked changes; commit or stash before merging worktree proposal.".to_string(),
            ));
        }

        // 2. Non-destructive conflict check via `git merge-tree --write-tree` (with fallback for older Git)
        let probe = Command::new(git_bin)
            .current_dir(repo_root)
            .args(["merge-tree", "--write-tree", "HEAD", branch_name])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git merge-tree failed: {}", e)))?;

        match probe.status.code() {
            Some(0) => {}
            Some(1) => {
                return Err(AppError::Conflict(format!(
                    "Merge conflict detected between HEAD and branch '{}': {}",
                    branch_name,
                    String::from_utf8_lossy(&probe.stdout).trim()
                )));
            }
            Some(129) => {
                // Older Git lacking `--write-tree`: perform dry-run merge and immediately abort
                let dry = Command::new(git_bin)
                    .current_dir(repo_root)
                    .env("GIT_AUTHOR_NAME", "Tadpole OS Merge Gate")
                    .env("GIT_AUTHOR_EMAIL", "merge-gate@tadpole.os")
                    .env("GIT_COMMITTER_NAME", "Tadpole OS Merge Gate")
                    .env("GIT_COMMITTER_EMAIL", "merge-gate@tadpole.os")
                    .args(["merge", "--no-commit", "--no-ff", branch_name])
                    .output()
                    .map_err(|e| AppError::InternalServerError(format!("Fallback dry-run merge failed: {}", e)))?;
                let _ = Command::new(git_bin)
                    .current_dir(repo_root)
                    .args(["merge", "--abort"])
                    .output();
                if !dry.status.success() {
                    return Err(AppError::Conflict(format!(
                        "Merge conflict detected between HEAD and branch '{}'",
                        branch_name
                    )));
                }
            }
            _ => {
                return Err(AppError::InternalServerError(format!(
                    "git merge-tree probe failed: {}",
                    String::from_utf8_lossy(&probe.stderr).trim()
                )));
            }
        }

        // 3. Execute atomic merge commit
        let merge_msg = format!("Merge Tadpole worktree proposal {}", proposal_id);
        let merge_out = Command::new(git_bin)
            .current_dir(repo_root)
            .env("GIT_AUTHOR_NAME", "Tadpole OS Merge Gate")
            .env("GIT_AUTHOR_EMAIL", "merge-gate@tadpole.os")
            .env("GIT_COMMITTER_NAME", "Tadpole OS Merge Gate")
            .env("GIT_COMMITTER_EMAIL", "merge-gate@tadpole.os")
            .args(["merge", "--no-ff", "--no-verify", "--no-gpg-sign", "-m", &merge_msg, branch_name])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git merge failed: {}", e)))?;

        if !merge_out.status.success() {
            let _ = Command::new(git_bin)
                .current_dir(repo_root)
                .args(["merge", "--abort"])
                .output();
            return Err(AppError::Conflict(format!(
                "Merge into HEAD failed: {}",
                String::from_utf8_lossy(&merge_out.stderr).trim()
            )));
        }

        let rev_out = Command::new(git_bin)
            .current_dir(repo_root)
            .args(["rev-parse", "HEAD"])
            .output()
            .map_err(|e| AppError::InternalServerError(format!("git rev-parse HEAD failed: {}", e)))?;
        let merged_commit = String::from_utf8_lossy(&rev_out.stdout).trim().to_string();

        // 4. Clean up worktree and temporary branch after successful merge
        Self::cleanup_paths(repo_root, worktree_path, branch_name, Some(git_bin));

        Ok(merged_commit)
    }

    /// Safely resolves a subpath within the isolated worktree directory.
    #[allow(dead_code)]
    pub fn get_path(&self, relative_path: &str) -> Result<PathBuf, AppError> {
        let clean = relative_path
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_string();
        if clean.contains("..") {
            return Err(AppError::BadRequest(
                "Path traversal '..' prohibited in worktree sandbox".into(),
            ));
        }
        Ok(self.worktree_path.join(clean))
    }

    /// Static helper to remove a persisted worktree directory and delete its branch.
    pub fn cleanup_paths(
        repo_root: &Path,
        worktree_path: &Path,
        branch_name: &str,
        git_bin: Option<&Path>,
    ) {
        let git = git_bin
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("git"));

        info!(
            "🧹 [worktree] Cleaning up sandbox at '{}' (branch '{}')",
            worktree_path.display(),
            branch_name
        );

        let remove_output = Command::new(&git)
            .current_dir(repo_root)
            .args([
                "worktree",
                "remove",
                "--force",
                worktree_path.to_str().unwrap_or_default(),
            ])
            .output();

        if let Err(e) = remove_output {
            warn!("⚠️ [worktree] Error executing 'git worktree remove': {}", e);
        }

        if worktree_path.exists() {
            let _ = std::fs::remove_dir_all(worktree_path);
        }

        let _ = Command::new(&git)
            .current_dir(repo_root)
            .args(["worktree", "prune"])
            .output();

        let branch_output = Command::new(&git)
            .current_dir(repo_root)
            .args(["branch", "-D", branch_name])
            .output();

        if let Err(e) = branch_output {
            warn!("⚠️ [worktree] Error executing 'git branch -D': {}", e);
        }
    }

    /// Forcefully removes the worktree and cleans up the temporary branch.
    pub fn cleanup(self) -> Result<(), AppError> {
        Self::cleanup_paths(
            &self.repo_root,
            &self.worktree_path,
            &self.branch_name,
            Some(&self.git_bin),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn init_mock_git_repo(dir: &Path) {
        let _ = Command::new("git").current_dir(dir).args(["init"]).output();
        let _ = Command::new("git")
            .current_dir(dir)
            .args(["config", "user.name", "Tadpole"])
            .output();
        let _ = Command::new("git")
            .current_dir(dir)
            .args(["config", "user.email", "agent@tadpole.os"])
            .output();

        let main_file = dir.join("main.rs");
        let _ = std::fs::write(&main_file, "fn main() { println!(\"original\"); }\n");
        let _ = Command::new("git")
            .current_dir(dir)
            .args(["add", "."])
            .output();
        let _ = Command::new("git")
            .current_dir(dir)
            .args(["commit", "-m", "Initial commit"])
            .output();
    }

    #[test]
    fn test_worktree_task_id_validation() {
        let temp_dir = TempDir::new().unwrap();
        let err_traversal = WorktreeSandbox::create(temp_dir.path(), "../escape");
        assert!(err_traversal.is_err());

        let err_special = WorktreeSandbox::create(temp_dir.path(), "task;rm -rf /");
        assert!(err_special.is_err());
    }

    #[tokio::test]
    async fn test_worktree_snapshot_merge_and_conflict_gates() {
        let temp_dir = TempDir::new().unwrap();
        init_mock_git_repo(temp_dir.path());
        let merge_lock = tokio::sync::Mutex::new(());

        // 1. Happy path: tracked + untracked file committed and merged cleanly
        let sandbox = WorktreeSandbox::create(temp_dir.path(), "task-happy").unwrap();
        std::fs::write(
            sandbox.get_path("main.rs").unwrap(),
            "fn main() { println!(\"isolated_agent_edit\"); }\n",
        )
        .unwrap();
        std::fs::write(sandbox.get_path("new_helper.rs").unwrap(), "pub fn hi() {}\n").unwrap();

        let stats = sandbox.commit_snapshot("Agent isolated edit").unwrap();
        assert_eq!(stats.files_changed, 2);
        assert!(stats.additions >= 2);
        assert!(stats.diff_preview.contains("isolated_agent_edit"));
        assert!(stats.diff_preview.contains("new_helper.rs"));

        // Main repo untouched until merge
        let pre_merge = std::fs::read_to_string(temp_dir.path().join("main.rs")).unwrap();
        assert!(pre_merge.contains("original"));

        // 2. Dirty main repo must return 409 Conflict
        std::fs::write(temp_dir.path().join("main.rs"), "dirty uncommitted\n").unwrap();
        let dirty_err = sandbox
            .merge_into_head(&merge_lock, "prop-1")
            .await
            .expect_err("Dirty main working tree must fail with 409 Conflict");
        assert!(matches!(dirty_err, AppError::Conflict(_)));

        // Restore main working tree and merge cleanly
        let _ = Command::new("git")
            .current_dir(temp_dir.path())
            .args(["checkout", "--", "main.rs"])
            .output();
        let merged_sha = sandbox
            .merge_into_head(&merge_lock, "prop-1")
            .await
            .expect("Clean merge must succeed");
        assert!(!merged_sha.is_empty());

        let post_merge = std::fs::read_to_string(temp_dir.path().join("main.rs")).unwrap();
        assert!(post_merge.contains("isolated_agent_edit"));
        assert!(temp_dir.path().join("new_helper.rs").exists());

        // 3. Sensitive file (.env) refusal
        let secret_sb = WorktreeSandbox::create(temp_dir.path(), "task-secret").unwrap();
        std::fs::write(secret_sb.get_path(".env").unwrap(), "API_KEY=secret").unwrap();
        let sec_err = secret_sb
            .commit_snapshot("Should fail")
            .expect_err("Sensitive .env file must be blocked");
        assert!(matches!(sec_err, AppError::Forbidden(_)));
        secret_sb.cleanup().unwrap();

        // 4. Conflicting branch returns 409 Conflict
        let conflict_sb = WorktreeSandbox::create(temp_dir.path(), "task-conflict").unwrap();
        std::fs::write(conflict_sb.get_path("main.rs").unwrap(), "branch A\n").unwrap();
        conflict_sb.commit_snapshot("Branch A change").unwrap();

        std::fs::write(temp_dir.path().join("main.rs"), "main B\n").unwrap();
        let _ = Command::new("git")
            .current_dir(temp_dir.path())
            .args(["commit", "-am", "Main B change"])
            .output();

        let conflict_err = conflict_sb
            .merge_into_head(&merge_lock, "prop-conflict")
            .await
            .expect_err("Conflicting merge must return 409 Conflict");
        assert!(matches!(conflict_err, AppError::Conflict(_)));
        conflict_sb.cleanup().unwrap();
    }
}

// Metadata: [worktree]
