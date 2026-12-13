//! Composable async turn `StateMachine` (`Operation<S, E>`), `CompactionMode::InBand`,
//! `ContextRelevanceOperation` (over `omnesagent-s1` / Laya), and
//! `SubdirectoryHintOperation` (lazy `AGENTS.md` loading) — Goose Ф-I11 (Apache-2.0).

use async_trait::async_trait;
use omnesagent_providers::ChatMessage;
use omnesagent_s1::{Question, SystemOne, noul_decision};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Control-flow signal returned by one [`Operation`] step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationControl<E> {
    /// Proceed to the next operation in the pipeline.
    Continue,
    /// Stop the pipeline early with a typed effect.
    Emit(E),
}

/// Composable, independently testable async turn operation over mutable state `S`.
#[async_trait]
pub trait Operation<S, E>: Send {
    fn name(&self) -> &'static str;
    async fn run(&mut self, state: &mut S) -> OperationControl<E>;
}

/// Ordered async pipeline of [`Operation`] stages.
pub struct TurnStateMachine<S, E> {
    operations: Vec<Box<dyn Operation<S, E>>>,
}

impl<S, E> Default for TurnStateMachine<S, E> {
    fn default() -> Self {
        Self {
            operations: Vec::new(),
        }
    }
}

impl<S, E> TurnStateMachine<S, E> {
    /// Append an operation to the pipeline.
    pub fn push(&mut self, op: Box<dyn Operation<S, E>>) -> &mut Self {
        self.operations.push(op);
        self
    }

    /// Execute operations in order until completion or the first `Emit(E)`.
    pub async fn execute(&mut self, state: &mut S) -> Option<E> {
        for op in &mut self.operations {
            if let OperationControl::Emit(effect) = op.run(state).await {
                return Some(effect);
            }
        }
        None
    }
}

/// Strategy for compacting conversation history during long turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompactionMode {
    /// Legacy external/restart compaction.
    Standard,
    /// In-band summary inside the active session preserving the leading system
    /// prompt prefix byte-for-byte so provider KV-cache remains valid.
    #[default]
    InBand,
}

/// Compact older middle messages in-band while keeping:
/// 1. All leading `system` messages untouched (byte-identical KV-cache prefix).
/// 2. The last `keep_recent` non-system messages untouched.
///
/// Returns the number of compacted messages (0 if nothing needed compaction).
pub fn compact_in_band(messages: &mut Vec<ChatMessage>, keep_recent: usize) -> usize {
    let prefix_len = messages
        .iter()
        .take_while(|m| m.role == "system")
        .count();
    let body_len = messages.len().saturating_sub(prefix_len);
    if body_len <= keep_recent.saturating_add(1) {
        return 0;
    }

    let compact_count = body_len - keep_recent;
    let compact_end = prefix_len + compact_count;
    let mut summary = format!(
        "<in-band-compaction count=\"{compact_count}\">\n\
         Earlier turn messages compacted in-band to preserve KV-cache prefix:\n"
    );
    for msg in &messages[prefix_len..compact_end] {
        let preview: String = msg.content.chars().take(120).collect();
        let single_line = preview.replace('\n', " ");
        summary.push_str(&format!("- [{}] {}\n", msg.role, single_line));
    }
    summary.push_str("</in-band-compaction>");

    messages.splice(prefix_len..compact_end, [ChatMessage::user(summary)]);
    compact_count
}

/// Shared state passed through turn-preparation operations.
#[derive(Debug, Default)]
pub struct TurnPrepState {
    pub messages: Vec<ChatMessage>,
    pub candidate_snippets: Vec<String>,
    pub touched_dirs: Vec<PathBuf>,
    pub loaded_hint_dirs: HashSet<PathBuf>,
    pub injected_hints: Vec<String>,
    pub compaction_mode: CompactionMode,
    pub max_non_system_messages: usize,
}

/// Operation that compacts `TurnPrepState::messages` in-band when over budget.
pub struct InBandCompactionOperation {
    keep_recent: usize,
}

impl InBandCompactionOperation {
    pub fn new(keep_recent: usize) -> Self {
        Self { keep_recent }
    }
}

#[async_trait]
impl Operation<TurnPrepState, ()> for InBandCompactionOperation {
    fn name(&self) -> &'static str {
        "in_band_compaction"
    }

    async fn run(&mut self, state: &mut TurnPrepState) -> OperationControl<()> {
        if state.compaction_mode == CompactionMode::InBand
            && state.max_non_system_messages > 0
            && state.messages.len() > state.max_non_system_messages
        {
            compact_in_band(&mut state.messages, self.keep_recent);
        }
        OperationControl::Continue
    }
}

/// Filters `TurnPrepState::candidate_snippets` using `omnesagent-s1` (Laya)
/// calibrated `Noul` relevance scoring. Fails open when S1 is unavailable.
pub struct ContextRelevanceOperation {
    s1: Option<std::sync::Arc<dyn SystemOne>>,
    threshold: f32,
}

impl ContextRelevanceOperation {
    pub fn new(s1: Option<std::sync::Arc<dyn SystemOne>>, threshold: f32) -> Self {
        Self { s1, threshold }
    }
}

