//! Deterministic mock/replay `ModelProvider` for E2E sandbox testing (SPEC-omnes-roadmap-v1 Module 1).
//!
//! Strictly gated behind `OMNES_E2E_SANDBOX=1` when constructed via the provider factory so
//! production runs cannot accidentally route inference to a mock backend.

use crate::traits::{
    ChatRequest, ChatResponse, ModelProvider, ProviderCapabilities, TokenUsage, ToolCall,
};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A single scripted response turn in a replay scenario JSON file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MockReplayTurn {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default)]
    pub simulate_error: Option<String>,
}

/// Deterministic mock/replay provider for sandboxed E2E testing without external LLM calls.
pub struct MockReplayProvider {
    turns: Vec<MockReplayTurn>,
    cursor: AtomicUsize,
}

impl MockReplayProvider {
    /// Create a provider with an explicit sequence of scripted turns.
    #[must_use]
    pub fn new(turns: Vec<MockReplayTurn>) -> Self {
        Self {
            turns,
            cursor: AtomicUsize::new(0),
        }
    }

    /// Load scripted turns from a JSON file (`Vec<MockReplayTurn>`).
    pub fn from_json_file(path: &Path) -> anyhow::Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        let turns: Vec<MockReplayTurn> = serde_json::from_str(&raw)?;
        Ok(Self::new(turns))
    }

    /// Build from `OMNES_MOCK_SCENARIO_PATH` if set, otherwise use default echo/directive behavior.
    pub fn from_env() -> anyhow::Result<Self> {
        if let Ok(path) = std::env::var("OMNES_MOCK_SCENARIO_PATH")
            && !path.trim().is_empty()
        {
            return Self::from_json_file(Path::new(path.trim()));
        }
        Ok(Self::new(Vec::new()))
    }

    /// True when sandbox E2E mode is explicitly enabled via environment variable.
    #[must_use]
    pub fn is_sandbox_enabled() -> bool {
        matches!(
            std::env::var("OMNES_E2E_SANDBOX").as_deref(),
            Ok("1" | "true" | "TRUE" | "yes")
        )
    }

    fn next_scripted_turn(&self) -> Option<MockReplayTurn> {
        if self.turns.is_empty() {
            return None;
        }
        let idx = self.cursor.fetch_add(1, Ordering::SeqCst);
        self.turns.get(idx).or_else(|| self.turns.last()).cloned()
    }

    fn default_reply_for(&self, last_user: &str) -> anyhow::Result<ChatResponse> {
        if last_user.contains("/mock-429") {
            anyhow::bail!("HTTP 429 Too Many Requests (simulated by mock_replay)");
        }
        if last_user.contains("/mock-tool") {
            return Ok(ChatResponse {
                text: Some("Invoking mock tool for E2E verification.".to_string()),
                tool_calls: vec![ToolCall {
                    id: "mock_call_1".to_string(),
                    name: "file_read".to_string(),
                    arguments: r#"{"path":"README.md"}"#.to_string(),
                    extra_content: None,
                }],
                usage: Some(TokenUsage {
                    input_tokens: Some(16),
                    output_tokens: Some(12),
                    cached_input_tokens: None,
                    cache_creation_input_tokens: None,
                }),
                reasoning_content: None,
            });
        }
        Ok(ChatResponse {
            text: Some(format!("[mock_replay] {}", last_user.trim())),
            tool_calls: Vec::new(),
            usage: Some(TokenUsage {
                input_tokens: Some(10),
                output_tokens: Some(10),
                cached_input_tokens: None,
                cache_creation_input_tokens: None,
            }),
            reasoning_content: None,
        })
    }
}

impl omnesagent_api::attribution::Attributable for MockReplayProvider {
    fn role(&self) -> omnesagent_api::attribution::Role {
        omnesagent_api::attribution::Role::Provider(
            omnesagent_api::attribution::ProviderKind::Model(
                omnesagent_api::attribution::ModelProviderKind::Plugin,
            ),
        )
    }

    fn alias(&self) -> &str {
        "mock_replay"
    }
}

#[async_trait]
impl ModelProvider for MockReplayProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            native_tool_calling: true,
            vision: false,
            prompt_caching: false,
            extended_thinking: false,
        }
    }

    async fn list_models(&self) -> anyhow::Result<Vec<String>> {
        Ok(vec!["mock-e2e-v1".to_string()])
    }

    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        message: &str,
        _model: &str,
        _temperature: Option<f64>,
    ) -> anyhow::Result<String> {
        if let Some(turn) = self.next_scripted_turn() {
            if let Some(err) = turn.simulate_error {
                anyhow::bail!("{err}");
            }
            return Ok(turn.text.unwrap_or_default());
        }
        let resp = self.default_reply_for(message)?;
        Ok(resp.text.unwrap_or_default())
    }

    async fn chat(
        &self,
        request: ChatRequest<'_>,
        _model: &str,
        _temperature: Option<f64>,
    ) -> anyhow::Result<ChatResponse> {
        if let Some(turn) = self.next_scripted_turn() {
            if let Some(err) = turn.simulate_error {
                anyhow::bail!("{err}");
            }
            return Ok(ChatResponse {
                text: turn.text,
                tool_calls: turn.tool_calls,
                usage: Some(TokenUsage {
                    input_tokens: Some(12),
                    output_tokens: Some(12),
                    cached_input_tokens: None,
                    cache_creation_input_tokens: None,
                }),
                reasoning_content: None,
            });
        }
        let last_user = request
            .messages
            .iter()
            .rfind(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .unwrap_or("");
        self.default_reply_for(last_user)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::ChatMessage;

    #[tokio::test]
    async fn scripted_turns_replay_in_order() {
        let provider = MockReplayProvider::new(vec![
            MockReplayTurn {
                text: Some("first reply".to_string()),
                tool_calls: vec![],
                simulate_error: None,
            },
            MockReplayTurn {
                text: Some("second reply".to_string()),
                tool_calls: vec![],
                simulate_error: None,
            },
        ]);

        let msgs = [ChatMessage::user("hi")];
        let req = ChatRequest {
            messages: &msgs,
            tools: None,
            thinking: None,
        };
        let r1 = provider.chat(req, "mock-e2e-v1", None).await.unwrap();
        let r2 = provider.chat(req, "mock-e2e-v1", None).await.unwrap();
        assert_eq!(r1.text.as_deref(), Some("first reply"));
        assert_eq!(r2.text.as_deref(), Some("second reply"));
    }

    #[tokio::test]
    async fn default_directives_simulate_429_and_tool_call() {
        let provider = MockReplayProvider::new(vec![]);

        let msgs_tool = [ChatMessage::user("please /mock-tool")];
        let r_tool = provider
            .chat(
                ChatRequest {
                    messages: &msgs_tool,
                    tools: None,
                    thinking: None,
                },
                "mock-e2e-v1",
                None,
            )
            .await
            .unwrap();
        assert_eq!(r_tool.tool_calls.len(), 1);
        assert_eq!(r_tool.tool_calls[0].name, "file_read");

        let msgs_429 = [ChatMessage::user("trigger /mock-429")];
        let err = provider
            .chat(
                ChatRequest {
                    messages: &msgs_429,
                    tools: None,
                    thinking: None,
                },
                "mock-e2e-v1",
                None,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("429"));
    }
}
