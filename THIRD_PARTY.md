# THIRD_PARTY.md — Third-party code and dependencies

This file tracks vendored third-party code shipped inside the OmnesAgent
repository, per `PLAN_FILE_EDITOR_ZED.md` §11.13.G4.5. Regular crates.io
dependencies are covered by their own license metadata (`cargo license`);
only *vendored / copied* code is listed here.

---

## floem-editor-core (vendored)

- **Location:** `backend/crates/omnesagent-editor/vendor/editor-core/`
- **Upstream:** <https://github.com/lapce/floem>, subcrate `editor-core`
  (published to crates.io as `floem-editor-core`).
- **Upstream revision:** `1351ffb162faeb8be983f1301d718a0d5fb59c27` (`master`, 2026-09).
- **License:** MIT — Copyright 2023 Floem (see `LICENSE` in the vendor directory).
- **Local changes:** packaging only — standalone `Cargo.toml` (workspace
  inheritance removed, empty `[workspace]` table), unused `ui-events` dependency
  dropped. No source changes. Full details: `VENDOR_NOTES.md` next to the code.

## lapce-xi-rope (crates.io dependency)

- **Used by:** `backend/crates/omnesagent-editor`
- **Version:** `0.4.0`
- **License:** Apache-2.0
- **Role:** rope text storage and `RopeDelta` edit model (the base layer of the
  file editor, `PLAN_FILE_EDITOR_ZED.md` §11.3).

## agent-skills kit — skills, personas and eval harness (adapted)

- **Location:** `.agents/skills/`, `.agents/personas/`, `tools/validate-skills.js`,
  `tools/run-evals.js`, `tools/lib/skill-lint.js`, `evals/` (cases, fixtures, README).
- **Upstream:** <https://github.com/addyosmani/agent-skills> (the "Agent Skills"
  catalog and its evaluation harness), via the `omnes-agent` integration kit in
  `omnes-improvements`.
- **Upstream revision:** `57d90c8` (`--depth 1`, 2026-12-02).
- **License:** MIT — Copyright (c) 2025 Addy Osmani.
- **Local changes:** the Skill Anatomy, Tier-1/Tier-2 tooling and eval-case
  format are ported and re-pointed at this repository's layout
  (`skills/<name>/` → `.agents/skills/<name>/`, `scripts/…` → `tools/…`), reduced
  to the validators that ship here (`validate-skills.js`), and extended with an
  `omnes-providers-guard` skill plus per-skill `evals/cases/*.json`. Not all
  upstream skills, commands, hooks or validators are vendored. The full MIT
  license text is preserved in `THIRD_PARTY_LICENSES/agent-skills-LICENSE`.

## Zed (reference only)

Parts of the editor design follow the behavior of
[zed-industries/zed](https://github.com/zed-industries/zed) at revision
`bda9c0bd43a8d235d82adb01ea5bc875b861ecfc` (GPL-3.0-or-later). Per the owner's
decision recorded in `PLAN_FILE_EDITOR_ZED.md` §2/§11.12, Zed is used as a
behavioral reference; no GPL source is vendored. The Apache-2.0 `sum_tree` crate
may be vendored later (`omnesagent-editor/vendor/sum_tree`) if the Zed-style
display-map model is adopted (phase F1+); it will be registered here.

## Goose (architectural patterns adapted)

- **Location:** `backend/crates/omnesagent-runtime/src/agent/turn/{moim.rs,thinking_recovery.rs,repetition.rs}` (and subsequent S8 modules).
- **Upstream:** <https://github.com/block/goose> (Block Goose agent runtime).
- **License:** Apache-2.0.
- **Local changes:** clean Rust adaptation of Goose's MOIM (`<turn-context>`/`<turn-budget>`), `ThinkingRecovery`, `RepetitionInspector`, `ToolInspectionManager`, and `StateMachine` patterns to OmnesAgent's turn engine.
