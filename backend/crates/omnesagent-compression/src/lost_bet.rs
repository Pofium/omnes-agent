//! Per-session lost-bet tracking for the compression layer (Ф-I3, I3.1).
//!
//! A *bet* is placed whenever the compressor shrinks a tool output down to a
//! `<<ccr:{hash} ...>>` marker: the layer bets the model will not need the
//! omitted bytes. When the model instead pays to recover them — it calls
//! `ccr_search` or `ccr_retrieve` on that hash within [`LOST_BET_WINDOW_TURNS`]
//! turns — the bet is *lost*. A lost bet raises that tool's own compression
//! limits for the rest of the session, so the next output of the same tool
//! survives intact instead of being offloaded again.
//!
//! The tracker is pure session state (no I/O, no clock): callers drive it from
//! the turn loop (`note_bet` after an offload, `observe_retrieval` when a CCR
//! tool runs) and read the adaptive limits back through [`LostBetTracker::
//! json_rows_for`] / [`LostBetTracker::log_lines_for`]. When the tracker is
//! shared across sessions, callers must namespace the key by session id.

use std::collections::HashMap;

/// A retrieval this many turns (or fewer) after the compression counts as a
/// lost bet. Two turns is the reference window from the `context-mode`
/// lost-bet algorithm.
pub const LOST_BET_WINDOW_TURNS: u64 = 2;
/// Baseline JSON-array row cap for a tool that has never lost a bet.
pub const DEFAULT_JSON_ROWS: usize = 30;
/// Baseline log-line cap for a tool that has never lost a bet.
pub const DEFAULT_LOG_LINES: usize = 60;
/// Ceiling the JSON-array row cap may adapt up to.
pub const MAX_JSON_ROWS: usize = 480;
/// Ceiling the log-line cap may adapt up to.
pub const MAX_LOG_LINES: usize = 960;

/// Per-session memory of compression bets and the tools that lost them.
#[derive(Debug, Default, Clone)]
pub struct LostBetTracker {
    /// Tool key -> turn at which its output was last compressed to a marker.
    pending: HashMap<String, u64>,
    /// Tool key -> number of lost bets observed this session.
    lost: HashMap<String, u32>,
}

impl LostBetTracker {
    /// Creates an empty tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `key`'s output was compressed to a `<<ccr:..>>` marker at
    /// `turn` (the bet). Empty keys (no tool identity) are ignored: a bet with
    /// nothing to attribute it to cannot be recovered later.
    pub fn note_bet(&mut self, key: &str, turn: u64) {
        if key.is_empty() {
            return;
        }
        self.pending.insert(key.to_string(), turn);
    }

    /// Records a `ccr_search`/`ccr_retrieve` at `turn`. Every tool whose bet was
    /// placed within [`LOST_BET_WINDOW_TURNS`] loses it; the newly lost keys are
    /// returned (once each) so the caller can log the adaptation. Bets older
    /// than the window are dropped without being counted.
    pub fn observe_retrieval(&mut self, turn: u64) -> Vec<String> {
        let within: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, bet_turn)| turn.saturating_sub(**bet_turn) <= LOST_BET_WINDOW_TURNS)
            .map(|(key, _)| key.clone())
            .collect();
        let stale: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, bet_turn)| turn.saturating_sub(**bet_turn) > LOST_BET_WINDOW_TURNS)
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            self.pending.remove(&key);
        }
        let mut newly = Vec::with_capacity(within.len());
        for key in within {
            self.pending.remove(&key);
            *self.lost.entry(key.clone()).or_insert(0) += 1;
            newly.push(key);
        }
        newly
    }

    /// Whether `key` has lost at least one bet this session.
    #[must_use]
    pub fn is_lost_bet(&self, key: &str) -> bool {
        self.lost.contains_key(key)
    }

    /// Adaptive JSON-array row cap for `key`.
    #[must_use]
    pub fn json_rows_for(&self, key: &str) -> usize {
        grow(
            DEFAULT_JSON_ROWS,
            self.lost.get(key).copied().unwrap_or(0),
            MAX_JSON_ROWS,
        )
    }

    /// Adaptive log-line cap for `key`.
    #[must_use]
    pub fn log_lines_for(&self, key: &str) -> usize {
        grow(
            DEFAULT_LOG_LINES,
            self.lost.get(key).copied().unwrap_or(0),
            MAX_LOG_LINES,
        )
    }

    /// Drops the in-flight bets while keeping the session's raised limits.
    ///
    /// A new turn loop re-baselines which compressions are still "in flight":
    /// a hash recovered a whole user turn later is not the model reacting to
    /// the offload, so the pending window restarts while the limits a genuine
    /// lost bet already earned persist for the rest of the session.
    pub fn reset_pending(&mut self) {
        self.pending.clear();
    }

    /// Ends the session's bets (a compaction re-baselines the context, so the
    /// old bets no longer describe the model's behaviour).
    pub fn clear(&mut self) {
        self.pending.clear();
        self.lost.clear();
    }
}

