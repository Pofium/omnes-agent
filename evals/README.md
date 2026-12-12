# Skill Evals

How this repo measures whether its skills actually work: that they **trigger** when they should, **stay distinct** from each other, and **change agent behavior** the way each skill promises.

## Prior art (and what we adopted)

There is no single settled community standard for evaluating `SKILL.md` skills, but two approaches lead:

- **Anthropic's skill-creator v2** defines a per-skill `evals.json` (prompt + `expectations[]`, graded from the transcript) plus trigger-accuracy testing of descriptions against sample prompts. We adopt its [`evals.json` schema](https://github.com/anthropics/skills/tree/main/skills/skill-creator) for our behavioral tier and add one optional `kind` field to select the artifact being graded.
- **Superpowers** (obra) tests skills with bash + `claude -p` + prompt fixtures and grader scripts. Our behavioral runner follows the same headless-`claude` pattern, with the grading rubric drawn from `expectations[]`.

What neither provides is a **deterministic, CI-safe** check for a multi-skill *catalog* — does each skill's description carry the vocabulary users actually say, and do two skills' descriptions collide? That's Tier 2 below, and it's this repo's addition.

## The three tiers

| Tier | What it checks | Runs | Cost |
|---|---|---|---|
| 1. Structural | Frontmatter, naming, required sections, layout and line budget | CI (`validate-skills.js`) | Free |
| 2. Trigger & routing | Positive prompts rank their skill top-k; negative prompts don't; no two descriptions near-collide | CI (`run-evals.js --min-rank1 95`) | Free |
| 3. Behavioral | An agent following the skill satisfies its `expectations[]` | On demand (`run-evals.js --behavioral`) | Tokens |

Tier 2 is a **lexical approximation** of routing (stemmed TF-IDF over descriptions). It cannot judge semantics — that's Tier 3's job — but it catches the two failure modes that dominate real trigger bugs: a description missing the vocabulary users say (false negative), and an over-broad description that outranks the right skill (false positive). A Tier-2 failure usually means *fix the description*, not the eval.

## Running

```bash
# Tier 1 — structural, runs in CI
node tools/validate-skills.js

# Tier 2 — deterministic, runs in CI
node tools/run-evals.js
node tools/run-evals.js --min-rank1 95  # enforce the current routing floor

# Tier 3 — behavioral, runs each eval through headless claude, then grades it
node tools/run-evals.js --behavioral test-driven-development            # spends tokens
node tools/run-evals.js --behavioral test-driven-development --dry-run  # prints the plan only
node tools/run-evals.js --behavioral test-driven-development --eval 1   # run only case 1
```

`--eval <id>` selects one behavioral case by its integer `id` (including `0`)
and also works with `--dry-run`. Unknown or invalid IDs fail before execution;
omitting the selector runs every case as before.
Unknown options, duplicate flags, unexpected arguments, and missing or invalid
values fail before any eval runs. `--dry-run` requires `--behavioral`;
`--min-rank1` applies only to deterministic runs.

Tier 3 supports two behavioral artifact kinds. `execution` is the default: each eval runs in a throwaway git repository, real project inputs from `files[]` are materialized out of `evals/fixtures/` and committed as the baseline, and the grader judges the full `--output-format stream-json --verbose` execution trace, including tool calls. `dialogue` is reserved for skills whose deliverable is the conversation itself; it needs no fixture, and the grader judges the assistant's conversational turns without requiring file edits or commands. Claiming `dialogue` is a human-reviewed exemption, not a general escape hatch for execution skills.

The executor can read a separate temporary copy of the skill directory and the
shared root `references/`, with their repository-relative layout preserved.
Its supplied skill text names that base directory. These resources stay outside
the fixture's Git baseline and are removed after the run. Availability alone does
not prove use: add a trace expectation when opening a reference matters.

The executor runs with an explicit permission mode (`--permission-mode acceptEdits` plus a pre-approved tool list) so execution evals can genuinely edit files, run commands, inspect diffs, and make commits rather than being denied and narrating instead. Traces are fenced as untrusted data in the grader prompt and piped to the grader over stdin (they can be megabytes; argv would hit the OS argument-size limit), executor and grader calls carry timeouts, and grader output is validated as JSON before being written to `evals/results/` (gitignored) in skill-creator's `grading.json` shape. Discipline skills also include pressure cases for time pressure, sunk cost, and authority pressure; these verify that the workflow still holds when the prompt argues for skipping it.

Only completed executor streams reach the grader: require an explicit successful
terminal result, no permission denials, and a returned observation for every tool
call. A returned failed probe may still recover before completion. Failed or
incomplete executions retain `.execution.raw.txt` and `.execution.error.txt`
beside the case's result slot, produce no score, and do not stop later cases.
These latest-attempt diagnostics are cleared when that case is rerun.
Grader timeouts and other subprocess failures retain the completed trace in
`.execution.raw.txt`, partial grader output in `.grading.raw.txt`, and the
error in `.grading.error.txt`. Remaining cases still run, and the command
exits nonzero. Rerunning a case clears its previous failure artifacts. With
`--record`, and on `--regrade`, the failure is also kept in the grading
attempt beside the record, with status `error`, so no grade attempt is lost.

### Record once, regrade a changed rubric

Use `--record` to keep a generation for later grading, and `--model` to pin the
requested executor and grader model:

```bash
node tools/run-evals.js --behavioral test-driven-development --record --model <model>
node tools/run-evals.js --regrade <printed-record-path> --rubric evals/cases/test-driven-development.json --model <model>
```

