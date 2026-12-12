# Host-Contract Parity Checklist · `omnesagent-runtime` vs `gemini-cli/packages/core`

Используется при доработке `backend/crates/omnesagent-runtime/`, `omnesagent-config/src/policy.rs`,
`omnesagent-compression/` и `omnesagent-tools/src/gemini_cli.rs` (Синергии S1, S5, S6).

## 1. Активная система хуков (`omnesagent-runtime/src/hooks/`)
- [ ] Разделение на `HookRegistry`, `HookPlanner`, `HookRunner`, `HookAggregator`
- [ ] 7 событий: `SessionStart(Startup|Compact)`, `SessionEnd`, `BeforeModel`, `AfterModel`, `BeforeToolSelection`, `BeforeTool`, `AfterTool`
- [ ] Активные действия: `HookAction::{Allow, ModifyArgs, ReplaceOutput, InjectContext, Deny, StopLoop}`
- [ ] Ограничение времени выполнения хука (`<= 2s`) и fail-open политика для advisory-хуков
- [ ] Сброс nudge-капов и strict-счётчиков по событию `SessionStart(Compact)`

## 2. Policy Engine и защита Shell/Build (`omnesagent-config/src/policy.rs`)
- [ ] Clean-room структурный `parse_shell_ast` (`|`, `&&`, `||`, `;`, `bash -c`, `powershell -Command`, heredoc) вместо одиночного regex
- [ ] Проверка выхода за пределы workspace (`is_subpath`)
- [ ] **Build File Protection:** авто-понижение до `ASK_USER` для `Cargo.toml`, `Cargo.lock`, `build.rs`, `Dockerfile`, `Makefile`, `.github/workflows/*`, `package.json`, `pubspec.yaml`
- [ ] Интерфейс `CheckerRunner` для подключения внешних pre-tool safety-проверок

## 3. Контекст и ретроактивное маскирование (`omnesagent-compression` + `history_window.rs`)
- [ ] `CcrStore`: SQLite WAL + FTS5 (`Porter + Trigram`) + инструмент `ccr_search(hash, query)`
- [ ] `SmartCrusher::compact_logs`: полный лог сохраняется в `CcrStore` (середина не теряется!)
- [ ] `LostBetTracker`: адаптивное повышение порога, если модель сразу читает сжатый `<<ccr:hash>>`
- [ ] **Hybrid Backward Scanned FIFO** (`protection = 50k`, `min_prunable = 30k`) в `history_window.rs`
- [ ] **Budgeted Greedy Compaction** (`toolerr:900 > prompt:500 > edit:400 > index:200`, `half_life = 4`, `STATE_BUDGET = 2048 B`, pointer fallback без LLM)

## 4. Субагенты и Cross-Model CLI (`omnesagent-tools/src/gemini_cli.rs`)
- [ ] Типизированный поток `AgentEvent` (без парсинга строк `"TASK COMPLETE"`)
- [ ] Запрет вложенного spawn субагентов и ролевой `tool_allowlist`
- [ ] Передача артефактов во внешние CLI (`gemini` / `agy` / `gemini-api` / `codex` / `claude`) **строго через файл/stdin**, не через `-p "..."`
- [ ] Поддержка `--output-format stream-json`

## 5. Pre-Tool Git Shadow Checkpointing (`checkpointUtils`)
- [ ] Лёгкий git-снимок рабочей директории перед restorable-инструментами
- [ ] JSON-чекпоинт (`chat_history + tool_args + git_sha`) + команда `/rewind`
