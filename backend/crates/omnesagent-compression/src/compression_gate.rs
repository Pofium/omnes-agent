//! I3.4: optional System One compression gate (Ф-I3), pure decision surface.
//!
//! This module holds the parts of the gate that need no model: the byte band in
//! which a tool output is worth a System One round-trip, the prompt of the
//! typed `Question::Score` it is asked, and how the scored answer is read back
//! into a compress / deliver-whole verdict.
//!
//! The async model call itself lives in the runtime
//! (`agent::turn::compression_gate`), which owns the `SharedSystemOne` handle.
//! Keeping the call out of this crate avoids a dependency from the compression
//! layer onto the inference layer.

/// Lower bound (inclusive) of the gate band. Outputs smaller than this pass
/// through too cheaply to justify a model round-trip.
pub const GATE_MIN_BYTES: usize = 4 * 1024;

/// Upper bound (inclusive) of the gate band. Larger outputs are always offloaded
/// by the compressor, so asking the model would only add latency.
pub const GATE_MAX_BYTES: usize = 32 * 1024;

/// Question id used for the gate's typed Score question.
pub const GATE_QUESTION_ID: &str = "compress_tool_output";

/// Score resolution used for the gate (`Question::score` clamps to `2..=8`).
pub const GATE_LEVELS: u8 = 5;

/// Score level at or above which the gate asks for compression. Levels run from
/// `1` (deliver the output whole) to `GATE_LEVELS` (compress / offload hard).
pub const GATE_COMPRESS_LEVEL: u8 = 3;

/// Whether `bytes` falls in the 4–32 KiB band where the S1 gate is consulted.
#[must_use]
pub fn in_gate_band(bytes: usize) -> bool {
    (GATE_MIN_BYTES..=GATE_MAX_BYTES).contains(&bytes)
}

/// Prompt shown to System One for a tool output of `bytes` bytes. The output
/// body is passed as the decision *state*, so it is not repeated here.
#[must_use]
pub fn gate_prompt(bytes: usize) -> String {
    format!(
        "A tool returned {bytes} bytes of output. Score how strongly it should be compressed \
         before it enters the conversation: 1 = keep it whole (the exact bytes matter), \
         {GATE_LEVELS} = compress or offload aggressively (only the gist matters)."
    )
}

/// Maps a System One Score answer to the gate verdict: `true` = compress (or
/// offload), `false` = deliver the output whole.
#[must_use]
pub fn verdict_from_level(level: u8) -> bool {
    level >= GATE_COMPRESS_LEVEL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_is_inclusive_on_both_edges() {
        assert!(!in_gate_band(GATE_MIN_BYTES - 1));
        assert!(in_gate_band(GATE_MIN_BYTES));
        assert!(in_gate_band(GATE_MAX_BYTES));
        assert!(!in_gate_band(GATE_MAX_BYTES + 1));
    }

    #[test]
    fn verdict_compresses_at_and_above_the_threshold() {
        assert!(!verdict_from_level(GATE_COMPRESS_LEVEL - 1));
        assert!(verdict_from_level(GATE_COMPRESS_LEVEL));
        assert!(verdict_from_level(GATE_LEVELS));
    }

    #[test]
    fn prompt_names_the_byte_count_and_top_level() {
        let prompt = gate_prompt(GATE_MIN_BYTES);
        assert!(prompt.contains(&GATE_MIN_BYTES.to_string()));
        assert!(prompt.contains(&GATE_LEVELS.to_string()));
    }
}