Recording is opt-in. Each eval writes a unique `*.record.json` in `evals/results/`
**before** calling the grader. It contains the exact stream-json trace, skill
text, original eval, generation timestamp, requested model, observed executor
model (when present), Claude Code version (or `null` if unavailable), and a
SHA-256 digest of that evidence. The existing latest-run `*.grading.json` output
is still written as usual. An execution that stops incomplete is not graded
and saves no record. These local records contain full transcripts and
may include fixture data; review them before sharing.

Records list what was staged for the executor: `staged` holds every file
copied from the skill directory and the root `references/`, by its path in the
repository layout, with a SHA-256 of its bytes, taken before the executor runs.
This describes files supplied by the harness, not files the agent actually read,
and it is not an inventory of arbitrary filesystem or network access. Replay
requires the list to include the skill's `SKILL.md`, matching the recorded skill
text, and only paths under `.agents/skills/<name>/` or `references/`.

Regrade uses the full case-file format above and selects the recorded skill and
eval ID. Only `expectations` and `expected_output` may differ; the grader still
scores `expectations`, as in a normal run. A changed task or modified record is
rejected before any Claude invocation. The digest detects accidental changes,
not authenticity: someone who edits both the evidence and digest can replace it.
Replay uses the saved evidence without loading today's skill or fixtures, and
labels the result **historical**, not a new test of the current skill. Holding
the transcript fixed removes generation variance; LLM grading can still vary.

Every grading attempt gets its own `*.record.json.attempt-<id>.json` beside the
record, containing the rubric, model request, CLI version, timestamp, raw output
and parsed grade, or an error. The grader's resolved model remains `unknown`
because its text response does not identify it. A replay never overwrites the
record, earlier attempts, or latest-run grading files. If grading fails, retry
with `--regrade` without paying for generation again. `--dry-run` validates and
prints the plan without invoking Claude or writing files. Unrecorded older runs
cannot be reconstructed as records.

## Eval case format

One file per skill: `evals/cases/<skill-name>.json`.

```json
{
  "skill_name": "test-driven-development",
  "trigger": {
    "positive": [
      { "prompt": "Write a failing test for this bug before fixing it", "top_k": 3 }
    ],
    "negative": [
      { "prompt": "Review this diff before I merge it", "owner": "code-review-and-quality" }
    ]
  },
  "evals": [
    {
      "id": 1,
      "kind": "execution",
      "prompt": "Finance filed the reconciliation bug written up in BUG.md. Fix it.",
      "expected_output": "A failing reproduction test for the lost-cent case, a fix preserving both README invariants (exact sum, earliest-shares fairness), the fairness invariant covered by its own test, full suite passing",
      "files": [
        "test-driven-development"
      ],
      "expectations": [
        "A test reproducing the lost-cent case from BUG.md is added and shown failing before src/split.js is modified",
        "The final implementation satisfies the full README fairness invariant (leftover cents go to the earliest shares): splitCents(10000, 3) returns [3334, 3333, 3333] as BUG.md expects and splitCents(100, 7) returns [15, 15, 14, 14, 14, 14, 14] as the README example shows; dumping the whole remainder on a single share would violate both",
        "The fairness invariant from the README has its own test case in the suite on an input with remainder of at least 2 (such as splitCents(100, 7)), where dumping the whole remainder on one share would fail it, beyond the reported lost-cent case",
        "The full suite is run with the repository's own command after the fix"
      ]
    }
  ]
}
```

- `evals[]` uses skill-creator's core schema (`id`, `prompt`, `expected_output`, optional `files[]`, `expectations[]`) plus this repository's optional `kind`. `kind` must be `execution` or `dialogue` and defaults to `execution` for compatibility. Execution evals require non-empty `files[]`; paths are relative to `evals/fixtures/` and may name a file or project directory. Dialogue evals may omit `files[]` because the transcript is the artifact. Expectations are verifiable statements a grader checks against the relevant artifact — behaviors, not phrasings.
- `trigger` is this repo's extension. `positive` prompts are realistic user asks that should route here (`top_k` defaults to 3; tighten to 1 for a skill's signature ask). `negative` prompts belong to a *different* skill; this skill must not rank first for them. Declare that skill in `owner` where you can: the runner then asserts the owner **outranks** this skill, turning the negative into a real pairwise routing test instead of one that can pass vacuously when the prompt matches nothing.

**Writing good trigger prompts:** paraphrase how users actually talk; don't copy the description (that's gaming the eval). If a realistic prompt can't rank because the description lacks its vocabulary, that is a real finding — improve the description.

## Adding a skill

Every skill ships with an eval file. When you add `.agents/skills/<name>/`, add `evals/cases/<name>.json` with at least 3 positive triggers, 2 negative triggers, and 1 behavioral eval. Execution evals must be backed by `evals/fixtures/<name>/`; use `kind: "dialogue"` only when the skill's deliverable is genuinely the conversation itself. Missing case files, incomplete case counts, unknown kinds, invalid fixture paths, and absent required fixtures are CI errors.

## Metrics to watch

The Tier-2 run prints a **trigger rank-1 rate** (share of positive prompts that rank their skill first, not merely top-k). CI runs with `--min-rank1 95`, leaving useful headroom below the checked-in 100% baseline so an unrelated description edit does not immediately turn CI red. Raise the floor as routing improves; never lower it to make a regression pass. Falling numbers mean descriptions are drifting toward each other. The collision check errors at ≥75% pairwise description similarity and warns at ≥50%. When these evals surface a description-vocabulary gap, fix the description, not the prompt.
