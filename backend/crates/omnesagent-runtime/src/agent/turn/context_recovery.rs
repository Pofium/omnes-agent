//! LLM-failure recording and in-loop context-overflow recovery.

use super::context::TurnCtx;
use super::events::{ProgressEvent, send_progress};
use super::outcome::is_tool_loop_cancelled;
use crate::agent::history::estimate_history_tokens;
use crate::agent::history_trim::trim_to_recent_turns;
use crate::observability::{Observer, ObserverEvent};
use omnesagent_compression::{collect_state_candidates, render_resume_state};
use std::time::Instant;
use omnesagent_providers::ChatMessage;

/// Record a failed provider call: observer `LlmResponse` (failure) and the
/// `llm_response` failure log line.
pub(crate) fn record_llm_failure(
    ctx: &TurnCtx<'_>,
    model: &str,
    llm_started_at: Instant,
    iteration: usize,
    e: &anyhow::Error,
) {
    // User cancellation gets the fixed message the streaming consumers have
    // always seen (and pin), never a raw error string.
    let safe_error = if is_tool_loop_cancelled(e) {
        "request cancelled by user".to_string()
    } else {
        omnesagent_providers::sanitize_api_error(&e.to_string())
    };
    ctx.observer.record_event(&ObserverEvent::LlmResponse {
        model_provider: ctx.provider_name.to_string(),
        model: model.to_string(),
        duration: llm_started_at.elapsed(),
        success: false,
        error_message: Some(safe_error.clone()),
        input_tokens: None,
        output_tokens: None,
        channel: Some(ctx.channel_name.to_string()),
        agent_alias: ctx.agent_alias.map(|s| s.to_string()),
        parent_agent_alias: ctx.parent_agent_alias.map(|s| s.to_string()),
        turn_id: Some(ctx.turn_id.to_string()),
        // Error path: no prompt/completion content captured.
        messages: None,
    });
    ::omnesagent_log::record!(
        WARN,
        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
            .with_category(::omnesagent_log::EventCategory::Provider)
            .with_outcome(::omnesagent_log::EventOutcome::Failure)
            .with_duration(u64::try_from(llm_started_at.elapsed().as_millis()).unwrap_or(u64::MAX))
            .with_attrs(::serde_json::json!({
                "model": model,
                "iteration": iteration + 1,
                "error": safe_error,
                "trace_id": ctx.turn_id,
            })),
        "llm_response"
    );
}

