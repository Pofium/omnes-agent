//! Declarative review checks (`.agents/checks/*.md`, `**/.agents/REVIEW.md`)
//! and universal `RetryConfig` (`SuccessCheck::Shell` + `on_failure` cleanup)
//! — Goose Ф-I12.1 (Apache-2.0).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Parsed declarative review check loaded from `.agents/checks/*.md` or `REVIEW.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewCheckSpec {
    pub name: String,
    pub source_path: PathBuf,
    pub model: Option<String>,
    pub turn_limit: Option<usize>,
    /// Allowlisted tools for this check (empty = read-only default).
    pub tools: Vec<String>,
    pub severity_default: String,
    /// Directory scope to which this check applies.
    pub scope_dir: PathBuf,
    pub instructions: String,
}

impl ReviewCheckSpec {
    /// Parse a markdown review check with optional `---` frontmatter block.
    pub fn parse_markdown(path: &Path, content: &str, default_scope: &Path) -> Self {
        let mut model = None;
        let mut turn_limit = None;
        let mut tools = Vec::new();
        let mut severity_default = "warning".to_string();
        let mut scope_dir = default_scope.to_path_buf();

        let body = if let Some(rest) = content.strip_prefix("---") {
            if let Some(end_idx) = rest.find("\n---") {
                let fm = &rest[..end_idx];
                for raw_line in fm.lines() {
                    let line = raw_line.trim();
                    let Some((k, v)) = line.split_once(':') else {
                        continue;
                    };
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    match key.as_str() {
                        "model" if !val.is_empty() => model = Some(val.to_string()),
                        "turn-limit" | "turn_limit" => {
                            if let Ok(n) = val.parse::<usize>() {
                                turn_limit = Some(n);
                            }
                        }
                        "tools" => {
                            let cleaned = val.trim_start_matches('[').trim_end_matches(']');
                            tools = cleaned
                                .split(',')
                                .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                        }
                        "severity-default" | "severity_default" if !val.is_empty() => {
                            severity_default = val.to_string();
                        }
                        "scope_dir" | "scope-dir" if !val.is_empty() => {
                            scope_dir = PathBuf::from(val);
                        }
                        _ => {}
                    }
                }
                rest[end_idx + 4..].trim().to_string()
            } else {
                content.trim().to_string()
            }
        } else {
            content.trim().to_string()
        };

        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("review")
            .to_string();

        Self {
            name,
            source_path: path.to_path_buf(),
            model,
            turn_limit,
            tools,
            severity_default,
            scope_dir,
            instructions: body,
        }
    }

    /// Discover all `.agents/checks/*.md` and `REVIEW.md` specs under `repo_root`.
    pub fn discover(repo_root: &Path) -> Vec<Self> {
        let mut specs = Vec::new();
        let checks_dir = repo_root.join(".agents").join("checks");
        if let Ok(entries) = std::fs::read_dir(&checks_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("md")
                    && let Ok(content) = std::fs::read_to_string(&path)
                {
                    specs.push(Self::parse_markdown(&path, &content, repo_root));
                }
            }
        }
        let root_review = repo_root.join(".agents").join("REVIEW.md");
        if root_review.is_file()
            && let Ok(content) = std::fs::read_to_string(&root_review)
        {
            specs.push(Self::parse_markdown(&root_review, &content, repo_root));
        }
        specs.sort_by(|a, b| a.name.cmp(&b.name));
        specs
    }

    /// Return `true` when `target_path` falls under this check's `scope_dir`.
    pub fn applies_to(&self, target_path: &Path) -> bool {
        target_path.starts_with(&self.scope_dir)
    }
}

/// Success condition evaluated after each retry attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SuccessCheck {
    /// Run a shell command; exit code 0 means success.
    Shell(String),
}

/// Universal retry configuration with optional `on_failure` cleanup command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryConfig {
    pub max_attempts: usize,
    pub success_check: SuccessCheck,
    /// Optional shell command executed after a failed attempt before retrying.
    pub on_failure: Option<String>,
}

/// Outcome of executing a [`RetryConfig`] loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryOutcome {
    pub succeeded: bool,
    pub attempts: usize,
    pub cleanup_runs: usize,
}

fn run_shell_command(cmd: &str, cwd: &Path) -> bool {
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd").args(["/C", cmd]).current_dir(cwd).status();
    #[cfg(not(target_os = "windows"))]
    let status = Command::new("sh").args(["-c", cmd]).current_dir(cwd).status();
    status.is_ok_and(|s| s.success())
}

impl RetryConfig {
    /// Execute `success_check` up to `max_attempts`, invoking `on_failure`
    /// cleanup between failed attempts.
    pub fn execute(&self, cwd: &Path) -> RetryOutcome {
        let max_attempts = self.max_attempts.max(1);
        let mut cleanup_runs = 0;
        for attempt in 1..=max_attempts {
            let ok = match &self.success_check {
                SuccessCheck::Shell(cmd) => run_shell_command(cmd, cwd),
            };
            if ok {
                return RetryOutcome {
                    succeeded: true,
                    attempts: attempt,
                    cleanup_runs,
                };
            }
            if attempt < max_attempts
                && let Some(ref cleanup) = self.on_failure
            {
                let _ = run_shell_command(cleanup, cwd);
                cleanup_runs += 1;
            }
        }
        RetryOutcome {
            succeeded: false,
            attempts: max_attempts,
            cleanup_runs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scoped_review_check_with_tools_allowlist() {
        let md = "---\nmodel: claude-sonnet-4-5\nturn-limit: 4\ntools: [file_read, glob_search]\nseverity-default: error\nscope_dir: backend/crates/omnesagent-config\n---\nVerify all policy checks fail closed.";
        let spec = ReviewCheckSpec::parse_markdown(
            Path::new(".agents/checks/security.md"),
            md,
            Path::new("."),
        );
        assert_eq!(spec.name, "security");
        assert_eq!(spec.model.as_deref(), Some("claude-sonnet-4-5"));
        assert_eq!(spec.turn_limit, Some(4));
        assert_eq!(spec.tools, vec!["file_read", "glob_search"]);
        assert_eq!(spec.severity_default, "error");
        assert!(spec.applies_to(Path::new("backend/crates/omnesagent-config/src/policy.rs")));
        assert!(!spec.applies_to(Path::new("frontend/desktop/lib/main.dart")));
    }

    #[test]
    fn retry_config_runs_on_failure_cleanup_between_attempts() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let marker = tmp.path().join("cleaned.txt");

        #[cfg(target_os = "windows")]
        let (check_cmd, cleanup_cmd) = (
            "if exist cleaned.txt (exit /b 0) else (exit /b 1)".to_string(),
            "echo ok > cleaned.txt".to_string(),
        );
        #[cfg(not(target_os = "windows"))]
        let (check_cmd, cleanup_cmd) = (
            "test -f cleaned.txt".to_string(),
            "echo ok > cleaned.txt".to_string(),
        );
        let _ = &marker;

        let cfg = RetryConfig {
            max_attempts: 3,
            success_check: SuccessCheck::Shell(check_cmd),
            on_failure: Some(cleanup_cmd),
        };
        let outcome = cfg.execute(tmp.path());
        assert!(outcome.succeeded);
        assert_eq!(outcome.attempts, 2);
        assert_eq!(outcome.cleanup_runs, 1);
    }
}
