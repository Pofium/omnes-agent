//! Deterministic failure fingerprinting, plateau detection, and escalation.
//!
//! Conforms to §7.2, §7.5, FR-A7 of specification, plus Ф-I5.3 (plateau
//! escalation into doubt-driven-development).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Computes a deterministic SHA-256 fingerprint for failed test output.
///
/// Format: sha256(sorted(failed_test_names) + ":" + exit_code)
pub fn compute_failure_fingerprint(failed_tests: &[String], exit_code: i32) -> String {
    let mut sorted = failed_tests.to_vec();
    sorted.sort();

    let mut hasher = Sha256::new();
    for test_name in &sorted {
        hasher.update(test_name.as_bytes());
        hasher.update(b",");
    }
    hasher.update(format!("exit_code:{}", exit_code).as_bytes());
    let result = hasher.finalize();
    format!("sha256:{:x}", result)
}

/// Evaluates whether a task has hit a failure plateau.
///
/// A plateau is reached when the last `window_size` fingerprints for the same task
/// are identical and non-empty.
pub fn is_plateau(fingerprints: &[&str], window_size: usize) -> bool {
    if window_size == 0 || fingerprints.len() < window_size {
        return false;
    }

    let window = &fingerprints[fingerprints.len() - window_size..];
    let first = window[0];
    if first.is_empty() {
        return false;
    }

    window.iter().all(|&fp| fp == first)
}

/// Which adversarial reviewer a plateau escalation should summon (Ф-I5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlateauEscalation {
    /// First plateau on a task: a fresh-context, single-model adversarial review.
    FreshContext,
    /// Second plateau: a cross-model reviewer reached through the cross-CLI.
    CrossModel,
}

impl PlateauEscalation {
    /// Stable token used in events and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            PlateauEscalation::FreshContext => "fresh_context",
            PlateauEscalation::CrossModel => "cross_model",
        }
    }
}

/// Escalation level for the `occurrence`-th plateau on a single task (1-based).
///
/// A repeated plateau means the fresh-context review did not unblock the task,
/// so the second occurrence escalates to a different model.
pub fn escalation_for_plateau(occurrence: usize) -> PlateauEscalation {
    if occurrence <= 1 {
        PlateauEscalation::FreshContext
    } else {
        PlateauEscalation::CrossModel
    }
}

/// Assemble the doubt-driven-development review packet for a plateaued task
/// (Ф-I5.3).
///
/// The packet is deliberately limited to what a *fresh-context* reviewer needs:
/// the `ARTIFACT` (the failing diff plus the failing tests) and the `CONTRACT`
/// (the task's own section from `tasks.md`). It carries **no** attempt history
/// and **no** `CLAIM` block — handing the reviewer the author's conclusion
/// biases it toward agreement (doubt-driven-development, Steps 2–3).
pub fn build_doubt_prompt(artifact_diff: &str, failing_tests: &[String], contract: &str) -> String {
    let failing = if failing_tests.is_empty() {
        "(no test names captured; check the evaluator exit code)".to_string()
    } else {
        failing_tests
            .iter()
            .map(|test| format!("- {test}"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        "Adversarial review. Find what is wrong with this artifact.\n\
         Assume the author is overconfident. Look for:\n\
         - Unstated assumptions\n\
         - Edge cases not handled\n\
         - Hidden coupling or shared state\n\
         - Ways the contract could be violated\n\
         - Existing conventions this might break\n\
         - Failure modes under unexpected input\n\n\
         Do NOT validate. Do NOT summarize. Find issues, or state explicitly that you cannot find any after thorough examination.\n\n\
         ARTIFACT:\n{diff}\n\nfailing tests:\n{failing}\n\nCONTRACT:\n{contract}\n",
        diff = or_empty(artifact_diff),
        contract = or_empty(contract),
    )
}

/// Render an empty section as an explicit placeholder so the reviewer never sees
/// an ambiguous blank slot.
fn or_empty(text: &str) -> &str {
    if text.trim().is_empty() {
        "(empty)"
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fingerprint_deterministic() {
        let failures1 = vec!["test_auth".to_string(), "test_db".to_string()];
        let failures2 = vec!["test_db".to_string(), "test_auth".to_string()];

        let fp1 = compute_failure_fingerprint(&failures1, 101);
        let fp2 = compute_failure_fingerprint(&failures2, 101);

        assert_eq!(fp1, fp2);
        assert!(fp1.starts_with("sha256:"));

        let fp_diff_code = compute_failure_fingerprint(&failures1, 1);
        assert_ne!(fp1, fp_diff_code);
    }

    #[test]
    fn test_plateau_detection() {
        let fps = vec!["sha256:1", "sha256:2", "sha256:2", "sha256:2"];
        assert!(is_plateau(&fps, 3));

        let fps2 = vec!["sha256:1", "sha256:2", "sha256:3", "sha256:2"];
        assert!(!is_plateau(&fps2, 3));

        let fps3 = vec!["sha256:2", "sha256:2"];
        assert!(!is_plateau(&fps3, 3)); // Not enough history
    }

    #[test]
    fn escalation_selects_fresh_context_then_cross_model() {
        assert_eq!(escalation_for_plateau(1), PlateauEscalation::FreshContext);
        assert_eq!(escalation_for_plateau(0), PlateauEscalation::FreshContext);
        assert_eq!(escalation_for_plateau(2), PlateauEscalation::CrossModel);
        assert_eq!(escalation_for_plateau(3), PlateauEscalation::CrossModel);
        assert_eq!(PlateauEscalation::FreshContext.as_str(), "fresh_context");
        assert_eq!(PlateauEscalation::CrossModel.as_str(), "cross_model");
    }

    #[test]
    fn doubt_prompt_carries_artifact_and_contract_without_claim() {
        let diff = "--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-old\n+new\n";
        let failing = vec!["test_parser".to_string(), "test_router".to_string()];
        let contract = "## T-001: Fix parser\n- **done_when:** parser tests pass";

        let prompt = build_doubt_prompt(diff, &failing, contract);

        // ARTIFACT + CONTRACT are present.
        assert!(prompt.contains("ARTIFACT:"), "{prompt}");
        assert!(prompt.contains("CONTRACT:"), "{prompt}");
        assert!(prompt.contains("+new"), "{prompt}");
        assert!(prompt.contains("- test_parser"), "{prompt}");
        assert!(prompt.contains("done_when"), "{prompt}");

        // The adversarial framing is issues-only...
        assert!(prompt.contains("Do NOT validate"), "{prompt}");
        // ...and the packet leaks neither the author's conclusion nor history.
        assert!(!prompt.contains("CLAIM"), "{prompt}");
        assert!(!prompt.contains("attempt"), "{prompt}");
    }

    #[test]
    fn doubt_prompt_marks_empty_sections_explicitly() {
        let prompt = build_doubt_prompt("", &[], "");
        assert!(prompt.contains("ARTIFACT:\n(empty)"), "{prompt}");
        assert!(prompt.contains("CONTRACT:\n(empty)"), "{prompt}");
        assert!(prompt.contains("no test names captured"), "{prompt}");
    }
}
