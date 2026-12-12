//! The runner: builds an isolated agent per case, drives it, and grades it.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use omnesagent_api::model_provider::ModelProvider;
use omnesagent_config::schema::MemoryConfig;
use omnesagent_memory::{Memory, create_memory};
use omnesagent_runtime::agent::agent::Agent;
use omnesagent_runtime::agent::dispatcher::NativeToolDispatcher;

use crate::Mode;
use crate::case::{LlmTrace, load_suite_lenient};
use crate::grader::evaluate_expects;
use crate::observer::RecordingObserver;
use crate::record::RunRecord;
use crate::replay::TraceLlmProvider;
use crate::report::{CaseReport, SuiteReport};
use crate::tools::default_tools;

/// Run every `*.json` trace fixture in `dir` and return an aggregated report.
///
/// A fixture that fails to parse is reported as a failing case rather than
/// aborting the suite: one broken trace must not hide the results of its
/// healthy neighbours.
pub async fn run_suite(dir: &Path, mode: Mode) -> anyhow::Result<SuiteReport> {
    run_suite_with_records(dir, mode, None).await
}

/// Like [`run_suite`], but additionally persists each case's [`RunRecord`] under
/// `record_dir` (when provided) so the suite can be re-graded later with zero
/// executor calls (`omnesagent eval run --regrade <dir>`).
pub async fn run_suite_with_records(
    dir: &Path,
    mode: Mode,
    record_dir: Option<&Path>,
) -> anyhow::Result<SuiteReport> {
    if mode == Mode::Live {
        anyhow::bail!("live mode is not implemented yet (Phase 0 supports --mode replay only)");
    }

    let fixtures = load_suite_lenient(dir)?;
    if fixtures.is_empty() {
        anyhow::bail!("no *.json trace fixtures found in {}", dir.display());
    }

    let suite_started = Instant::now();
    let mut cases = Vec::with_capacity(fixtures.len());
    for fixture in fixtures {
        let source = fixture
            .path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("<unknown>")
            .to_string();
        // The file stem is the record key: `--regrade` pairs a stored record with
        // the fixture of the same stem.
        let stem = fixture
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("<unknown>")
            .to_string();

        let case = match fixture.trace {
            None => CaseReport {
                // The trace never parsed, so there is no `model_name` — the file
                // stem keeps the report readable and points at the fixture.
                name: stem,
                source,
                grades: vec![],
                error: Some(
                    fixture
                        .error
                        .unwrap_or_else(|| "fixture failed to load".into()),
                ),
                input_tokens: 0,
                output_tokens: 0,
                duration_ms: 0,
            },
            Some(trace) => {
                let name = trace.model_name.clone();
                let case_started = Instant::now();
                let mut report = match run_case(&trace).await {
                    Ok(record) => {
                        if let Some(record_dir) = record_dir {
                            crate::store::save_record(record_dir, &stem, &record)?;
                        }
                        CaseReport {
                            name,
                            source,
                            grades: evaluate_expects(&trace.expects, &record),
                            error: None,
                            input_tokens: record.input_tokens,
                            output_tokens: record.output_tokens,
                            duration_ms: 0,
                        }
                    }
                    Err(e) => CaseReport {
                        name,
                        source,
                        grades: vec![],
                        error: Some(e.to_string()),
                        input_tokens: 0,
                        output_tokens: 0,
                        duration_ms: 0,
                    },
                };
                report.duration_ms = case_started.elapsed().as_millis() as u64;
                report
            }
        };
        cases.push(case);
    }

    Ok(SuiteReport {
        cases,
        suite_dir: dir.display().to_string(),
        mode: mode.to_string(),
        duration_ms: suite_started.elapsed().as_millis() as u64,
    })
}