#[async_trait]
impl Operation<TurnPrepState, ()> for ContextRelevanceOperation {
    fn name(&self) -> &'static str {
        "context_relevance"
    }

    async fn run(&mut self, state: &mut TurnPrepState) -> OperationControl<()> {
        let Some(s1) = self.s1.as_ref().filter(|engine| engine.is_available()) else {
            return OperationControl::Continue;
        };
        if state.candidate_snippets.is_empty() {
            return OperationControl::Continue;
        }
        let questions: Vec<Question> = state
            .candidate_snippets
            .iter()
            .enumerate()
            .map(|(i, snippet)| {
                Question::noul(
                    format!("ctx_{i}"),
                    format!("Is this context snippet relevant to the current turn? {snippet}"),
                )
            })
            .collect();
        let Ok(answers) = s1.decide("", &questions).await else {
            return OperationControl::Continue;
        };
        let threshold = self.threshold;
        let mut kept = Vec::with_capacity(state.candidate_snippets.len());
        for (idx, snippet) in state.candidate_snippets.drain(..).enumerate() {
            // Fail-open (when_absent = true) on missing or non-Noul answers.
            if noul_decision(&answers, idx, threshold, true) {
                kept.push(snippet);
            }
        }
        state.candidate_snippets = kept;
        OperationControl::Continue
    }
}

/// Lazily loads local `AGENTS.md` files from subdirectories touched during the
/// turn, skipping any directory already loaded in `loaded_hint_dirs`.
#[derive(Debug, Default)]
pub struct SubdirectoryHintOperation {
    workspace_root: PathBuf,
}

impl SubdirectoryHintOperation {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    fn load_hint_for_dir(root: &Path, dir: &Path) -> Option<String> {
        let candidate = dir.join("AGENTS.md");
        if dir == root || !candidate.is_file() {
            return None;
        }
        let content = std::fs::read_to_string(&candidate).ok()?;
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(format!(
            "<subdirectory-agents-md path=\"{}\">\n{}\n</subdirectory-agents-md>",
            candidate.display(),
            trimmed
        ))
    }
}

#[async_trait]
impl Operation<TurnPrepState, ()> for SubdirectoryHintOperation {
    fn name(&self) -> &'static str {
        "subdirectory_hint"
    }

    async fn run(&mut self, state: &mut TurnPrepState) -> OperationControl<()> {
        for dir in &state.touched_dirs {
            if state.loaded_hint_dirs.contains(dir) {
                continue;
            }
            if let Some(hint) = Self::load_hint_for_dir(&self.workspace_root, dir) {
                state.loaded_hint_dirs.insert(dir.clone());
                state.injected_hints.push(hint);
            }
        }
        OperationControl::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omnesagent_s1::Answer;
    use std::sync::Arc;

    struct FakeS1 {
        probs: Vec<f32>,
    }

    #[async_trait]
    impl SystemOne for FakeS1 {
        async fn decide(&self, _state: &str, questions: &[Question]) -> anyhow::Result<Vec<Answer>> {
            Ok(questions
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let probability = self.probs.get(i).copied().unwrap_or(0.5);
                    Answer::Noul {
                        id: q.id().to_string(),
                        is_true: probability >= 0.5,
                        probability,
                    }
                })
                .collect())
        }

        fn model_id(&self) -> &str {
            "fake-s1"
        }
    }

    #[test]
    fn in_band_compaction_preserves_kv_cache_system_prefix_and_recent_tail() {
        let mut msgs = vec![
            ChatMessage::system("IMMUTABLE_SYSTEM_PREFIX".to_string()),
            ChatMessage::user("old question 1".to_string()),
            ChatMessage::assistant("old answer 1".to_string()),
            ChatMessage::user("old question 2".to_string()),
            ChatMessage::assistant("old answer 2".to_string()),
            ChatMessage::user("recent question".to_string()),
            ChatMessage::assistant("recent answer".to_string()),
        ];

        let compacted = compact_in_band(&mut msgs, 2);
        assert_eq!(compacted, 4);
        assert_eq!(msgs[0].role, "system");
        assert_eq!(msgs[0].content, "IMMUTABLE_SYSTEM_PREFIX");
        assert!(msgs[1].content.contains("<in-band-compaction count=\"4\">"));
        assert_eq!(msgs[2].content, "recent question");
        assert_eq!(msgs[3].content, "recent answer");
    }

    #[tokio::test]
    async fn state_machine_runs_relevance_and_subdirectory_hints_in_isolation() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let sub = tmp.path().join("backend");
        std::fs::create_dir_all(&sub).expect("mkdir");
        std::fs::write(sub.join("AGENTS.md"), "Backend rules here").expect("write");

        let fake_s1: Arc<dyn SystemOne> = Arc::new(FakeS1 {
            probs: vec![0.9, 0.2],
        });
        let mut state = TurnPrepState {
            messages: vec![
                ChatMessage::system("SYS".to_string()),
                ChatMessage::user("u1".to_string()),
                ChatMessage::assistant("a1".to_string()),
                ChatMessage::user("u2".to_string()),
                ChatMessage::assistant("a2".to_string()),
            ],
            candidate_snippets: vec!["relevant".to_string(), "noise".to_string()],
            touched_dirs: vec![sub.clone()],
            loaded_hint_dirs: HashSet::new(),
            injected_hints: Vec::new(),
            compaction_mode: CompactionMode::InBand,
            max_non_system_messages: 3,
        };

        let mut machine: TurnStateMachine<TurnPrepState, ()> = TurnStateMachine::default();
        machine
            .push(Box::new(InBandCompactionOperation::new(2)))
            .push(Box::new(ContextRelevanceOperation::new(Some(fake_s1), 0.5)))
            .push(Box::new(SubdirectoryHintOperation::new(
                tmp.path().to_path_buf(),
            )));

        assert_eq!(machine.execute(&mut state).await, None);
        assert_eq!(state.messages[0].content, "SYS");
        assert_eq!(state.candidate_snippets, vec!["relevant".to_string()]);
        assert_eq!(state.injected_hints.len(), 1);
        assert!(state.injected_hints[0].contains("Backend rules here"));
    }
}
