# Constraints

Last reviewed: 2026-12-12

This file is the project's quality bar. Read it before writing code; do not
weaken it to make a change pass. Ralph Optimize consults it as a floor guard
([`constraints.rs`](backend/crates/omnesagent-ralph/src/constraints.rs)): before
it commits an optimization `keep`, it checks that the dimensions the evaluator
reported on the same stream did not cross the ratchet recorded below.

## Floor (always enforced, no setup required)

- No new suppression comments: `#[allow(...)]`, `#[allow(dead_code)]`,
  `#[allow(clippy::...)]`, `// rustfmt::skip`.
- No unimplemented work shipped: `todo!()`, `unimplemented!()`, or a stub body
  left where the implementation belongs.
- No skipped or deleted tests without a reason in the commit message.
- No secrets, tokens, credentials, or personal data in source.
- This file does not get weakened to make a change pass.

## Enforced with numbers

Every row names the command that produces the verdict. A dimension with a number
and no command behind it is an aspiration, not a constraint.

| Dimension | Rule | Checked by | Runs at |
|-----------|------|-----------|---------|
| Compile | Zero errors on the default surface | `cargo check --workspace` | every edit |
| Lint | Zero warnings | `cargo clippy --workspace --exclude omnesagent-desktop --all-targets --features ci-all -- -D warnings` | task end, CI |
| Format | rustfmt clean | `cargo fmt --all -- --check` | every edit |
| Tests | Suite green | `cargo test` | task end, CI |
| Binary size | Production binary within the hard limit | `bash backend/scripts/ci/check_binary_size.sh <bin>` | CI |

## Measured, not yet enforced

Read by the Ralph Optimize floor guard. `Today` is the recorded baseline; a
measured value that moves against its direction is a floor violation.

| Metric | Today | Direction |
|--------|-------|-----------|
| clippy_warnings | 0 | must not grow |
| test_count | 10226 | must not fall |
| binary_size_mb | 20 | must not grow |

Each number has a reason:

- **`clippy_warnings`** — the CI lint gate runs clippy with `-D warnings`, so the
  bar is zero warnings and the ratchet freezes it there. An optimization that
  buys a better score by adding warnings is rejected.
- **`test_count`** — 10226 `#[test]` / `#[tokio::test]` attributes across
  `backend/` (measured 2026-12-12). The suite is the bar; the count must not fall
  without the deletion being called out in the commit message.
- **`binary_size_mb`** — the CI safeguard `BINARY_SIZE_HARD_LIMIT` (20 MB) in
  [`check_binary_size.sh`](backend/scripts/ci/check_binary_size.sh).

## Exceptions

| ID | Rule | Path | Reason | Owner | Expires |
|----|------|------|--------|-------|---------|
| | | | | | |