/// Re-grade previously recorded runs against the suite's current expectations
/// **without invoking the executor** — no provider, no agent loop, no network.
///
/// Each fixture in `suite_dir` is paired with the record of the same file stem
/// under `records_dir`. A fixture with no recorded run is reported as a failing
/// case so a dropped record is visible rather than silently skipped.
pub fn regrade(records_dir: &Path, suite_dir: &Path) -> anyhow::Result<SuiteReport> {
    let records = crate::store::load_records(records_dir)?;
    let fixtures = load_suite_lenient(suite_dir)?;
    if fixtures.is_empty() {
        anyhow::bail!("no *.json trace fixtures found in {}", suite_dir.display());
    }

    let suite_started = Instant::now();
    let mut cases = Vec::with_capacity(fixtures.len());
    for fixture in fixtures {
        let source = fixture
            .path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("<unknown>")
            .to_string();
        let stem = fixture
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("<unknown>")
            .to_string();

        let case = match fixture.trace {
            None => CaseReport {
                name: stem,
                source,
                grades: vec![],
                error: Some(
                    fixture
                        .error
                        .unwrap_or_else(|| "fixture failed to load".into()),
                ),
                input_tokens: 0,
                output_tokens: 0,
                duration_ms: 0,
            },
            Some(trace) => match records.iter().find(|r| r.case == stem) {
                Some(recorded) => {
                    let record = &recorded.record;
                    CaseReport {
                        name: trace.model_name.clone(),
                        source,
                        grades: evaluate_expects(&trace.expects, record),
                        error: None,
                        input_tokens: record.input_tokens,
                        output_tokens: record.output_tokens,
                        duration_ms: 0,
                    }
                }
                None => CaseReport {
                    name: trace.model_name.clone(),
                    source,
                    grades: vec![],
                    error: Some(format!(
                        "no recorded run for case '{stem}' in {}",
                        records_dir.display()
                    )),
                    input_tokens: 0,
                    output_tokens: 0,
                    duration_ms: 0,
                },
            },
        };
        cases.push(case);
    }

    Ok(SuiteReport {
        cases,
        suite_dir: suite_dir.display().to_string(),
        mode: "regrade".to_string(),
        duration_ms: suite_started.elapsed().as_millis() as u64,
    })
}