pub(crate) async fn try_recover_context_overflow(
    history: &mut Vec<ChatMessage>,
    e: &anyhow::Error,
    iteration: usize,
    event_tx: Option<&tokio::sync::mpsc::Sender<omnesagent_api::agent::TurnEvent>>,
    on_delta: Option<&tokio::sync::mpsc::Sender<super::events::DraftEvent>>,
    observer: &dyn Observer,
    context_token_budget: usize,
) -> bool {
    if omnesagent_providers::reliable::is_context_window_exceeded(e) {
        ::omnesagent_log::record!(
            WARN,
            ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Retry)
                .with_category(::omnesagent_log::EventCategory::Agent)
                .with_attrs(::serde_json::json!({"iteration": iteration + 1})),
            "Context window exceeded, attempting in-loop recovery"
        );

        // One rule: drop oldest whole turns until we are under a budget
        // forced below the current size. Never splits a tool_use/tool_result
        // pair, never silently shrinks a result. Whole turns or nothing.
        let tokens_now = estimate_history_tokens(history);
        let budget = tokens_now.saturating_mul(2) / 3;
        // I3.3: render the Budgeted Greedy resume-state from the history that
        // is about to be trimmed, so the most valuable facts (open errors, the
        // standing request, edited files, indexed sources) survive the drop.
        // Oversized facts pointer-fallback to the CCR store — no LLM involved.
        let resume_state =
            render_resume_state(&collect_state_candidates(history), &super::global_ccr_store());
        let owned = std::mem::take(history);
        let result = trim_to_recent_turns(owned, budget);
        let trimmed = result.trimmed;
        let dropped_turns = result.dropped_turns;
        let dropped_messages = result.dropped_messages;
        let kept_turns = result.kept_turns;
        let tokens_after = result.tokens_after;
        let mut recovered_history = result.history;
        if trimmed {
            // Announce compaction only once the trim has actually succeeded.
            // Recognizing the overflow is not enough: a single oversized turn
            // cannot be trimmed, and announcing on recognition would claim
            // work that never happens.
            send_progress(on_delta, ProgressEvent::CompactingContext).await;
            // Insert the same model-visible breadcrumb the turn-boundary path
            // uses, after the leading system messages, so the retried provider
            // call tells the model earlier turns were dropped (never silent to
            // the model, not just to clients).
            let system_count = recovered_history
                .iter()
                .take_while(|m| m.role == "system")
                .count();
            recovered_history.insert(system_count, crate::agent::history_trim::breadcrumb());
            // I3.3: pin the resume-state right after the breadcrumb so the
            // model recovers the dropped facts without replaying the turns.
            if !resume_state.is_empty() {
                recovered_history.insert(system_count + 1, ChatMessage::user(resume_state.clone()));
            }
        }
        *history = recovered_history;
        if trimmed {
            ::omnesagent_log::record!(
                INFO,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Retry)
                    .with_category(::omnesagent_log::EventCategory::Agent)
                    .with_attrs(::serde_json::json!({
                        "dropped_turns": dropped_turns,
                        "dropped_messages": dropped_messages,
                        "tokens_before": tokens_now,
                        "tokens_after": tokens_after,
                    })),
                "Context recovery: dropped oldest whole turns, retrying"
            );
            let reason = crate::i18n::get_required_cli_string("history-trim-reason-budget");
            if let Some(tx) = event_tx {
                let _ = tx
                    .send(omnesagent_api::agent::TurnEvent::HistoryTrimmed {
                        dropped_messages,
                        kept_turns,
                        reason: reason.clone(),
                    })
                    .await;
            }
            observer.record_event(&ObserverEvent::HistoryTrimmed {
                dropped_messages,
                kept_turns,
                reason,
                channel: None,
                agent_alias: None,
                turn_id: None,
            });
            return true;
        }

        let system_floor = crate::agent::history::estimate_system_floor_tokens(history);
        if system_floor >= context_token_budget {
            ::omnesagent_log::record!(
                ERROR,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_category(::omnesagent_log::EventCategory::Agent)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(::serde_json::json!({
                        "system_floor": system_floor,
                        "budget": context_token_budget,
                        "error_key": "context_floor_exceeds_budget",
                    })),
                crate::agent::history::context_floor_remediation(
                    system_floor,
                    context_token_budget,
                )
            );
        } else {
            ::omnesagent_log::record!(
                ERROR,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_category(::omnesagent_log::EventCategory::Agent)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure),
                "Context overflow unrecoverable: only one turn left, cannot trim further"
            );
        }
    }
    false
}

/// Heuristic: did the provider reject the request over an image payload?
/// There is no structured error kind across providers, so this matches the
/// documented rejection phrasings conservatively: a request-shape rejection
/// (4xx status, invalid/unsupported/policy wording) that also blames
/// image/media content. Transient 5xx transport failures never match.
pub(crate) fn looks_like_image_rejection(e: &anyhow::Error) -> bool {
    let text = e.to_string().to_ascii_lowercase();
    let request_shape = ["400", "413", "415", "422", "invalid", "rejected", "unsupported", "policy", "violat"]
        .iter()
        .any(|needle| text.contains(needle));
    let blames_media = ["image", "photo", "picture", "media", "attachment", "vision"]
        .iter()
        .any(|needle| text.contains(needle));
    request_shape && blames_media
}

