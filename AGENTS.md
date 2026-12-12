# AGENTS.md — OmnesAgent Monorepo

Core instructions for AI coding assistants working across the OmnesAgent monorepo.
Backend-specific constraints and crate architecture are detailed in [`backend/AGENTS.md`](./backend/AGENTS.md).
UI Design System, dropdown/popover geometry standards, and styling rules are detailed in [`DESIGN_SYSTEM.md`](./DESIGN_SYSTEM.md) and [`.gemini/style-guide.md`](./.gemini/style-guide.md).

## Monorepo Layout

- **`backend/`**: Rust workspace (20+ crates: `omnesagent-gateway`, `omnesagent-runtime`, `omnesagent-tools`, etc.).
- **`frontend/`**: Flutter client application (`frontend/desktop`, `frontend/web`, and `frontend/shared`).
- **`.claude/`**: Claude Code skills and evaluation harnesses.
- **`.agents/`**: Canonical agent skills (`.agents/skills/<name>/SKILL.md`) and subagent personas (`.agents/personas/`).

## Single Source Of Truth

Do not duplicate state.
- Backend gateway state, config, and agent runtime live in `backend/`.
- Frontend client communicates exclusively via `GatewayHttpClient` (`frontend/shared/lib/core/gateway/gateway_http.dart`) and WebSocket (`frontend/shared/lib/core/gateway/gateway_ws.dart`).
- UI components live in `frontend/shared/lib/design_system/` following the `shadcn/ui + reui` cyber design pattern.

## UI Conventions — Icons (normative)

- **No emoji anywhere in the user interface** — not in labels, buttons, status
  messages, chat texts, quick prompts, or icon slots. Emoji rendering depends
  on the platform font and breaks the design system.
- **Icons are SVG only**, rendered via `flutter_svg`: use the shared inline set
  `UiIcon` (`frontend/shared/lib/design_system/ui_icons.dart`) for UI glyphs;
  add new glyphs there as minimal stroke-style SVG strings (24×24 viewBox),
  never as emoji or icon-font glyphs.
- Status color (success/warning) must be driven by explicit state (a bool /
  enum), never by substring-matching a marker character like `✓` in a string.

## Safety and Privacy

- Never commit secrets, tokens, credentials, personal data, or real identities.
- Validate all external inputs at function entry points.
- Production paths must propagate errors without unhandled exceptions or panics.

## Skills — Mandatory Invocation

Repository skills are executable workflow guidance, not suggestions. If a task
matches a skill, **invoke it** — never implement directly when a skill applies.
Skills live in `.agents/skills/<name>/SKILL.md`; follow them fully, not
partially.

### Intent → Skill

- New feature → `spec-driven-development` → `incremental-implementation` + `test-driven-development`
- Planning / decomposition → `planning-and-task-breakdown`
- Bug / unexpected behavior → `debugging-and-error-recovery`
- Code review → `code-review-and-quality`
- Context management → `context-engineering`
- Quality limits / gates → `constraint-driven-development`
- Doubting your own result → `doubt-driven-development`
- External model-provider APIs → `gemini-api-dev` / `gemini-live-api-dev` / `omnes-providers-guard`

### Lifecycle

- DEFINE → `spec-driven-development`
- PLAN → `planning-and-task-breakdown`
- BUILD → `incremental-implementation` + `test-driven-development`
- VERIFY → `debugging-and-error-recovery`
- REVIEW → `code-review-and-quality`

### Execution model

1. Decide whether a skill applies (even at 1% likelihood).
2. Invoke the skill.
3. Follow its workflow strictly.
4. Move to implementation only after the mandatory steps (spec, plan, …).

### Anti-rationalization

These thoughts are wrong and are ignored:

- "This is too small for a skill"
- "I'll just do it quickly myself"
- "I'll gather context first"

Correct: check for and use skills first.

## ob2h MCP — Mandatory Integration & Usage

Always use `ob2h` MCP tools as the primary mechanism for codebase exploration, memory management, and architectural reasoning:
- **Codebase Discovery & Exploration**: Call `ob2h:project_scan` and `ob2h:project_context` BEFORE running shell commands or grep.
- **Knowledge & Memory Retrieval**: Use `ob2h:memory_search`, `ob2h:graph_search`, and `ob2h:graph_reason` to fetch relevant architectural decisions, past user preferences, and repository entity graphs.
- **Blast Radius & Impact**: Call `ob2h:project_impact` to assess ripple effects across crates/packages prior to non-trivial modifications.
- **Persistent Memory**: Save significant architectural decisions and user instructions via `ob2h:memory_save`.

