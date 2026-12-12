use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Environment variables coding CLI subprocesses may inherit after the
/// executor clears the ambient environment.
///
/// Keep these lists shared so every adapter reconstructs the same base
/// environment without propagating variables that are irrelevant to the host
/// platform.
#[cfg(not(target_os = "windows"))]
const SAFE_ENV_VARS: &[&str] = &[
    "PATH", "HOME", "TERM", "LANG", "LC_ALL", "LC_CTYPE", "USER", "SHELL", "TMPDIR",
];

/// Windows process-startup variables plus the profile locations where coding
/// CLIs discover authentication and user configuration.
#[cfg(target_os = "windows")]
const SAFE_ENV_VARS: &[&str] = &[
    "PATH",
    "PATHEXT",
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TERM",
    "LANG",
    "USERNAME",
];

#[derive(Debug, Clone)]
pub struct CodingCliCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    pub runtime_env_keys: Vec<OsString>,
    pub working_dir: PathBuf,
    pub timeout_secs: u64,
    /// Bytes delivered to the child's stdin (ADR-I5). Prompts travel here,
    /// never through argv, so multi-line and artifact-sized text needs no
    /// shell quoting and cannot be re-interpreted as flags.
    pub stdin: Option<Vec<u8>>,
}

impl CodingCliCommand {
    pub fn new(program: impl Into<OsString>, working_dir: PathBuf, timeout_secs: u64) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            runtime_env_keys: Vec::new(),
            working_dir,
            timeout_secs,
            stdin: None,
        }
    }

    pub fn arg(&mut self, arg: impl Into<OsString>) -> &mut Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn env(&mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> &mut Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn runtime_env_key(&mut self, key: impl Into<OsString>) -> &mut Self {
        let key = key.into();
        if !self.runtime_env_keys.contains(&key) {
            self.runtime_env_keys.push(key);
        }
        self
    }

    /// Deliver `bytes` on the child's stdin (ADR-I5).
    pub fn stdin(&mut self, bytes: impl Into<Vec<u8>>) -> &mut Self {
        self.stdin = Some(bytes.into());
        self
    }
}

/// Cross-model coding CLI adapters sharing one prompt-on-stdin contract (ADR-I5).
///
/// Every variant is expressed on top of [`CodingCliCommand`]: the static argv
/// carries only flags, and the prompt is attached to `stdin`. This keeps a
/// multi-line or artifact-sized prompt out of the argv lane, where it could be
/// truncated by an OS argument-length limit or mis-parsed as a flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalCliKind {
    /// Google Gemini CLI (`gemini`).
    GeminiCli,
    /// Antigravity `agy` runner.
    AntigravityAgy,
    /// `gemini-api` CLI (api-key driven Gemini).
    GeminiApiCli,
    /// OpenAI Codex CLI (`codex exec`).
    Codex,
    /// Anthropic Claude Code (`claude -p`).
    Claude,
    /// OpenCode CLI (`opencode run`).
    OpenCode,
}