/// Quarantine images a provider rejected (issue: one rejected image poisoning
/// the whole session). The user turn carrying the marker is committed to
/// history before the provider call, so a provider that refuses the payload
/// (content policy, unsupported format, oversized media) rejects every later
/// turn that re-prepares the same marker — the session can never move past
/// it. Mirror the context-overflow recovery: rewrite the offending markers to
/// the same `(media attachment omitted)` placeholder the non-vision degrade
/// path uses (surrounding text survives) and let the caller retry. Returns
/// whether any marker was actually removed; `false` leaves the history
/// untouched so the
/// turn fails exactly as it would have before.
pub(crate) fn try_recover_image_rejection(
    history: &mut Vec<ChatMessage>,
    e: &anyhow::Error,
    iteration: usize,
) -> bool {
    if !looks_like_image_rejection(e) {
        return false;
    }
    let mut stripped_messages = 0usize;
    for message in history.iter_mut() {
        let stripped = omnesagent_providers::multimodal::strip_media_markers(&message.content);
        if stripped != message.content {
            stripped_messages += 1;
            message.content = stripped;
        }
    }
    if stripped_messages == 0 {
        return false;
    }
    ::omnesagent_log::record!(
        WARN,
        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Retry)
            .with_category(::omnesagent_log::EventCategory::Agent)
            .with_attrs(::serde_json::json!({
                "iteration": iteration + 1,
                "stripped_messages": stripped_messages,
            })),
        "Provider rejected image payload; quarantining media markers and retrying"
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::NoopObserver;
    use omnesagent_providers::ChatMessage;

    #[test]
    fn image_rejection_detected_for_policy_and_format_errors() {
        assert!(looks_like_image_rejection(&anyhow::Error::msg(
            "HTTP 400: Invalid image: the requested image could not be processed"
        )));
        assert!(looks_like_image_rejection(&anyhow::Error::msg(
            "400 content_policy_violation: the image was rejected by the safety system"
        )));
        assert!(looks_like_image_rejection(&anyhow::Error::msg(
            "415 unsupported media type: image/webp not supported"
        )));
    }

    #[test]
    fn image_rejection_not_detected_for_transport_and_unrelated_errors() {
        // Transient transport failures never match — retrying after stripping
        // images would silently destroy recoverable media.
        assert!(!looks_like_image_rejection(&anyhow::Error::msg(
            "HTTP 502: bad gateway from upstream"
        )));
        assert!(!looks_like_image_rejection(&anyhow::Error::msg(
            "connection reset by peer"
        )));
        // Request-shape rejections that do not blame media stay untouched.
        assert!(!looks_like_image_rejection(&anyhow::Error::msg(
            "HTTP 400: tools.0.function.parameters must be an object"
        )));
        // Media wording without a rejection shape (e.g. rate limits on vision
        // models) must not trigger quarantine.
        assert!(!looks_like_image_rejection(&anyhow::Error::msg(
            "HTTP 429: rate limit exceeded for image model, retry later"
        )));
    }

    #[tokio::test]
    async fn image_rejection_recovery_strips_markers_and_keeps_text() {
        let mut history = vec![
            ChatMessage::system("system"),
            ChatMessage::user("look at this [IMAGE:/tmp/photo.png] please"),
            ChatMessage::assistant("cannot see it yet"),
            ChatMessage::user("and this one [IMAGE:data:image/jpeg;base64,QUJD] too"),
        ];
        let err = anyhow::Error::msg(
            "HTTP 400: Invalid image: the requested image could not be processed",
        );

        assert!(try_recover_image_rejection(&mut history, &err, 0));
        assert_eq!(history.len(), 4);
        assert_eq!(
            history[1].content,
            format!(
                "look at this {} please",
                omnesagent_providers::multimodal::MEDIA_PLACEHOLDER
            )
        );
        assert!(!history[1].content.contains("[IMAGE:"));
        assert!(!history[3].content.contains("[IMAGE:"));
        assert!(history[3].content.contains("and this one"));
        assert!(history[3].content.contains("too"));
    }

    #[tokio::test]
    async fn image_recovery_untouched_for_unrelated_errors_and_marker_free_history() {
        // Unrelated error: history must not be modified.
        let mut history = vec![ChatMessage::user("look [IMAGE:/tmp/photo.png]")];
        let err = anyhow::Error::msg("HTTP 502: bad gateway");
        assert!(!try_recover_image_rejection(&mut history, &err, 0));
        assert!(history[0].content.contains("[IMAGE:/tmp/photo.png]"));

        // Image-shaped error but nothing to quarantine: report no recovery.
        let mut clean = vec![ChatMessage::user("plain text only")];
        let image_err = anyhow::Error::msg("HTTP 400: invalid image payload");
        assert!(!try_recover_image_rejection(&mut clean, &image_err, 0));
        assert_eq!(clean[0].content, "plain text only");
    }

    fn overflowing_history() -> Vec<ChatMessage> {
        let big = "x".repeat(4000);
        let mut h = vec![ChatMessage::system("system")];
        for i in 0..6 {
            h.push(ChatMessage::user(format!("turn {i} {big}").as_str()));
            h.push(ChatMessage::assistant(format!("reply {i} {big}").as_str()));
        }
        h
    }

    /// The `CompactingContext` lifecycle state is only reachable through this
    /// recovery path, so it must be exercised with a live draft channel rather
    /// than the `None` sender the other cases use — otherwise the state is
    /// never emitted by any test and only appears in the enumeration tables.
    #[tokio::test]
    async fn recovery_emits_compacting_context_lifecycle_to_the_draft_channel() {
        let mut history = overflowing_history();
        let err = anyhow::Error::msg("maximum context length exceeded");
        let (delta_tx, mut delta_rx) = tokio::sync::mpsc::channel(8);
        let observer = NoopObserver;

        let recovered = try_recover_context_overflow(
            &mut history,
            &err,
            1,
            None,
            Some(&delta_tx),
            &observer,
            32_000,
        )
        .await;

        assert!(recovered, "an overflowing history must trim and recover");
        let delta = delta_rx
            .try_recv()
            .expect("context recovery must emit a lifecycle delta");
        assert!(
            matches!(
                delta,
                super::super::events::StreamDelta::Lifecycle(ProgressEvent::CompactingContext)
            ),
            "context recovery must emit the typed CompactingContext state, got {delta:?}"
        );
    }

    /// An unrelated provider error is not a compaction trigger at all.
    #[tokio::test]
    async fn unrecoverable_error_emits_no_compacting_context_lifecycle() {
        let mut history = vec![ChatMessage::system("system")];
        let err = anyhow::Error::msg("some unrelated provider failure");
        let (delta_tx, mut delta_rx) = tokio::sync::mpsc::channel(8);
        let observer = NoopObserver;

        let recovered = try_recover_context_overflow(
            &mut history,
            &err,
            1,
            None,
            Some(&delta_tx),
            &observer,
            32_000,
        )
        .await;

        assert!(!recovered, "a non-overflow error must not report recovery");
        assert!(
            delta_rx.try_recv().is_err(),
            "no lifecycle state may be emitted when compaction never ran"
        );
    }

    /// The case that matters for state accuracy: a genuine context overflow
    /// that cannot be trimmed, because a single oversized turn leaves nothing
    /// to drop. Recognizing the overflow must not announce compaction, or the
    /// user is told the agent is compacting when it provably cannot.
    #[tokio::test]
    async fn overflow_that_cannot_trim_emits_no_compacting_context_lifecycle() {
        // One system message plus a single user turn: `trim_to_recent_turns`
        // always keeps the current turn, so there is no whole turn to drop.
        let mut history = vec![
            ChatMessage::system("system"),
            ChatMessage::user(format!("only turn {}", "x".repeat(40_000)).as_str()),
        ];
        let before = history.clone();
        let err = anyhow::Error::msg("maximum context length exceeded");
        let (delta_tx, mut delta_rx) = tokio::sync::mpsc::channel(8);
        let observer = NoopObserver;

        let recovered = try_recover_context_overflow(
            &mut history,
            &err,
            1,
            None,
            Some(&delta_tx),
            &observer,
            32_000,
        )
        .await;

        assert!(
            !recovered,
            "an overflow with a single turn cannot be recovered"
        );
        assert_eq!(
            history.len(),
            before.len(),
            "nothing was trimmable, so history must be unchanged"
        );
        assert!(
            delta_rx.try_recv().is_err(),
            "recognizing an overflow must not announce compaction that cannot happen"
        );
    }

    #[tokio::test]
    async fn recovery_emits_history_trimmed_event_on_trim() {
        let mut history = overflowing_history();
        let err = anyhow::Error::msg("maximum context length exceeded");
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let observer = NoopObserver;

        let recovered =
            try_recover_context_overflow(&mut history, &err, 1, Some(&tx), None, &observer, 32_000)
                .await;

        assert!(recovered, "an overflowing history must trim and recover");
        // The retried history must carry the model-visible breadcrumb after the
        // leading system messages, matching the turn-boundary contract.
        let breadcrumb_text = crate::i18n::get_required_cli_string("history-trim-breadcrumb");
        assert!(
            history.iter().any(|m| m.content == breadcrumb_text),
            "recovery must insert the breadcrumb so the model sees the trim"
        );
        let event = rx.try_recv().expect("recovery must emit a TurnEvent");
        match event {
            omnesagent_api::agent::TurnEvent::HistoryTrimmed {
                dropped_messages,
                kept_turns,
                reason,
            } => {
                assert!(dropped_messages > 0, "must report dropped messages");
                assert!(kept_turns >= 1, "must keep at least the current turn");
                assert_eq!(
                    reason,
                    crate::i18n::get_required_cli_string("history-trim-reason-budget")
                );
            }
            other => panic!("expected HistoryTrimmed, got {other:?}"),
        }
    }

    /// I3.3: a forced trim must pin a Budgeted Greedy resume-state carrying the
    /// most valuable dropped facts (the standing request and the open tool
    /// error), so the model recovers them without replaying the turns.
    #[tokio::test]
    async fn recovery_pins_a_resume_state_of_dropped_facts() {
        let big = "x".repeat(4000);
        let assistant_edit = serde_json::json!({
            "content": "",
            "tool_calls": [{"id": "c1", "name": "file_edit", "arguments": "{\"path\":\"policy.rs\"}"}],
        })
        .to_string();
        let tool_error = serde_json::json!({
            "tool_call_id": "c2",
            "content": "error: compile failed in build.rs",
        })
        .to_string();
        let mut history = vec![
            ChatMessage::system("system"),
            ChatMessage::user(format!("please fix the build {big}").as_str()),
            ChatMessage::assistant("working on it"),
            ChatMessage::assistant(assistant_edit),
            ChatMessage::tool(tool_error),
            ChatMessage::assistant(format!("reply {big}").as_str()),
            ChatMessage::user(format!("still failing {big}").as_str()),
            ChatMessage::assistant("looking"),
        ];
        let err = anyhow::Error::msg("maximum context length exceeded");
        let observer = NoopObserver;

        let recovered = try_recover_context_overflow(
            &mut history,
            &err,
            1,
            None,
            None,
            &observer,
            32_000,
        )
        .await;
        assert!(recovered, "an overflowing history must trim and recover");
        let state = history
            .iter()
            .find(|m| m.content.starts_with("[resume_state]"))
            .expect("recovery must pin a resume-state message");
        assert!(state.content.contains("[toolerr]"), "open error must survive");
        assert!(state.content.contains("[edit]"), "edited file must survive");
        assert!(state.content.contains("[prompt]"), "standing request must survive");
        assert!(state.content.ends_with("[/resume_state]"));
    }

    #[tokio::test]
    async fn floor_exceeds_budget_single_turn_does_not_recover() {
        // the system prompt + tool definitions alone dominate
        // the budget and only one turn exists. Recovery must NOT loop — it
        // returns false (nothing left to drop) so the caller breaks instead of
        // re-running the same turn forever.
        let big = "x".repeat(8000);
        let mut history = vec![
            ChatMessage::system(format!("system {big}").as_str()),
            ChatMessage::user("only turn"),
            ChatMessage::assistant("reply"),
        ];
        let err = anyhow::Error::msg("maximum context length exceeded");
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let observer = NoopObserver;

        let recovered =
            try_recover_context_overflow(&mut history, &err, 1, Some(&tx), None, &observer, 100)
                .await;

        assert!(
            !recovered,
            "single-turn floor overflow must not retry (no #5808 loop)"
        );
        assert!(
            rx.try_recv().is_err(),
            "no trim event when nothing can be dropped"
        );
        // The system floor must dominate the recovery budget — this is what
        // makes the new remediation branch fire.
        assert!(
            crate::agent::history::estimate_system_floor_tokens(&history)
                >= estimate_history_tokens(&history) * 2 / 3,
            "system floor should dominate the recovery budget in the #5808 case"
        );
    }

    #[tokio::test]
    async fn non_overflow_error_is_not_recovered_and_emits_nothing() {
        let mut history = overflowing_history();
        let err = anyhow::Error::msg("some unrelated provider error");
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let observer = NoopObserver;

        let recovered =
            try_recover_context_overflow(&mut history, &err, 1, Some(&tx), None, &observer, 32_000)
                .await;

        assert!(!recovered, "a non-overflow error must not trigger recovery");
        assert!(rx.try_recv().is_err(), "no event on the non-overflow path");
    }

    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn floor_exceeds_budget_emits_event_with_resolved_budget_and_remediation() {
        // Serialize against the broadcast-hook tests for the whole test: we drive
        // `record!` -> LogCaptureLayer -> broadcast hook, and a parallel
        // `clear_broadcast_hook` would otherwise drop our event.
        let _hook_guard = omnesagent_log::__private_test_hook_lock();
        omnesagent_log::try_install_capture_subscriber();
        let mut rx = omnesagent_log::subscribe_or_install();

        // System prompt + tool definitions dominate; a single turn means nothing
        // can be trimmed, so the floor-dominates-budget remediation branch fires.
        let big = "x".repeat(8000);
        let mut history = vec![
            ChatMessage::system(format!("system {big}").as_str()),
            ChatMessage::user("only turn"),
            ChatMessage::assistant("reply"),
        ];
        let err = anyhow::Error::msg("maximum context length exceeded");
        let observer = NoopObserver;
        let budget = 100usize;

        // Drain any pre-existing broadcast traffic from parallel tests.
        while rx.try_recv().is_ok() {}

        let recovered =
            try_recover_context_overflow(&mut history, &err, 1, None, None, &observer, budget)
                .await;
        assert!(!recovered, "floor-dominates overflow must not recover");

        // Read the emitted `context_floor_exceeds_budget` record within a 2s
        // deadline, tolerating `Lagged` from parallel broadcast traffic.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let record = loop {
            if std::time::Instant::now() >= deadline {
                panic!("did not observe the context_floor_exceeds_budget record in time");
            }
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let step = remaining.min(std::time::Duration::from_millis(50));
            match tokio::time::timeout(step, rx.recv()).await {
                Ok(Ok(value)) => {
                    if value
                        .get("attributes")
                        .and_then(|a| a.get("error_key"))
                        .and_then(|v| v.as_str())
                        == Some("context_floor_exceeds_budget")
                    {
                        break value;
                    }
                }
                Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {}
                Ok(Err(tokio::sync::broadcast::error::RecvError::Closed)) => {
                    panic!("broadcast closed before the record arrived")
                }
                Err(_elapsed) => {}
            }
        };

        let attrs = record.get("attributes").expect("record carries attributes");
        // The recorded budget is the RESOLVED budget passed in, not the local
        // 2/3-of-current recovery budget.
        assert_eq!(
            attrs.get("budget").and_then(|v| v.as_u64()),
            Some(budget as u64),
            "emitted budget must be the resolved effective budget"
        );
        assert!(
            attrs.get("system_floor").and_then(|v| v.as_u64()).unwrap() >= budget as u64,
            "system_floor must meet or exceed the resolved budget in this branch"
        );
        // The visible message names the resolved budget and the runtime-profile
        // surface, and never the inert agent.max_context_tokens wording.
        let message = record
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        assert!(
            message.contains("100"),
            "remediation message must name the resolved budget: {message}"
        );
        assert!(
            message.contains("[runtime_profiles"),
            "remediation message must name the runtime-profile surface: {message}"
        );
        assert!(
            !message.contains("agent.max_context_tokens"),
            "remediation message must not reference the inert knob: {message}"
        );

        omnesagent_log::clear_broadcast_hook();
    }
}
