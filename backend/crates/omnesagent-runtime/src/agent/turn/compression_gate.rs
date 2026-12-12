//! I3.4: optional System One compression gate (Ф-I3).
//!
//! For a tool output sized in the 4–32 KiB band (see
//! [`omnesagent_compression::in_gate_band`]) the gate asks System One a single
//! typed `Question::Score`: should this output be compressed before it enters
//! the conversation, or delivered whole? The verdict only ever *narrows* the
//! normal compression path — it can skip compression for a mid-sized output
//! whose exact bytes matter, but it never compresses something the compressor
//! would otherwise leave alone.
//!
//! Fail-open is the contract: when System One is disabled or unavailable
//! (`is_available() == false`) every output is compressed exactly as before.

use crate::agent::tool_execution::ToolExecutionOutcome;
use omnesagent_compression::{
    GATE_LEVELS, GATE_QUESTION_ID, gate_prompt, in_gate_band, verdict_from_level,
};
use omnesagent_s1::{
    Answer, ProviderKind, Question, SharedSystemOne, SystemOne, SystemOneConfig, create_system_one,
};

/// Process-global System One handle for the compression gate, built once from
/// the environment. `None` means the gate is inactive — `PROVIDER=off`, the
/// `COMPRESSION_GATE` flag unset, or the provider failed to come up — in which
/// case the gate fails open and the compressor behaves exactly as before.
static S1_GATE: std::sync::LazyLock<Option<SharedSystemOne>> = std::sync::LazyLock::new(|| {
    let config = SystemOneConfig::from_env();
    if !config.compression_gate_enabled || config.provider == ProviderKind::Off {
        return None;
    }
    let s1 = create_system_one(&config);
    if s1.is_available() { Some(s1) } else { None }
});

/// Returns the process-global gate provider, if the gate is active.
pub(crate) fn global_s1_gate() -> Option<&'static SharedSystemOne> {
    S1_GATE.as_ref()
}

/// Asks System One whether `output` should be compressed.
///
/// Returns `Some(true)` to compress, `Some(false)` to deliver the output whole,
/// and `None` when the gate does not apply — the output is outside the band, or
/// System One is unavailable / errored (fail-open: the caller compresses as
/// usual).
pub(crate) async fn gate_verdict(s1: &dyn SystemOne, output: &str) -> Option<bool> {
    if !in_gate_band(output.len()) || !s1.is_available() {
        return None;
    }
    let question = Question::score(GATE_QUESTION_ID, gate_prompt(output.len()), GATE_LEVELS);
    let answers = s1.decide(output, std::slice::from_ref(&question)).await.ok()?;
    let level = answers
        .iter()
        .find(|answer| answer.id() == GATE_QUESTION_ID)
        .and_then(Answer::score_level)?;
    Some(verdict_from_level(level))
}

/// Builds the per-result gate verdicts for one round of tool execution.
///
/// Indexes align with `ordered_results` (a `None` slot stays `None`). An empty
/// vector means the gate is inactive; lookups past its end return `None`, which
/// the collector reads as "compress as usual".
pub(crate) async fn resolve_gate_decisions(
    ordered_results: &[Option<(String, Option<String>, ToolExecutionOutcome)>],
) -> Vec<Option<bool>> {
    let Some(s1) = global_s1_gate() else {
        return Vec::new();
    };
    let mut decisions = vec![None; ordered_results.len()];
    for (index, entry) in ordered_results.iter().enumerate() {
        if let Some((_, _, outcome)) = entry {
            decisions[index] = gate_verdict(s1.as_ref(), &outcome.output).await;
        }
    }
    decisions
}

#[cfg(test)]
mod tests {
    use super::*;
    use omnesagent_compression::{GATE_MAX_BYTES, GATE_MIN_BYTES};
    use omnesagent_s1::{FakeSystemOne, NoOpSystemOne};

    /// Score answer at `level` for the gate question.
    fn score(level: u8) -> Answer {
        let mut probabilities = vec![0.0f32; GATE_LEVELS as usize];
        if let Some(p) = probabilities.get_mut((level.max(1) - 1) as usize) {
            *p = 1.0;
        }
        Answer::Score {
            id: GATE_QUESTION_ID.to_string(),
            selected_level: level,
            probabilities,
            confidence: 1.0,
        }
    }

    fn band_output() -> String {
        "x".repeat(GATE_MIN_BYTES)
    }

    #[tokio::test]
    async fn gate_asks_fake_and_honours_a_compress_verdict() {
        let fake = FakeSystemOne::new().with_canned_answer(GATE_QUESTION_ID, score(GATE_LEVELS));
        assert_eq!(gate_verdict(&fake, &band_output()).await, Some(true));
    }

    #[tokio::test]
    async fn gate_honours_a_keep_whole_verdict() {
        let fake = FakeSystemOne::new().with_canned_answer(GATE_QUESTION_ID, score(1));
        assert_eq!(gate_verdict(&fake, &band_output()).await, Some(false));
    }

    #[tokio::test]
    async fn gate_skips_outputs_outside_the_band() {
        let fake = FakeSystemOne::new();
        assert_eq!(gate_verdict(&fake, &"x".repeat(GATE_MIN_BYTES - 1)).await, None);
        assert_eq!(
            gate_verdict(&fake, &"x".repeat(GATE_MAX_BYTES + 1)).await,
            None
        );
    }

    #[tokio::test]
    async fn gate_fails_open_when_provider_unavailable() {
        let noop = NoOpSystemOne;
        assert_eq!(gate_verdict(&noop, &band_output()).await, None);
    }
}