impl ExternalCliKind {
    /// Executable name resolved on the host PATH.
    pub fn program(self) -> &'static str {
        match self {
            ExternalCliKind::GeminiCli => "gemini",
            ExternalCliKind::AntigravityAgy => "agy",
            ExternalCliKind::GeminiApiCli => "gemini-api",
            ExternalCliKind::Codex => "codex",
            ExternalCliKind::Claude => "claude",
            ExternalCliKind::OpenCode => "opencode",
        }
    }

    /// Static argv. The prompt is deliberately absent (ADR-I5).
    pub fn args(self) -> &'static [&'static str] {
        match self {
            ExternalCliKind::GeminiCli => &["--output-format", "stream-json"],
            ExternalCliKind::AntigravityAgy => &[],
            ExternalCliKind::GeminiApiCli => &["--output-format", "stream-json"],
            // `-` makes `codex exec` read the prompt from stdin.
            ExternalCliKind::Codex => &["exec", "-"],
            // `claude -p` reads the prompt from stdin when no value follows.
            ExternalCliKind::Claude => &["-p", "--output-format", "stream-json"],
            ExternalCliKind::OpenCode => &["run"],
        }
    }

    /// Whether this adapter can emit machine-readable `stream-json` output.
    pub fn supports_stream_json(self) -> bool {
        matches!(
            self,
            ExternalCliKind::GeminiCli
                | ExternalCliKind::GeminiApiCli
                | ExternalCliKind::Codex
                | ExternalCliKind::Claude
        )
    }

    /// Build a command that delivers `prompt` on stdin (ADR-I5).
    pub fn build_command(
        self,
        prompt: &str,
        working_dir: PathBuf,
        timeout_secs: u64,
    ) -> CodingCliCommand {
        let mut command = CodingCliCommand::new(self.program(), working_dir, timeout_secs);
        command.args(self.args());
        command.stdin(prompt.as_bytes().to_vec());
        command
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CodingCliExecutionError {
    #[error("failed to execute command: {0}")]
    Io(#[from] std::io::Error),
    #[error("command timed out")]
    Timeout,
    #[error("failed to prepare command: {0}")]
    Prepare(#[from] anyhow::Error),
}

#[async_trait]
pub trait CodingCliExecutor: Send + Sync {
    async fn output(&self, command: CodingCliCommand) -> Result<Output, CodingCliExecutionError>;
}

#[derive(Debug, Default)]
pub struct DirectCodingCliExecutor;

impl DirectCodingCliExecutor {
    pub fn shared() -> Arc<dyn CodingCliExecutor> {
        Arc::new(Self)
    }
}

#[async_trait]
impl CodingCliExecutor for DirectCodingCliExecutor {
    async fn output(&self, command: CodingCliCommand) -> Result<Output, CodingCliExecutionError> {
        let mut process = Command::new(host_native_program_for_command(&command)?);
        process.args(&command.args);
        process.env_clear();
        for (key, value) in command.env {
            process.env(key, value);
        }
        process.current_dir(command.working_dir);
        process.kill_on_drop(true);
        process.stdout(Stdio::piped()).stderr(Stdio::piped());

        // ADR-I5: the prompt is written to stdin, never placed in argv.
        let stdin_bytes = command.stdin;
        if stdin_bytes.is_some() {
            process.stdin(Stdio::piped());
        } else {
            process.stdin(Stdio::null());
        }

        let mut child = process.spawn()?;

        if let Some(bytes) = stdin_bytes {
            if let Some(mut child_stdin) = child.stdin.take() {
                // Write from a detached task so a child that never reads stdin
                // cannot deadlock the wait below; a broken pipe is ignored.
                tokio::spawn(async move {
                    let _ = child_stdin.write_all(&bytes).await;
                    let _ = child_stdin.shutdown().await;
                });
            }
        }

        tokio::time::timeout(
            Duration::from_secs(command.timeout_secs),
            child.wait_with_output(),
        )
        .await
        .map_err(|_| CodingCliExecutionError::Timeout)?
        .map_err(CodingCliExecutionError::Io)
    }
}

pub fn host_native_program(program: &OsStr) -> Result<OsString, CodingCliExecutionError> {
    if cfg!(target_os = "windows") {
        host_native_windows_program(program)
    } else {
        host_native_non_windows_program(program)
    }
}

pub fn host_native_program_for_command(
    command: &CodingCliCommand,
) -> Result<OsString, CodingCliExecutionError> {
    #[cfg(target_os = "windows")]
    {
        host_native_windows_program(&command.program)
    }

    #[cfg(not(target_os = "windows"))]
    {
        match command
            .env
            .iter()
            .rev()
            .find(|(key, _)| key == OsStr::new("PATH"))
        {
            Some((_, path)) => host_native_non_windows_program_with_path(
                &command.program,
                std::env::split_paths(path),
            ),
            None => host_native_non_windows_program(&command.program),
        }
    }
}

fn find_claude_on_path() -> Option<OsString> {
    which::which("claude")
        .ok()
        .map(|path| path.into_os_string())
}

fn host_native_non_windows_program(program: &OsStr) -> Result<OsString, CodingCliExecutionError> {
    omnesagent_config::platform::resolve_executable(program)
        .map(|path| path.into_os_string())
        .map_err(|error| {
            let detail = error.to_string();
            CodingCliExecutionError::Prepare(anyhow::Error::new(error).context(format!(
                "Unix coding CLI executable {program:?} could not be resolved before applying the workspace working directory: {detail}"
            )))
        })
}

#[cfg(not(target_os = "windows"))]
fn host_native_non_windows_program_with_path<I, P>(
    program: &OsStr,
    path_entries: I,
) -> Result<OsString, CodingCliExecutionError>
where
    I: IntoIterator<Item = P>,
    P: AsRef<std::path::Path>,
{
    omnesagent_config::platform::resolve_executable_with_path(program, path_entries)
        .map(|path| path.into_os_string())
        .map_err(|error| {
            let detail = error.to_string();
            CodingCliExecutionError::Prepare(anyhow::Error::new(error).context(format!(
                "Unix coding CLI executable {program:?} could not be resolved before applying the workspace working directory: {detail}"
            )))
        })
}

fn host_native_windows_program(program: &OsStr) -> Result<OsString, CodingCliExecutionError> {
    host_native_windows_program_with(program, find_claude_on_path)
}

fn host_native_windows_program_with<F>(
    program: &OsStr,
    find_claude: F,
) -> Result<OsString, CodingCliExecutionError>
where
    F: FnOnce() -> Option<OsString>,
{
    Ok(match program.to_str() {
        Some("codex") => OsString::from("codex.cmd"),
        Some("gemini") => OsString::from("gemini.cmd"),
        Some("claude") => find_claude().unwrap_or_else(|| OsString::from("claude.cmd")),
        _ => program.to_os_string(),
    })
}

pub fn add_safe_env(command: &mut CodingCliCommand, safe_vars: &[&str], passthrough: &[String]) {
    for var in safe_vars {
        if let Ok(val) = std::env::var(var) {
            command.env(*var, val);
        }
    }
    for var in passthrough {
        let trimmed = var.trim();
        if !trimmed.is_empty()
            && let Ok(val) = std::env::var(trimmed)
        {
            command.env(trimmed, val);
            command.runtime_env_key(trimmed);
        }
    }
}

/// Add the canonical base environment plus operator-configured passthrough
/// variables to a coding CLI command.
pub(crate) fn add_coding_cli_env(command: &mut CodingCliCommand, passthrough: &[String]) {
    add_safe_env(command, SAFE_ENV_VARS, passthrough);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude_code::ClaudeCodeTool;
    use crate::codex_cli::CodexCliTool;
    use crate::gemini_cli::GeminiCliTool;
    use crate::opencode_cli::OpenCodeCliTool;
    use std::sync::Mutex;
    use omnesagent_api::tool::Tool;
    use omnesagent_config::autonomy::AutonomyLevel;
    use omnesagent_config::policy::SecurityPolicy;
    use omnesagent_config::schema::{
        ClaudeCodeConfig, CodexCliConfig, GeminiCliConfig, OpenCodeCliConfig,
    };

    #[derive(Default)]
    struct RecordingExecutor {
        commands: Mutex<Vec<CodingCliCommand>>,
    }

    #[async_trait]
    impl CodingCliExecutor for RecordingExecutor {
        async fn output(
            &self,
            command: CodingCliCommand,
        ) -> Result<Output, CodingCliExecutionError> {
            self.commands
                .lock()
                .expect("recorded command lock should not be poisoned")
                .push(command);
            Err(CodingCliExecutionError::Timeout)
        }
    }

    #[test]
    fn host_native_windows_program_preserves_known_cli_shims() {
        assert_eq!(
            host_native_windows_program_with(OsStr::new("codex"), || None).unwrap(),
            OsString::from("codex.cmd")
        );
        assert_eq!(
            host_native_windows_program_with(OsStr::new("gemini"), || None).unwrap(),
            OsString::from("gemini.cmd")
        );
        assert_eq!(
            host_native_windows_program_with(OsStr::new("claude"), || None).unwrap(),
            OsString::from("claude.cmd")
        );
        assert_eq!(
            host_native_windows_program_with(OsStr::new("claude"), || Some(OsString::from(
                r"C:\Tools\claude.exe"
            )))
            .unwrap(),
            OsString::from(r"C:\Tools\claude.exe")
        );
        assert_eq!(
            host_native_windows_program_with(OsStr::new("opencode"), || None).unwrap(),
            OsString::from("opencode")
        );
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn host_native_program_leaves_names_neutral_on_non_windows() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("codex");
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            host_native_non_windows_program_with_path(OsStr::new("codex"), [dir.path()]).unwrap(),
            program.canonicalize().unwrap().into_os_string()
        );
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn host_native_non_windows_program_resolves_every_program_before_workspace_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("claude");
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            host_native_non_windows_program_with_path(OsStr::new("claude"), [dir.path()]).unwrap(),
            program.canonicalize().unwrap().into_os_string()
        );
        let error = host_native_non_windows_program_with_path(
            OsStr::new("missing-coding-cli"),
            [dir.path()],
        )
        .expect_err("unresolved Unix Claude path should fail closed");
        assert!(
            error.to_string().contains("was not found on PATH"),
            "unexpected error: {error}"
        );
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn command_specific_path_is_authoritative_for_launcher_resolution() {
        let first = tempfile::tempdir().unwrap();
        let selected = tempfile::tempdir().unwrap();
        let program = selected.path().join("codex");
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut command = CodingCliCommand::new("codex", PathBuf::from("."), 5);
        command.env("PATH", first.path().as_os_str());
        command.env("PATH", selected.path().as_os_str());

        assert_eq!(
            host_native_program_for_command(&command).unwrap(),
            program.canonicalize().unwrap().into_os_string()
        );
    }

    #[test]
    fn runtime_env_keys_are_explicit_and_deduplicated() {
        let mut command = CodingCliCommand::new("codex", PathBuf::from("."), 5);

        command.env("PATH", "/usr/bin");
        command.runtime_env_key("OPENAI_API_KEY");
        command.runtime_env_key("OPENAI_API_KEY");

        assert_eq!(
            command.env,
            vec![(OsString::from("PATH"), OsString::from("/usr/bin"))]
        );
        assert_eq!(
            command.runtime_env_keys,
            vec![OsString::from("OPENAI_API_KEY")]
        );
    }

    #[tokio::test]
    async fn every_adapter_applies_the_canonical_environment_boundary() {
        let workspace = tempfile::tempdir().expect("temporary workspace");
        let security = Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::Full,
            workspace_dir: workspace.path().to_path_buf(),
            ..SecurityPolicy::default()
        });
        let recorder = Arc::new(RecordingExecutor::default());
        let passthrough_key = if cfg!(target_os = "windows") {
            "PROCESSOR_ARCHITECTURE"
        } else {
            "PWD"
        };
        assert!(
            std::env::var_os(passthrough_key).is_some(),
            "test process should define {passthrough_key}"
        );
        let passthrough = vec![passthrough_key.to_string()];
        let tools: Vec<Box<dyn Tool>> = vec![
            Box::new(ClaudeCodeTool::new_with_executor(
                security.clone(),
                ClaudeCodeConfig {
                    env_passthrough: passthrough.clone(),
                    ..ClaudeCodeConfig::default()
                },
                recorder.clone(),
            )),
            Box::new(CodexCliTool::new_with_executor(
                security.clone(),
                CodexCliConfig {
                    env_passthrough: passthrough.clone(),
                    ..CodexCliConfig::default()
                },
                recorder.clone(),
            )),
            Box::new(GeminiCliTool::new_with_executor(
                security.clone(),
                GeminiCliConfig {
                    env_passthrough: passthrough.clone(),
                    ..GeminiCliConfig::default()
                },
                recorder.clone(),
            )),
            Box::new(OpenCodeCliTool::new_with_executor(
                security,
                OpenCodeCliConfig {
                    env_passthrough: passthrough,
                    ..OpenCodeCliConfig::default()
                },
                recorder.clone(),
            )),
        ];
        for tool in tools {
            tool.execute(serde_json::json!({"prompt": "environment probe"}))
                .await
                .unwrap_or_else(|error| panic!("{} adapter failed: {error}", tool.name()));
        }

        let commands = std::mem::take(
            &mut *recorder
                .commands
                .lock()
                .expect("recorded command lock should not be poisoned"),
        );
        assert_eq!(
            commands
                .iter()
                .map(|command| command.program.clone())
                .collect::<Vec<_>>(),
            ["claude", "codex", "gemini", "opencode"]
                .map(OsString::from)
                .to_vec()
        );

        // Compare names only so assertion failures cannot expose host paths.
        let mut expected_env_keys = SAFE_ENV_VARS
            .iter()
            .filter(|key| std::env::var_os(**key).is_some())
            .map(|key| OsString::from(*key))
            .collect::<std::collections::BTreeSet<_>>();
        expected_env_keys.insert(OsString::from(passthrough_key));

        for command in commands {
            assert_eq!(
                command
                    .env
                    .iter()
                    .map(|(key, _)| key.clone())
                    .collect::<std::collections::BTreeSet<_>>(),
                expected_env_keys,
                "{} must use the canonical coding CLI environment",
                command.program.to_string_lossy()
            );
            assert_eq!(
                command.runtime_env_keys,
                vec![OsString::from(passthrough_key)],
                "{} must keep configured passthrough explicit at runtime boundaries",
                command.program.to_string_lossy()
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn direct_executor_runs_windows_child_with_only_allowlisted_environment() {
        let comspec = std::env::var_os("COMSPEC").expect("Windows should define COMSPEC");
        let mut command = CodingCliCommand::new(comspec, std::env::temp_dir(), 10);
        command.args(["/d", "/c", "set"]);
        add_coding_cli_env(&mut command, &[]);

        let expected_keys = command
            .env
            .iter()
            .map(|(key, _)| key.to_string_lossy().to_ascii_uppercase())
            .collect::<std::collections::HashSet<_>>();
        for required_key in ["USERPROFILE", "APPDATA", "LOCALAPPDATA", "SYSTEMROOT"] {
            assert!(
                expected_keys.contains(required_key),
                "Windows test process should define {required_key}"
            );
        }

        let blocked_keys = [
            "PROCESSOR_ARCHITECTURE",
            "COMPUTERNAME",
            "OS",
            "NUMBER_OF_PROCESSORS",
        ]
        .into_iter()
        .filter(|key| std::env::var_os(key).is_some())
        .collect::<Vec<_>>();
        assert!(
            !blocked_keys.is_empty(),
            "Windows test process should define a non-allowlisted variable"
        );

        let output = DirectCodingCliExecutor
            .output(command)
            .await
            .expect("allowlisted environment should launch cmd.exe");
        assert!(
            output.status.success(),
            "cmd.exe environment probe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        // cmd.exe synthesizes variables such as PROMPT, so assert the inherited
        // boundary instead of requiring exact equality with the command input.
        let child_keys = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                line.split_once('=')
                    .map(|(key, _)| key.to_ascii_uppercase())
            })
            .collect::<std::collections::HashSet<_>>();

        for expected_key in expected_keys {
            assert!(
                child_keys.contains(&expected_key),
                "allowlisted {expected_key} did not reach the Windows child"
            );
        }
        for blocked_key in blocked_keys {
            assert!(
                !child_keys.contains(blocked_key),
                "non-allowlisted {blocked_key} leaked through env_clear()"
            );
        }
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn safe_env_vars_match_the_unix_allowlist() {
        assert_eq!(
            SAFE_ENV_VARS,
            &[
                "PATH", "HOME", "TERM", "LANG", "LC_ALL", "LC_CTYPE", "USER", "SHELL", "TMPDIR",
            ],
            "coding CLI subprocess inheritance must remain an explicit security allowlist"
        );
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn safe_env_vars_match_the_windows_allowlist() {
        assert_eq!(
            SAFE_ENV_VARS,
            &[
                "PATH",
                "PATHEXT",
                "HOME",
                "USERPROFILE",
                "HOMEDRIVE",
                "HOMEPATH",
                "APPDATA",
                "LOCALAPPDATA",
                "SYSTEMROOT",
                "SYSTEMDRIVE",
                "WINDIR",
                "COMSPEC",
                "TEMP",
                "TMP",
                "TERM",
                "LANG",
                "USERNAME",
            ],
            "coding CLI subprocess inheritance must remain an explicit security allowlist"
        );
    }

    #[test]
    fn external_cli_kind_delivers_prompt_on_stdin_never_argv() {
        // Multi-line and dash-prefixed text must survive without shell quoting.
        let prompt = "first line\nsecond --flag line\ngit commit -m \"x\"\n";
        for kind in [
            ExternalCliKind::GeminiCli,
            ExternalCliKind::AntigravityAgy,
            ExternalCliKind::GeminiApiCli,
            ExternalCliKind::Codex,
            ExternalCliKind::Claude,
            ExternalCliKind::OpenCode,
        ] {
            let command = kind.build_command(prompt, PathBuf::from("."), 10);
            assert_eq!(
                command.stdin.as_deref(),
                Some(prompt.as_bytes()),
                "{kind:?} must carry the whole prompt on stdin"
            );
            for arg in &command.args {
                let arg = arg.to_string_lossy();
                assert!(
                    !arg.contains("first line") && !arg.contains("--flag"),
                    "{kind:?} leaked prompt text into argv: {arg:?}"
                );
            }
        }
    }

    #[test]
    fn external_cli_kind_reports_program_and_stream_json_support() {
        assert_eq!(ExternalCliKind::GeminiCli.program(), "gemini");
        assert_eq!(ExternalCliKind::Codex.program(), "codex");
        assert_eq!(ExternalCliKind::Claude.program(), "claude");
        assert_eq!(ExternalCliKind::OpenCode.program(), "opencode");

        assert!(ExternalCliKind::GeminiCli.supports_stream_json());
        assert!(ExternalCliKind::Codex.supports_stream_json());
        assert!(!ExternalCliKind::OpenCode.supports_stream_json());
        assert!(!ExternalCliKind::AntigravityAgy.supports_stream_json());

        // Codex reads the prompt from stdin via the `-` sentinel.
        assert_eq!(ExternalCliKind::Codex.args(), &["exec", "-"]);
    }

    #[tokio::test]
    #[cfg(not(target_os = "windows"))]
    async fn direct_executor_writes_prompt_to_child_stdin() {
        let prompt = "multi\nline\nprompt\n";
        let mut command = CodingCliCommand::new("cat", std::env::temp_dir(), 10);
        command.stdin(prompt.as_bytes().to_vec());
        add_coding_cli_env(&mut command, &[]);

        let output = DirectCodingCliExecutor
            .output(command)
            .await
            .expect("cat should echo stdin");
        assert_eq!(String::from_utf8_lossy(&output.stdout), prompt);
    }

    #[tokio::test]
    #[cfg(target_os = "windows")]
    async fn direct_executor_writes_prompt_to_child_stdin() {
        let comspec = std::env::var_os("COMSPEC").expect("Windows should define COMSPEC");
        let mut command = CodingCliCommand::new(comspec, std::env::temp_dir(), 10);
        command.args(["/d", "/c", "more"]);
        command.stdin(b"multi\nline\nprompt\n".to_vec());
        add_coding_cli_env(&mut command, &[]);

        let output = DirectCodingCliExecutor
            .output(command)
            .await
            .expect("cmd.exe should relay stdin");
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains("multi") && text.contains("prompt"),
            "stdin did not reach the child: {text:?}"
        );
    }
}