/// `base * 1.5^loses`, saturating at `cap`: integer-only, monotonic, and
/// deterministic (one lost bet grows the cap by half again).
fn grow(base: usize, loses: u32, cap: usize) -> usize {
    let mut value = base;
    for _ in 0..loses {
        value += value / 2;
        if value >= cap {
            return cap;
        }
    }
    value.min(cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrieval_within_window_loses_the_bet_and_raises_the_limits() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("shell", 10);

        // A retrieval one turn later (11 - 10 = 1 <= 2) loses the bet.
        assert_eq!(tracker.observe_retrieval(11), vec!["shell".to_string()]);
        assert!(tracker.is_lost_bet("shell"));
        // 30 * 3/2 = 45 rows; 60 * 3/2 = 90 lines.
        assert_eq!(tracker.json_rows_for("shell"), 45);
        assert_eq!(tracker.log_lines_for("shell"), 90);
    }

    #[test]
    fn retrieval_edge_of_window_still_loses_the_bet() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("grep", 5);
        // Exactly two turns later (7 - 5 = 2) is still inside the window.
        assert_eq!(tracker.observe_retrieval(7), vec!["grep".to_string()]);
        assert!(tracker.is_lost_bet("grep"));
    }

    #[test]
    fn retrieval_after_window_is_not_a_lost_bet() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("grep", 5);
        // Three turns later (8 - 5 = 3 > 2): the bet stood, nothing to raise.
        assert!(tracker.observe_retrieval(8).is_empty());
        assert!(!tracker.is_lost_bet("grep"));
        assert_eq!(tracker.json_rows_for("grep"), DEFAULT_JSON_ROWS);
        assert_eq!(tracker.log_lines_for("grep"), DEFAULT_LOG_LINES);
    }

    #[test]
    fn a_bet_is_counted_at_most_once() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("shell", 1);
        assert_eq!(tracker.observe_retrieval(2), vec!["shell".to_string()]);
        // The pending bet is consumed, so a second retrieval adds nothing.
        assert!(tracker.observe_retrieval(2).is_empty());
        assert_eq!(tracker.json_rows_for("shell"), 45);
    }

    #[test]
    fn repeated_lost_bets_grow_then_saturate_at_the_cap() {
        let mut tracker = LostBetTracker::new();
        for turn in 0..40u64 {
            tracker.note_bet("shell", turn);
            tracker.observe_retrieval(turn);
        }
        assert_eq!(tracker.json_rows_for("shell"), MAX_JSON_ROWS);
        assert_eq!(tracker.log_lines_for("shell"), MAX_LOG_LINES);
        // Monotonic: a bounded cap can never exceed the ceiling.
        assert!(tracker.json_rows_for("shell") <= MAX_JSON_ROWS);
    }

    #[test]
    fn unknown_and_empty_keys_stay_at_baseline() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("", 1); // ignored
        assert!(tracker.observe_retrieval(1).is_empty());
        assert_eq!(tracker.json_rows_for("never-seen"), DEFAULT_JSON_ROWS);
        assert!(!tracker.is_lost_bet("never-seen"));
    }

    #[test]
    fn reset_pending_keeps_the_session_limits() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("shell", 1);
        assert_eq!(tracker.observe_retrieval(1), vec!["shell".to_string()]);

        // A fresh turn loop leaves a second bet in flight...
        tracker.note_bet("shell", 9);
        tracker.reset_pending();
        // ...the retrieval no longer matches it (no double count)...
        assert!(tracker.observe_retrieval(9).is_empty());
        // ...but the limit earned earlier this session stands.
        assert!(tracker.is_lost_bet("shell"));
        assert_eq!(tracker.json_rows_for("shell"), 45);
    }

    #[test]
    fn clear_ends_the_session_bets() {
        let mut tracker = LostBetTracker::new();
        tracker.note_bet("shell", 1);
        tracker.observe_retrieval(1);
        assert!(tracker.is_lost_bet("shell"));
        tracker.clear();
        assert!(!tracker.is_lost_bet("shell"));
        assert_eq!(tracker.json_rows_for("shell"), DEFAULT_JSON_ROWS);
    }
}