/// Replay a single trace through a freshly built, isolated agent and capture the run.
pub async fn run_case(trace: &LlmTrace) -> anyhow::Result<RunRecord> {
    // Each case gets an isolated temp workspace and an ephemeral "none" memory
    // backend so cases cannot observe one another.
    let tmp = tempfile::tempdir()?;

    let mem_cfg = MemoryConfig {
        backend: "none".into(),
        ..MemoryConfig::default()
    };
    let memory: Arc<dyn Memory> = Arc::from(create_memory(&mem_cfg, tmp.path(), None)?);

    let observer = Arc::new(RecordingObserver::new());
    let replay = TraceLlmProvider::from_trace(trace);
    let replay_handle = replay.handle();
    let provider: Box<dyn ModelProvider> = Box::new(replay);

    // The engine's tool registry is sealed (`ScopedToolRegistry`), mintable only
    // through the one assembly seam. Route the eval harness's fixed tool set
    // through it with a permissive default policy so `assemble` is an identity
    // over `default_tools()` (nothing added, nothing dropped): the eval agent
    // sees exactly the same tools as before the seal. Every assembly divergence
    // is off (no peripherals / MCP / skills / memory-strip), so the config,
    // alias, and runtime are never read beyond satisfying the signature.
    let eval_config = omnesagent_config::schema::Config::default();
    let eval_security = Arc::new(omnesagent_config::policy::SecurityPolicy::default());
    let eval_registry = omnesagent_runtime::tools::scoped::ScopedToolRegistry::assemble(
        omnesagent_runtime::tools::scoped::ScopedAssembly {
            config: &eval_config,
            agent_alias: "eval",
            security: &eval_security,
            built: omnesagent_runtime::tools::AllToolsResult::from_prebuilt_tools(default_tools()),
            skills: &[],
            runtime: Arc::new(omnesagent_runtime::platform::NativeRuntime::new()),
            caller_allowed: None,
            connect_mcp: false,
            connect_peripherals: false,
            exclude_memory: false,
            acp_delivery: false,
            list_deferred_mcp_specs: false,
            emit_assembly_logs: false,
            mcp_registry: None,
        },
    )
    .await
    .registry;

    let mut agent = Agent::builder()
        .model_provider(provider)
        .tools(eval_registry)
        .memory(memory)
        .observer(observer.clone())
        .tool_dispatcher(Box::new(NativeToolDispatcher))
        .workspace_dir(tmp.path().to_path_buf())
        .build()?;

    let mut final_response = String::new();
    for (turn_index, turn) in trace.turns.iter().enumerate() {
        final_response = agent.turn(&turn.user_input).await?;
        // Enforce the turn boundary: every step scripted for this turn must have been
        // consumed before the next turn begins, so responses cannot bleed across turns.
        replay_handle.finish_turn(turn_index)?;
    }

    let (input_tokens, output_tokens) = observer.tokens();
    Ok(RunRecord {
        final_response,
        history: agent.history().to_vec(),
        tools_called: observer.tool_names(),
        all_tools_succeeded: observer.all_tools_succeeded(),
        input_tokens,
        output_tokens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMOKE: &str = r#"{
        "model_name": "test-smoke-greeting",
        "turns": [{
            "user_input": "Hello, how are you?",
            "steps": [{ "response": { "type": "text", "content": "Hello! I'm doing well.", "input_tokens": 20, "output_tokens": 15 } }]
        }],
        "expects": { "response_contains": ["Hello"], "response_not_contains": ["error"], "max_tool_calls": 0 }
    }"#;

    const ECHO: &str = r#"{
        "model_name": "test-single-tool-echo",
        "turns": [{
            "user_input": "Echo hello for me",
            "steps": [
                { "response": { "type": "tool_calls", "tool_calls": [{ "id": "call_1", "name": "echo", "arguments": {"message": "hello"} }], "input_tokens": 30, "output_tokens": 15 } },
                { "response": { "type": "text", "content": "The echo tool said: hello", "input_tokens": 50, "output_tokens": 10 } }
            ]
        }],
        "expects": { "response_contains": ["hello"], "tools_used": ["echo"], "max_tool_calls": 1, "all_tools_succeeded": true }
    }"#;

    #[tokio::test]
    async fn replays_text_only_trace() {
        let trace: LlmTrace = serde_json::from_str(SMOKE).unwrap();
        let record = run_case(&trace).await.unwrap();
        assert!(record.final_response.contains("Hello"));
        assert!(record.tools_called.is_empty());
        let grades = evaluate_expects(&trace.expects, &record);
        assert!(grades.iter().all(|g| g.passed), "grades: {grades:?}");
    }

    #[tokio::test]
    async fn replays_tool_call_trace() {
        let trace: LlmTrace = serde_json::from_str(ECHO).unwrap();
        let record = run_case(&trace).await.unwrap();
        assert_eq!(record.tools_called, vec!["echo".to_string()]);
        assert!(record.all_tools_succeeded);
        // Scripted usage must reach the record so the report can surface it.
        assert_eq!(record.input_tokens, 80, "echo trace scripts 30+50 input");
        assert_eq!(record.output_tokens, 25, "echo trace scripts 15+10 output");
        let grades = evaluate_expects(&trace.expects, &record);
        assert!(grades.iter().all(|g| g.passed), "grades: {grades:?}");
    }

    #[tokio::test]
    async fn corrupt_fixture_is_a_failing_case_not_a_suite_abort() {
        // A broken fixture must not hide the result of its healthy neighbour.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a_ok.json"),
            r#"{"model_name":"ok-case","turns":[{"user_input":"Hi","steps":[{"response":{"type":"text","content":"Hello!"}}]}],"expects":{"response_contains":["Hello"]}}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("b_broken.json"), r#"{"model_name": BAD"#).unwrap();

        let report = run_suite(dir.path(), Mode::Replay).await.unwrap();
        assert_eq!(report.cases.len(), 2);
        assert!(
            report.cases[0].passed(),
            "healthy case: {:?}",
            report.cases[0]
        );
        assert!(!report.cases[1].passed());
        let err = report.cases[1].error.as_deref().unwrap_or_default();
        assert!(err.contains("parsing trace fixture"), "got: {err}");
        assert_eq!(report.cases[1].name, "b_broken");
        assert!(!report.all_passed());
    }

    #[tokio::test]
    async fn suite_report_carries_run_context_and_usage() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("echo.json"), ECHO).unwrap();

        let report = run_suite(dir.path(), Mode::Replay).await.unwrap();
        assert_eq!(report.mode, "replay");
        assert_eq!(report.suite_dir, dir.path().display().to_string());
        assert!(report.duration_ms > 0 || !report.cases.is_empty());
        let case = &report.cases[0];
        assert_eq!(case.source, "echo.json");
        assert_eq!(case.input_tokens, 80, "tokens reach the report");
        assert_eq!(case.output_tokens, 25, "tokens reach the report");
    }

    #[tokio::test]
    async fn live_mode_is_rejected_in_phase_0() {
        let dir = tempfile::tempdir().unwrap();
        let err = run_suite(dir.path(), Mode::Live).await.unwrap_err();
        assert!(err.to_string().contains("live mode is not implemented"));
    }

    #[tokio::test]
    async fn records_persist_and_regrade_without_the_executor() {
        let suite = tempfile::tempdir().unwrap();
        let records = tempfile::tempdir().unwrap();
        std::fs::write(suite.path().join("echo.json"), ECHO).unwrap();

        let report = run_suite_with_records(suite.path(), Mode::Replay, Some(records.path()))
            .await
            .unwrap();
        assert!(report.all_passed(), "report: {report:?}");

        let saved = crate::store::load_records(records.path()).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].case, "echo");

        // Re-grading the persisted record yields the same verdicts with no re-run.
        let regraded = regrade(records.path(), suite.path()).unwrap();
        assert_eq!(regraded.mode, "regrade");
        assert!(regraded.all_passed(), "regraded: {regraded:?}");
        assert_eq!(regraded.cases[0].input_tokens, report.cases[0].input_tokens);
    }

    #[tokio::test]
    async fn regrade_flags_a_missing_record_as_a_failing_case() {
        let suite = tempfile::tempdir().unwrap();
        let records = tempfile::tempdir().unwrap();
        std::fs::write(suite.path().join("echo.json"), ECHO).unwrap();

        let report = regrade(records.path(), suite.path()).unwrap();
        assert!(!report.all_passed());
        let err = report.cases[0].error.as_deref().unwrap_or_default();
        assert!(err.contains("no recorded run"), "got: {err}");
    }

    const MULTI_TURN: &str = r#"{
        "model_name": "test-multi-turn",
        "turns": [
            { "user_input": "Hi", "steps": [{ "response": { "type": "text", "content": "Hello there." } }] },
            { "user_input": "And goodbye?", "steps": [{ "response": { "type": "text", "content": "Goodbye!" } }] }
        ],
        "expects": {}
    }"#;

    #[tokio::test]
    async fn replays_multi_turn_trace_in_order() {
        let trace: LlmTrace = serde_json::from_str(MULTI_TURN).unwrap();
        let record = run_case(&trace).await.unwrap();
        // The final response comes from the *last* turn, proving turns replay in order
        // with each turn's step consumed within its own boundary.
        assert!(
            record.final_response.contains("Goodbye"),
            "final response: {:?}",
            record.final_response
        );
    }

    #[tokio::test]
    async fn over_specified_turn_is_an_error() {
        // The turn declares two steps but the agent makes a single chat() call, so the
        // extra step is left unconsumed. Under the old flat queue this passed silently;
        // now it must surface as a turn-scoped error rather than bleed into a next turn.
        let trace: LlmTrace = serde_json::from_str(
            r#"{
                "model_name": "test-over-specified",
                "turns": [{ "user_input": "Hi", "steps": [
                    { "response": { "type": "text", "content": "Hello there." } },
                    { "response": { "type": "text", "content": "unused extra step" } }
                ] }],
                "expects": {}
            }"#,
        )
        .unwrap();
        let err = match run_case(&trace).await {
            Ok(_) => panic!("expected an error: an over-specified turn left a step unconsumed"),
            Err(e) => e,
        };
        let msg = err.to_string();
        assert!(
            msg.contains("over-specifies") || msg.contains("never requested"),
            "unexpected error: {msg}"
        );
    }
}
