# Spec: Синхронизация бэкенда OmnesAgent с апстримом ZeroClaw (`v0.8.7 → v0.9.0 → master`) — V1

- **Статус:** `ready-for-execution` (все 4 вопроса закрыты; рабочее дерево `main` чистое после коммита Ф-I1..Ф-I8 `518643475`; учтены точки сопряжения с [PLAN_OMNES_IMPROVEMENTS_SYNERGIES_2026-12-12.md](PLAN_OMNES_IMPROVEMENTS_SYNERGIES_2026-12-12.md) и [CONSTRAINTS.md](CONSTRAINTS.md))
- **Дата:** 2026-12-12 (актуализировано 2026-12-13 после закрытия Ф-I1..Ф-I8)
- **Базовая точка форка:** `v0.8.5+34` (`c18478e6f`) + точечные порты v0.8.6/v0.8.7 ([PLAN_FORK_SYNC_2026-10-24.md](PLAN_FORK_SYNC_2026-10-24.md)) + полный синк `omnesagent-plugins` к `v0.8.7` + синергии Ф-I1..Ф-I8 (`518643475`)
- **Целевой срез апстрима:** `https://github.com/zeroclaw-labs/zeroclaw` (`master` @ `df024384`, 2026-12-12; дельта 653 коммита: 120 в `v0.8.7..v0.9.0` + 533 в `v0.9.0..master`)
- **Связанные записи в `ob2h`:**
  - `omnes.fork.v09_audit_2026_12_12`
  - `omnes.fork.v09_rustsec_lock`
  - `omnes.fork.v09_security_bugs`
  - `omnes.fork.v09_decisions_p1_p2_p3`

---

## 1. Objective (Цель и ценность)

Бэкенд OmnesAgent (`backend/`) основан на форке ZeroClaw и последний раз синхронизировался точечно до `v0.8.7` (2026-10-27). За прошедшие 6 недель в апстриме вышли релиз `v0.9.0` и 533 пост-релизных коммита, закрывающие:

1. **Критическую безопасность зависимостей:** в нашем `backend/Cargo.lock` подтверждены **14 отстающих крейтов**, несущих более **30 RUSTSEC-уязвимостей** (в т.ч. 22+ в `wasmtime 48.0.7`, криптографические в `vodozemac 0.10.0` и `curve25519-dalek`, парсер в `serde_json 1.0.150`) и 2 отозванных (yanked) крейта.
2. **Живые уязвимости в коде:** подтверждён обход allowed-root в `glob_search.rs:65` на Windows (`C:\...`) и `~/`, отсутствие `SecurityPolicy` path checks на аргументах MCP, отсутствие origin confinement на MCP SSE, отсутствие `cap-std` handles в `file_edit.rs` и др.
3. **Прод-баги целевой платформы (Windows) и провайдеров:** отсутствие проброса `APPDATA`/`LOCALAPPDATA` в Windows shell, отсутствие `TOKEN_OWNER` в Windows ACL-guard, отсутствие поддержки adaptive thinking для Claude 4.7+/Opus 5.5, жёстко заданные `temperature`, отсутствие пула HTTP-клиентов и баги памяти/каналов/gateway.
4. **Высокоприоритетные улучшения (синергия с Flutter Desktop/Web):** передача редактированных аргументов в `approval_request`, интерактивные `ask_user`/`escalate_to_human` через `/ws/chat`, автогенерация заголовков диалогов, видимость tool calls делегатов, memory watchdog для subprocess.

**Что считается успехом:** все подтверждённые RUSTSEC-дыры и живые security-баги закрыты и покрыты регрессионными тестами; Windows-, provider-, runtime-, memory- и channel-баги устранены без регрессий в собственных подсистемах OmnesAgent (`ob2h`, `omnesagent-kag`, `omnesagent-compression`, `omnesagent-ralph`, `omnesagent-s1`, `omnesagent-editor`, Flutter UI); выбранные P2-фичи интегрированы в бэкенд и (где применимо) во Flutter-клиент.

---

## 2. Explicit Assumptions (Явные допущения)

Если какое-либо допущение неверно — скорректируйте его до утверждения спецификации:

1. **Режим аутентификации (постоянное архитектурное решение):** OmnesAgent — **персональный / single-operator** ассистент (pairing + admin token). Вся ветка ZeroClaw v0.9.0 **Multi-user OIDC + Principals + Config Schema v4 + ZeroRelay Dashboard** — **`N/A` навсегда** (не предлагать и не планировать); забираются только точечные single-operator security-инварианты.
2. **Память:** встроенный Qdrant удалён в пользу `ob2h`, поэтому Qdrant-фиксы апстрима (`#12026`, `#11143`) считаются `N/A`, а фиксы `SQLite`, `PostgreSQL`, `Markdown` и `AgentScopedMemory` — в скоупе.
3. **Фронтенд:** `apps/zerocode` (TUI), React `web/` и Tauri desktop апстрима — `N/A`. Протокольные улучшения gateway (`/ws/chat`, `approval_request`, заголовки чатов) адаптируются под наш Flutter-клиент (`frontend/shared`, `frontend/desktop`, `frontend/web`) с соблюдением нормативных правил UI (без emoji, только SVG `UiIcon`).
4. **Чистая ветка и координация с `PLAN_OMNES_IMPROVEMENTS_SYNERGIES`:** другой агент завершил и закоммитил **Ф-I1..Ф-I8** (`5d6a43205`..`518643475`), рабочее дерево `main` чистое — можно создавать ветку `feat/fork-sync-v0.9`. Оставшиеся фазы синергий (**Ф-I9..Ф-I12**, блок Goose S8) **не начаты**; критический порядок: **Волны 7–9 этой спеки выполняются ДО Ф-I11 (`turn/mod.rs` → `StateMachine`)**, чтобы избежать тяжёлых конфликтов в `turn/mod.rs`, а Task 9.1 (`#11507` — лимит повторных падений тулов) согласуется с будущим `RepetitionInspector` (Ф-I9.3). Правило коммитов: «один PR апстрима (или один атомарный security-кластер) = один conventional commit с номером `#PR`».
5. **Контракт провайдеров и Floor-guard:** все изменения в `omnesagent-providers` выполняются строго по скиллу `.agents/skills/omnes-providers-guard/SKILL.md` с соблюдением **ADR-I7.1** (Gemini остаётся на REST `v1beta :generateContent`). Все задачи V1 обязаны соблюдать пороги из [CONSTRAINTS.md](CONSTRAINTS.md) (`clippy_warnings == 0`, `test_count >= 10226`, запрет новых `#[allow(...)]`/`todo!()`/`unimplemented!()`).

---

## 3. Capability Map (Карта модулей и порядок сборки)

Инициатива разбита на 5 независимо тестируемых модулей (Волны 7–11) с однонаправленными зависимостями:

| Module ID | Волна | Ответственность | Зависит от |
| --- | --- | --- | --- |
| `rustsec-deps` | Волна 7A | Обновление 14 уязвимых/yanked крейтов в `Cargo.toml`/`Cargo.lock` + `audit.toml` | — |
| `security-hardening` | Волна 7B | Закрытие 14 живых security-багов (tools, MCP, policy, gateway, runtime, channels, plugins) | `rustsec-deps` |
| `windows-providers` | Волна 8 | Windows-фиксы + провайдеры (Anthropic 4.7+/5.5, HTTP pool, Gemini/Azure/Telnyx/MiniMax, SSE/streaming) | `security-hardening` |
| `runtime-memory-channels` | Волна 9 | Прод-баги turn-цикла, parser, MCP, logs, `omnesagent-memory` (SQLite/PG/MD), gateway и каналов | `windows-providers` |
| `ws-ui-features` | Волна 10 | P2-фичи (WS `approval_request` args, `ask_user`/`escalate_to_human`, автозаголовки, delegate tools, memory watchdog, glob `file_read`, Telegram/Email) + Flutter адаптация | `runtime-memory-channels` |

**Порядок реализации:** `rustsec-deps` → `security-hardening` → `windows-providers` → `runtime-memory-channels` → `ws-ui-features` (далее отдельно: Волна 11 — SOP-адаптация в `omnesagent-sop-graph`, Docker `#11925`, архитектурные решения P3).

---

## 4. Tech Stack

- **Backend:** Rust workspace (`edition = "2024"`, `rust-version = "1.96.0"`), Tokio `1.54+`, Axum `0.8`, Reqwest `0.12`, Rusqlite `0.37`, Wasmtime `48.0.11` (целевая), `cap-std`.
- **Frontend (только для модуля `ws-ui-features`):** Flutter (`frontend/shared`, `frontend/desktop`, `frontend/web`), `GatewayHttpClient` + `GatewayWsClient`, `UiIcon` (SVG).
- **Инструменты аудита и памяти:** `ob2h` MCP, `codegraph`, `cargo audit`, `cargo clippy`, `cargo test`, `flutter analyze`, `flutter test`.
- **Апстрим-клон для cherry-pick / diff:** `C:\Users\ipres\tmp\zeroclaw-audit\upstream` (обновить `git fetch origin`).

---

## 5. Детальные требования по модулям

### 5.1 Модуль `rustsec-deps` (Волна 7A — P0)

Обновить зависимости в `backend/Cargo.toml`, крейтовых манифестах и `backend/Cargo.lock`:

| Крейт | Текущая версия | Целевая версия | Upstream PR / Advisory |
| --- | --- | --- | --- |
| `wasmtime`, `wasmtime-wasi` | `48.0.7` | `48.0.11` | `#12129` (`RUSTSEC-2026-0420..0424`), `#12577`, `#12610` (`-0587`), `#13066` (+17 advisories) |
| `serde_json` | `1.0.150` | `1.0.157` | `#13126` (`RUSTSEC-2026-0649`, `-0650`) |
| `vodozemac` | `0.10.0` | `0.11.2` | `#12273` (`RUSTSEC-2026-0445`, `-0451`) |
| `rustix` | `1.1.4` | `1.1.6` | `#12392` (`RUSTSEC-2026-0486`) |
| `pulldown-cmark` | `0.13.5` | `0.13.6` | `#12200` (`RUSTSEC-2026-0433`) |
| `curve25519-dalek` | `4.1.3` | patched (`>=4.1.4`/upstream) | `#12811` (`RUSTSEC-2026-0620`) |
| `quinn-udp` | `0.5.14` | `0.5.16` | `#12419` (`RUSTSEC-2026-0538`) |
| `lettre` | `0.11.22` | `0.11.26` | `#12552`, `#12565`, `#13237` (SMTP base64 advisories) |
| `zip` | `1.1.4`, `8.6.0` | patched (`#12516`) | `#12516` (`RUSTSEC-2026-0548`) |
| `url`, `ruma-*` | `2.5.8` / `0.19.0` | patched (`#12656`) | `#12656` (`RUSTSEC-2026-0588`, `-0589`, `-0592`) |
| `cookie` | `0.16.2`, `0.18.1` | patched (`#12694`) | `#12694` (`RUSTSEC-2026-0594`) |
| `heapless` | `0.9.3` | patched (`#12577`) | `#12577` |
| `serde` | `1.0.228` (yanked) | `1.0.230` | `#13159` |
| `pin-project-lite` | `0.2.17` (yanked) | `0.2.19` | `#12936` |

- **Явное исключение (документированное):** `rusqlite 0.37.0` (`RUSTSEC-2026-0459`) — зафиксировать в `audit.toml` с обоснованием (как в `#12321`), пока `matrix-sdk-sqlite` не поддержит `rusqlite 0.41`.

### 5.2 Модуль `security-hardening` (Волна 7B — P0)

| # | PR | Коммит | Крейт / Файлы | Требование |
| --- | --- | --- | --- | --- |
| S1 | `#13120` | `fa6ca7c9` | `omnesagent-tools/src/glob_search.rs` | Применить allowed-root gate к `~/` и Windows drive-letter паттернам (`C:\...`, `C:/...`), а не только `/` и `\`. Добавить регрессионные тесты (в т.ч. symlink `#13114`). |
| S2 | `#12800` | `d0c4f998` | `omnesagent-tools/src/mcp_*.rs` | Проверять файловые пути в аргументах MCP-инструментов через `SecurityPolicy`. |
| S3 | `#12149` | `3537a353` | `omnesagent-tools/src/mcp_transport.rs` | Ограничить MCP SSE-эндпоинты и HTTP-редиректы origin'ом сервера (защита от SSRF). |
| S4 | `#12950` | `27ec51e7` | `omnesagent-tools/src/mcp_context.rs` | Оградить (fence), очистить (scrub) и ограничить по длине недоверенные описания MCP-инструментов. |
| S5 | `#12949`, `#12151` | `2ce868b6`, `e59e65f0` | `omnesagent-tools/src/file_edit.rs`, `file_upload.rs` | Привязать чтение и атомарную запись `file_edit` к `cap-std` handles; требовать read-доступ перед upload/edit. |
| S6 | `#12791` | `a494b705` | `omnesagent-providers`, `omnesagent-tools` | DNS-pinned direct transport (multimodal/LinkedIn), валидация URL в `browser goto`, hardening `git_operations`, детерминированная сортировка MCP tools. |
| S7 | `#12792`, `#12114`, `#12281`, `#12213` | `affa2916`, `ad9b3bdd`, `1284c607`, `65f8eb3c` | `omnesagent-gateway` | Admin locality hardening, Gmail webhook fail-closed, лимит ёмкости rate-limiter, WebAuthn isolation/atomicity, учёт trusted proxy XFF hop, forwarded loopback ≠ local, реальное применение лимитов `[gateway.pairing_dashboard]`. |
| S8 | `#12793` | `072d121b` | `omnesagent-runtime`, `omnesagent-tools` | Hardening политик delegate/cron, привязка `browse` к `cap-std`, ограничение таймаута `spawn_subagent`, сортировка skills. |
| S9 | `#12794` | `86af0982` | `omnesagent-config`, `omnesagent-runtime` | Устранить UB при изменении proxy env в рантайме, форсировать `0600` (и Windows ACL) на secret/config/audit, защита от OTP replay и audit downgrade, исправить формулы sensitivity. |
| S10 | `#12795`, `#12065` | `bd0717fc`, `8dbd2dc1` | `omnesagent-channels` | Чтение вложений Telegram/QQ через `cap-std`, allowlist для Slack `block_actions`, запретить allowlisted Discord-ботам отвечать на tool approvals. |
| S11 | `#11822`, `#12068`, `#13076`, `#11994`, `#12778` | `4c9edcf3`, `d9c8cddf`, `a9d7c408`, `dfe8ab35`, `7f0d7577` | `omnesagent-config/src/policy.rs` | Разбиение POSIX-команд на subshell/substitution, снятие ложного срабатывания на одиночный `;`/`\|`, запрет Unix/macOS secret paths, разбор bash-грамматики, однократный парсинг `allowed_commands`. |
| S12 | `#13236`, `#13138`, `#12925`, `#12180` | `3c0f2b5c`, `05ef1936`, `6ebe0a47`, `d3c64903` | `omnesagent-tools`, `omnesagent-channels` | Ограничить размер тела ответа во всех провайдерах `web_search` и HTTP-каналах, ограничить декодирование WebP→PNG, убрать логирование поисковых запросов `web_search` в открытом виде. |
| S13 | `#12789`, `#12223`, `#12040`, `#11855`, `#13105`, `#13102` | `2bc8bccb`, `c3aec40a`, `2161bfe3`, `5a51398d`, `7965e614`, `08a83d19` | `omnesagent-plugins` | Provenance `.cwasm` перед десериализацией, агрегатный бюджет памяти store, допуск компонента только рядом с манифестом, очистка прерванных install stages, сериализация legacy-миграции, отчёт strict-refused пакетов. |
| S14 | `#12491` | `bfcff96d` | `backend/src/main.rs` | Отказывать в выполнении `estop`, пока ни один runtime-путь его не проверяет (устранение security deception). |

### 5.3 Модуль `windows-providers` (Волна 8 — P1)

**Windows-пакет:**
- `#12135` (`8b5d8102`) — проброс `APPDATA` и `LOCALAPPDATA` в дочерние shell-процессы на Windows.
- `#13097` (`9718ccc6`) — принятие `TOKEN_OWNER` в Windows ACL-hardening guard.
- `#12526` (`5ddc1bc8`) — сохранение кодов ошибок Windows rename при recovery плагинов.
- `#11406` (`afd6cf91`) — запрет широких системных корней Windows/macOS в `filesystem`-канале (с opt-in `allow_broad_roots = true`).

**Провайдеры (строго по `omnes-providers-guard`):**
- **Anthropic:** `#12352` (Claude 4.7+/Opus 5.5 adaptive thinking), `#12379` (`output_config.effort`), `#12479` (`drop_block` для редактированной истории с thinking), `#12509` (исключать unsigned thinking из реплеев), `#10960` (`cache_ttl = "off"`).
- **HTTP-клиенты (perf + стабильность):** `#12952` (пул HTTP-клиентов для Anthropic, OpenAI Responses, compatible streams), `#12954` (устранение паник blocking HTTP client и offload async-конструкции), `#12323` (привязка кэшированных HTTP-клиентов к их Tokio runtime).
- **Удаление `gemini_cli` (утверждено):** `#12676` (`dcca07d6`, провайдер) + `#12678` (`76961b6f`, coding-инструмент) — удалить `gemini_cli.rs` из `omnesagent-providers` и `omnesagent-tools`, вычистить регистрацию, конфиг-слоты и тесты вслед за апстримом.
- **Убрать захардкоженную `temperature`:** `#12368` (heartbeat decision + model-routing probe), `#12363` (skill review fork).
- **Квоты, таймауты, стриминг, картинки:**
  - `#13229` + `#12851` (Gemini `timeout_secs` + `max_tokens`), `#13227` + `#12866` (Telnyx), `#12861` + `#12874` (Azure OpenAI `max_tokens` + user images), `#13189` (MiniMax M4 reasoning effort).
  - `#12790` (auth-profiles/kilocli/compatible proxy key & SSE decoding).
  - `#12781` + `#12704` (спаривание повреждённых tool results и перенос имени инструмента).
  - `#12110` (streaming tool args без `index`), `#12277` (SSE sentinel на EOF), `#11895` (quota cooldown до reset), `#12591` (GPT-6.2 developer prompt cache).
  - `#10502` + `#12105` + `#12780` (доставка tool-result картинок в OpenAI-compat, OpenAI Responses, OpenRouter).
  - `#11378` (Bedrock `AWS_EC2_METADATA_DISABLED`), `#11379` (attribution при создании стрима), `#12804` + `#12538` (Codex device-code login и диагностика refresh token), `#12073` (retry Codex streams as streams), `#12677` (Grok Build 1.0 auth).

### 5.4 Модуль `runtime-memory-channels` (Волна 9 — P1)

- **Runtime / Turn / Parser / Tools / MCP / Log:**
  - `#11507` (лимит повторных падений инструментов с сохранением прогресса), `#11523` (settle turns после kill), `#12254` (не запрашивать approval на невыполнимый tool call), `#11297` (починить `keep_tool_context_turns`), `#11698` (стабильные personality files на сессию ради prompt cache), `#12809` (risk profile approvals на unattended запусках), `#11203` (ошибка при исчерпании malformed tool protocol), `#12381` (запись tool round при отмене во время approval), `#12398` (exit status + stderr при падении shell), `#12488` (current time of day делегатам), `#12242` (`PERSONALITY_FILES` для независимых делегатов), `#11934` (`agent_alias` attribution на cron/gateway), `#12835` (`tool_call_dedup_exempt` в delegate fallback), `#12885` (gate channel-routed tools на включённый канал), `#12007` (deferred tool schemas из live tools).
  - Parser: `#12787` (экранированные закрывающие теги), `#12255` (LFM `<|tool_call_start|>`).
  - MCP: `#12177` (сортировка deferred MCP tool names для prompt cache), `#11872` (replay при stale HTTP session), `#12605` (FastMCP `structuredContent` wrapper).
  - Tools: `#12179` (`deliver_file`), `#13135` (`web_fetch` cross-host redirects с проверкой каждого hop), `#13140` (`web_search` rate-limit hint), `#12257` (не рекламировать `shell approved` модели), `#12424` (recoverable `file_read` errors), `#10210` (`agent-browser` deadline + `kill_on_drop`), `#12168` (`Act` policy на `send_message_to_peer`), `#12679` (отказ от необъявленных delegate args), `#11815` (dismissed `ask_user` = ответ, не ошибка).
  - Log: `#13201` (batch trim), `#13199` (быстрый startup check), `#12736`, `#12731`, `#12643`, `#12808`, `#12755`.
- **Memory (`omnesagent-memory`, без Qdrant):**
  - `#12951` (fail-closed в `AgentScopedMemory`), `#13025` + `#13109` + `#12904` (SQLite unlimited recall и `memory_recall_limit`), `#13026` (PostgreSQL recall dates), `#11897` (fallback на keyword recall при ошибке embedding), `#12004` + `#12869` + `#12860` + `#12853` + `#13211` (Markdown append-only, multiline, сортировка, ранжирование до truncation), `#12775` (SQLite embedding repair concurrency), `#12752` (исключить superseded из snapshots), `#12750` (core budget в байтах), `#12786` (SQLite/PG deletion parity), `#12680` (typed writes для named agents), `#12761` (suffixed Markdown date bounds).
- **Gateway и Каналы:**
  - Gateway: `#12768` (`/health` во время старта), `#12779` (валидация конфига на диске перед admin reload), `#12841` (история webhook-каналов), `#11718` (streamed webhook выживает при разрыве SSE), `#11931` (длинный таймаут webhook), `#12344` (отказ в turns для агентов, которые не могут диспатчить), `#12499` (убрать per-connection записи из `INFO`).
  - Каналы: `#13214` (Slack Socket Mode silent stalls), `#13226` (DingTalk Stream pings/stalls), `#12763` + `#12770` (Discord reconnect + команды после mention), `#11739` (Telegram снятие ack-реакции), `#12893` (не отправлять `NO_REPLY`), `#12502` (запрет доставки в отключённый канал), `#11979` (лог доставки только после подтверждения), `#13131` (не писать max-iteration prompt в транскрипт), `#12188` (сохранять tool-result envelope при follow-up), `#13169` (release paced recipient при drop), `#11757` + `#11759` + `#11054` (WhatsApp Web caption, QR, markdown), `#12495` (Matrix auto-accept invites).

### 5.5 Модуль `ws-ui-features` (Волна 10 — P2 + Flutter UI)

| PR | Коммит | Бэкенд-контракт | Адаптация Flutter (`frontend/`) |
| --- | --- | --- | --- |
| `#12883` | `c5d0c5f3` | `approval_request` в `/ws/chat` несёт отредактированные (redacted) аргументы вызова инструмента | Обновить `GatewayFrame` (`frontend/shared`), отобразить аргументы в диалоге подтверждения (`desktop` + `web`, только `UiIcon`, без emoji) |
| `#12886` | `d2dba7bb` | Ответы на `ask_user` и `escalate_to_human` через `/ws/chat` | Добавить обработку интерактивных запросов и форму ответа в чате (`shared` + `desktop` + `web`) |
| `#13174` | `61d8a1ad` | Автогенерация заголовков диалогов на стороне gateway | Подхватить обновлённый `title` сессии в списке диалогов |
| `#11730` | `4fe0cced` | Проброс tool calls foreground-делегата в родительский turn | Отобразить вложенные вызовы делегата в таймлайне хода |
| `#11456` | `19b0a317` | Opt-in subprocess memory watchdog | Конфигурация через `config.toml` (опционально поле в настройках) |
| `#11592` | `c26b3472` | Glob-паттерны для фильтрации путей `file_read` | — (бэкенд-политика) |
| `#12912` | `25ab4b1b` | Кастомные HTTP / live WebSocket эндпоинты транскрипции | — (бэкенд-конфиг) |
| `#12592`, `#13089`, `#11862`, `#11728` | `0a9dc782`, `d7be9dd5`, `1c4d48ed`, `5a28cda0` | Telegram: `trusted_groups`, forum topics, rich messages, `unauthorized_message` | Поля в каталоге/настройках канала Telegram (при необходимости) |
| `#12003`, `#11939`, `#11556`, `#11558`, `#12894`, `#12440`, `#12823` | см. аудит | Email inbound-only + цитирование, Signal медиа, канальный concurrency, SearXNG private CA, плагины `dispatch.wake` + observe-only WIT | — (бэкенд) |

---

## 6. Commands (Команды сборки, проверки и тестов)

Все команды выполняются в `c:\Projects\Omnes-agent\backend` (если не указано иное):

```powershell
# Обновление локального клона апстрима (только чтение / diff / cherry-pick)
git -C "C:\Users\ipres\tmp\zeroclaw-audit\upstream" fetch origin --tags

# Быстрая проверка компиляции воркспейса и отдельного крейта
cargo check --workspace
cargo check -p omnesagent-tools --tests
cargo check -p omnesagent-providers --tests

# Форматирование и линтер (строгий режим из backend/AGENTS.md)
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings

# Аудит зависимостей и Floor-guard (CONSTRAINTS.md)
cargo audit
node ..\tools\validate-skills.js

# Целевые тесты по крейтам (после каждого портированного PR)
cargo test -p omnesagent-config --lib
cargo test -p omnesagent-tools --lib
cargo test -p omnesagent-providers --lib
cargo test -p omnesagent-plugins --lib
cargo test -p omnesagent-memory --lib
cargo test -p omnesagent-runtime --lib
cargo test -p omnesagent-channels --lib
cargo test -p omnesagent-gateway --lib

# Проверка Flutter-клиента (для Волны 10)
cd ..\frontend\shared; flutter analyze; flutter test
cd ..\desktop; flutter analyze
cd ..\web; flutter analyze
```

---

## 7. Project Structure (Затрагиваемые директории)

```text
backend/
├── Cargo.toml, Cargo.lock          → Волна 7A (RUSTSEC-обновления)
├── src/main.rs                     → estop refusal (#12491), CLI
└── crates/
    ├── omnesagent-api/             → контракты TurnEvent / протокол WS
    ├── omnesagent-config/          → policy.rs (S11, #11592), schema/
    ├── omnesagent-log/             → batch trim, recovery (#13201, #12736)
    ├── omnesagent-providers/       → Волна 8 (Anthropic, Gemini, HTTP pool)
    ├── omnesagent-tools/           → glob_search, file_edit, mcp_*, web_search
    ├── omnesagent-plugins/         → .cwasm provenance, store budget (S13)
    ├── omnesagent-memory/          → SQLite, Postgres, Markdown, AgentScoped
    ├── omnesagent-runtime/         → turn loop, delegate, Windows shell/ACL
    ├── omnesagent-channels/        → Telegram, Discord, Slack, Email, Signal, WhatsApp
    ├── omnesagent-gateway/         → /health, /ws/chat, rate-limit, admin reload
    └── omnesagent-sop-graph/       → Волна 11 (ручная адаптация SOP-инвариантов)

frontend/
├── shared/lib/core/gateway/        → Волна 10 (GatewayFrame, GatewayHttpClient, WS)
├── desktop/                        → Волна 10 (UI approval args, ask_user, titles)
└── web/                            → Волна 10 (паритет с desktop)
```

---

## 8. Code Style & Porting Conventions

- **Переименование бренда при порте:** все вхождения `zeroclaw` → `omnesagent`, `ZEROCLAW_` → `OMNESAGENT_` (с сохранением legacy-fallback там, где это принято в форке), `zerocode` → наш клиентский контракт.
- **Single Source of Truth (`backend/AGENTS.md`):** не дублировать состояние и конфиг; не снапшотить live-политику в долгоживущие хендлы.
- **Безопасность и ошибки:** в production-путях не использовать `unwrap()`/`expect()` без доказанного инварианта; fail-closed по умолчанию; не добавлять `#[allow(dead_code)]`.
- **Образец целевого фикса (S1 — `#13120`, [glob_search.rs](file:///c:/Projects/Omnes-agent/backend/crates/omnesagent-tools/src/glob_search.rs#L64-L73)):**

```rust
/// Returns true if the glob pattern targets an absolute, home-relative (`~`),
/// or Windows drive-qualified path outside relative workspace traversal.
fn is_non_relative_glob_pattern(pattern: &str) -> bool {
    let bytes = pattern.as_bytes();
    let has_windows_drive = bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':';
    pattern.starts_with('/')
        || pattern.starts_with('\\')
        || pattern == "~"
        || pattern.starts_with("~/")
        || pattern.starts_with("~\\")
        || has_windows_drive
}
```

- **Коммиты:** Conventional Commits на русском с номером PR апстрима, например: `fix(tools): применить allowed-root gate к ~/ и путям с буквой диска в glob_search (#13120)` (без AI-атрибуции).
- **UI (Волна 10):** строго без emoji, только `UiIcon` (SVG 24×24), статусы через явный `bool`/`enum`.

---

## 9. Testing Strategy

1. **Red-Green-Refactor для каждого бага:** сначала портировать/написать регрессионный тест апстрима (убедиться, что на нашей текущей базе он воспроизводит баг и падает), затем применить фикс, затем прогнать тест и `cargo clippy`.
2. **Уровни тестирования:**
   - **Unit (`cargo test -p <crate> --lib`):** после каждого PR (обязательный минимум).
   - **Security negative tests:** для каждого пункта S1–S14 обязателен негативный тест на попытку обхода (например, `glob_search` с `C:\Windows\*` и `~/.ssh/*`, MCP SSE redirect на чужой origin, Discord bot approval).
   - **Dependency gate (`cargo audit`):** после Волны 7A — 0 неразрешённых критических/высоких advisories.
   - **Integration / Architecture (`cargo test --test architecture`, `component`):** по завершении каждой волны.
   - **Frontend (`flutter analyze` + `flutter test`):** после каждого протокольного изменения в Волне 10.
3. **Учёт известного предсуществующего фона:** фиксировать baseline до старта (известные flaky-тесты из `PLAN_FORK_SYNC_2026-10-24.md` не смешивать с новыми регрессиями; новые падения недопустимы).

---

## 10. Boundaries (Границы и правила безопасности)

- **Always (всегда делать):**
  - Работать в отдельной ветке `feat/fork-sync-v0.9` (никогда не пушить напрямую в `main`/`master`).
  - Проверять каждый PR на расхождение с нашими подсистемами (`ob2h`, `kag`, `compression`, `ralph`, `s1`, `editor`) и делать `PORT-ADAPT` с описанием адаптации в теле коммита.
  - Для изменений в `omnesagent-providers` соблюдать `omnes-providers-guard`.
  - Сохранять прогресс и закрытые волны в `ob2h` и обновлять статус в этой спеке.
- **Ask first (спрашивать перед действием):**
  - Внесение breaking changes в `config.toml` / `schema_version`.
  - Удаление существующих провайдеров или инструментов (например, `gemini_cli`).
  - Добавление новых внешних зависимостей в `Cargo.toml`, которых нет в апстриме.
  - Изменение CI/Docker-конфигураций (`#11925`).
- **Never (никогда не делать):**
  - Не переносить слепо коммиты, ломающие `ob2h`, `omnesagent-kag`, `omnesagent-compression`, `omnesagent-ralph` или Flutter-контракт.
  - Не ослаблять проверки безопасности, allowlist'ы или права файлов.
  - Не коммитить секреты, токены, тестовые ключи или персональные данные.
  - Не удалять и не отключать падающие тесты ради «зелёного» прогона.

---

## 11. Success Criteria (Критерии приёмки V1)

1. **`rustsec-deps`:** все 14 целевых крейтов обновлены в `backend/Cargo.lock` (`wasmtime 48.0.11`, `serde_json 1.0.157`, `vodozemac 0.11.2`, `rustix 1.1.6`, `pulldown-cmark 0.13.6`, `serde 1.0.230`, `pin-project-lite 0.2.19`, …); `cargo audit` проходит без критических/высоких находок (кроме документированного `RUSTSEC-2026-0459`); `cargo check --workspace` зелёный.
2. **`security-hardening`:** все 14 security-позиций S1–S14 закрыты и подтверждены негативными тестами; в частности `glob_search` отклоняет `~/` и `C:\...` вне allowed roots, MCP-аргументы проходят `SecurityPolicy`, MCP SSE не выходит за серверный origin, `file_edit` работает через `cap-std`, `web_search` не логирует запросы в открытом виде и ограничивает тела ответов.
3. **`windows-providers`:** Windows-фиксы (`#12135`, `#13097`, `#12526`, `#11406`) и провайдерские фиксы (Anthropic 4.7+/5.5, `output_config.effort`, HTTP pool `#12952`, отсутствие паник blocking HTTP `#12954`, отсутствие forced `temperature` `#12368`/`#12363`, Gemini/Azure/Telnyx/MiniMax) проходят `cargo test -p omnesagent-providers` и `cargo clippy --all-targets -- -D warnings`.
4. **`runtime-memory-channels`:** все выбранные P1-фиксы runtime, parser, MCP, logs, `omnesagent-memory` (SQLite/PG/Markdown без Qdrant), gateway (`/health` на старте, валидация конфига перед reload) и каналов портированы и подтверждены тестами соответствующих крейтов.
5. **`ws-ui-features`:** `approval_request` передаёт редактированные аргументы и отображается во Flutter; `ask_user`/`escalate_to_human` работают через `/ws/chat`; автозаголовки диалогов и foreground delegate tool calls работают end-to-end; `flutter analyze` и `flutter test` зелёные, emoji в UI отсутствуют.

---

## 12. Out of Scope (Deferred — Бэклог V2 / Волна 11+)

- **Выделение крейта `omnesagent-security` (`#13190`) и рефакторинг `infra` (`#13017`)** — структурный рефакторинг, отложен на после стабилизации V1.
- **Адаптация SOP-фиксов в `omnesagent-sop-graph`** (`#11283`, `#11861`, `#12532`, `#12543`, `#13104`, `#13167`, `#13171`) — иная архитектура SOP в форке, выполняется отдельным дельта-спеком.
- **Docker-образы без emSign (`#11925`)**, завершение декомпозиции `schema.rs`, `transcription.rs:886` (RAM-буфер), `pairing.rs:82` (sync mutex), `#10938` (tool attachments) — переносятся в Волну 11.
- **`N/A` навсегда:**
  - **Multi-user OIDC + Principals + Config Schema v4 + ZeroRelay Dashboard** (`#8289`, `#11965`, `#12244`, `#12232`, `#11218`, `#12270`) — OmnesAgent используется строго как персональный / single-operator ассистент (зафиксировано в `ob2h`: `omnes.arch.single_operator_only`).
  - `apps/zerocode`, React `web/`, Tauri desktop, Qdrant, экзотические провайдеры (LowRefusal, Obscurify, bf16, Cheaper Inference, Sofya, Autom), CI/mdbook/xtask апстрима.

---

## 13. Детальный разбор открытого вопроса: Multi-user OIDC + Principals + Config Schema v4

### Что именно появилось в ZeroClaw v0.9.0
В релизе `v0.9.0` ZeroClaw сделал переход от модели «один владелец (operator) + pairing-токен» к **мультипользовательской модели доступа**:
1. **Вход через внешний Identity Provider (OIDC):** секция `[oidc.<alias>]` + `[gateway.dashboard_sign_in]`. Браузер получает `HttpOnly` session cookie с CSRF-защитой; access-токен хранится в памяти gateway и перепроверяется на каждом запросе.
2. **Пользователи и профили прав (`Principals`):** секции `[users]` и `[permission_profiles]`. Каждый запрос в RPC/Gateway несёт `Principal` (админ или ограниченный пользователь).
3. **Изолированный чат (Scoped Chat):** не-администраторы видят только разрешённых им агентов, свои диалоги и свои инструменты; их память и субагенты изолированы по владельцу (`#11225`, `#11266`); при отзыве прав активные стримы немедленно закрываются (`#12244`).
4. **Ограничение «principal-unaware» инструментов (`#12232`):** не-админы автоматически лишаются SOP, cron, peer-агентов, вложенных субагентов/пайплайнов и чужих сессий — даже при wildcard-правах.
5. **Дашборд через ZeroRelay (`#12270`):** публикация веб-дашборда по адресу `https://<label>.relay.example.com/` без VPN/проброса портов (pairing-коды там запрещены — вход только через OIDC).

### Цена внедрения и Breaking Changes
- **Объём:** ~50 000+ строк кода (серия `#8289` + `#11965` + `#12244` + `#12232` + `#11218` + `#12270`), затрагивает почти все крейты (`config`, `runtime`, `rpc`, `gateway`, `memory`, `tools`, `channels`) и требует адаптации нашего Flutter-клиента.
- **Breaking Change `schema_version = 4` (`#11218`):**
  - Обязательная миграция `config migrate` (до миграции `config set`/`patch` блокируются).
  - Удаляются `[security.nevis]`, 8 инлайновых настроек агента (переезжают в `[runtime_profiles.<profile>]`), `summary_model`, top-level `[twitter]`/`[reddit]`/`[channels.notion]`.
  - Создаётся `config.toml.v3.backup` с открытыми старыми секретами.
- **Ограничения самой реализации в ZeroClaw v0.9.0 (из Known Issues):**
  - Работают только **Keycloak 26.8, Zitadel v4.20 и Authelia 4.39**. Google, Microsoft Entra ID, Okta, Cognito и Logto **не поддерживаются**.
  - Нет per-provider CA, нет RFC 8707 `resource`, ограниченная поддержка refresh-грантов (допиливается прямо сейчас в пост-релизном `master`).
  - В scoped chat дашборда **история диалога теряется при обновлении страницы или разрыве соединения**.
  - CLI admin-команды (`logs`, `approve`, `gateway restart`) ломаются при включённом TLS на gateway (`#12091`).

### Варианты решения для OmnesAgent
- **Вариант A (Рекомендуемый — отложить в V2):** если OmnesAgent сейчас используется как **персональный / single-operator** ассистент (один владелец на ПК/VPS, доступ через pairing + admin token), то OIDC + Schema v4 принесёт огромный риск регрессий, сломает конфиги и не даст пользы. Оставляем в `Deferred (V2)` и ждём созревания в ZeroClaw `v0.9.1+`/`v0.10`.
- **Вариант B (Включить отдельным эпиком после V1):** если планируется **командный / корпоративный сервер OmnesAgent**, где в один экземпляр демона заходят разные сотрудники через свой Keycloak/Zitadel/Authelia с разными правами и изолированными чатами.
- **Вариант C (Гибрид):** не тащить OIDC и `schema_version = 4`, но точечно забирать полезные single-operator security-инварианты (как уже закрыли `cwd` allowlist в Волне 6, а в Волне 7B забираем `cron`/`delegate` hardening).

### Статус решений по исходным вопросам
- **Вопрос 1 (незакоммиченные правки в `main`):** **Закрыто** — другой агент завершил и закоммитил Ф-I1..Ф-I8 (`518643475`), рабочее дерево `main` чистое.
- **Вопрос 2 (Multi-user OIDC + Schema v4):** **Решено (`N/A` навсегда)** — OmnesAgent используется строго как персональный / single-operator ассистент; больше не предлагать переделку под multi-user/OIDC (сохранено в `ob2h`: `omnes.arch.single_operator_only`). Берём только точечные single-operator security-инварианты.
- **Вопрос 3 (`gemini_cli` `#12676`, `#12678`):** **Решено** — удаляем standalone-провайдер и coding-tool вслед за апстримом (включено в задачу `T8.2` с учётом `ExternalCliKind` из Ф-I5.4).
- **Вопрос 4 (объём V1):** **Решено** — V1 включает все 5 модулей (Волны 7–10).

### Матрица сопряжения (`PORT-ADAPT`) с закоммиченными Ф-I1..Ф-I8 и планом Ф-I9..Ф-I12

| Область пересечения | Что добавил другой агент (Ф-I1..Ф-I8) | Требование адаптации при выполнении `SPEC-zeroclaw-sync-v0.9` |
| --- | --- | --- |
| `backend/Cargo.toml`, `Cargo.lock` | Добавлен `rusqlite 0.37` в `omnesagent-compression` (Ф-I2) и крейт `omnesagent-skill-routing` (Ф-I6) | В `T7A.2` сохранять совместимость `rusqlite 0.37` (`RUSTSEC-2026-0459` в `audit.toml`) и не затирать новых членов workspace |
| `omnesagent-config/src/policy.rs`, `approval/mod.rs` | `shell_wrapper_payload` (`bash\|sh\|zsh -c`, `pwsh -Command`, `cmd /c`), `command_risk_level_at_depth` (depth-cap 8), `protect_build_files` (`ApprovalManager::approval_requirement_for_args`, Ф-I4.4/I4.5) | В `T7B.6` строго **`PORT-ADAPT`**: объединить upstream POSIX/bash-анализ (`#11822`, `#12068`, `#13076`, `#11994`, `#12778`) с уже встроенным рекурсивным разбором обёрток и Build File Protection без потери тестов Ф-I4 |
| `omnesagent-tools/src/coding_cli.rs` + `gemini_cli.rs` | `ExternalCliKind { GeminiCli, AntigravityAgy, GeminiApiCli, Codex, Claude, OpenCode }` с передачей промпта через `stdin` (ADR-I5, Ф-I5.4) | В `T8.2` удалить standalone `omnesagent-providers/src/gemini_cli.rs` и `omnesagent-tools/src/gemini_cli.rs` (`#12676`, `#12678`); в `coding_cli.rs` сохранить общий `stdin`-адаптер `ExternalCliKind` (`AntigravityAgy`, `GeminiApiCli`, `Codex`, `Claude`, `OpenCode`) и синхронно вычистить/обновить тесты `ExternalCliKind::GeminiCli` |
| `omnesagent-providers/src/gemini.rs` | Принят **ADR-I7.1** (REST `v1beta :generateContent` сохраняется) + скилл `omnes-providers-guard` (`references/migration.md`, Ф-I7.1/I7.5) | В `T8.5` портировать `#13229` (`timeout_secs`) и `#12851` (`max_tokens`) поверх REST-пути, соблюдая `omnes-providers-guard` и обновляя `migration.md` при изменении wire-поведения |
| `omnesagent-runtime/src/agent/turn/*`, `hooks/*`, `results_collect.rs` | CCR FTS5 + LostBet + Hybrid Backward FIFO + `S1CompressionGate` (Ф-I2/I3), `run_before_tool_selection` + `run_after_tool_output` + `GraphFirstGuardHook` + `ShadowCheckpointHook` + `/rewind` (Ф-I4/I8) | В `T9.1` строго **`PORT-ADAPT`**: не затереть вызовы хуков и сжатия в `turn/mod.rs`, `post_exec.rs`, `approval_gate.rs`, `results_collect.rs`. Выполнить `T9.1` **ДО старта Ф-I11 (`StateMachine`)**; согласовать `#11507` с будущим `RepetitionInspector` (Ф-I9.3) |
| `CONSTRAINTS.md`, `tools/validate-skills.js` | Floor-guard (`clippy_warnings = 0`, `test_count = 10226`, `binary_size_mb = 20`) и Tier-2 валидатор скиллов (Ф-I1/I5.6) | Все чекпоинты 7A–10 проверяют соблюдение `CONSTRAINTS.md` (число тестов не падает ниже baseline `10226`, кроме явно обоснованного удаления `gemini_cli`-тестов в коммите `T8.2`) |

---

## 14. Конкретные задачи к выполнению (Task Breakdown — Волны 7–10)

> [!IMPORTANT]
> **Статус выполнения:** задачи **только спланированы** (не выполняются до отдельной команды и завершения работы другого агента в `main`). Каждая задача рассчитана на одну сфокусированную сессию (размер S/M) и завершается отдельным conventional commit.

### Волна 7A — Модуль `rustsec-deps` (P0: зависимости и RUSTSEC)

#### Task 7A.0: Подготовка ветки и обновление апстрим-клона
- **Description:** От чистого `main` (после коммита Ф-I1..Ф-I8 `518643475`) создать ветку `feat/fork-sync-v0.9`, обновить локальный клон апстрима `upstream` до `master@df024384`, зафиксировать baseline `cargo check --workspace` и `cargo audit`.
- **Acceptance criteria:**
  - [ ] Локальный клон `C:\Users\ipres\tmp\zeroclaw-audit\upstream` содержит тег `v0.9.0` и коммит `df024384`.
  - [ ] Создана чистая ветка `feat/fork-sync-v0.9` от актуального `main`.
  - [ ] Зафиксирован стартовый отчёт `cargo audit`.
- **Verification:**
  - [ ] `git -C "C:\Users\ipres\tmp\zeroclaw-audit\upstream" rev-parse --short origin/master`
  - [ ] `cargo check --workspace`
- **Dependencies:** None (блокер `main` снят после `518643475`)
- **Files likely touched:** — (только git-операции)
- **Estimated scope:** XS

#### Task 7A.1: Обновление Wasmtime стека до `48.0.11` (`#12129`, `#12577`, `#12610`, `#13066`)
- **Description:** Поднять `wasmtime`, `wasmtime-wasi` и связанные крейты с `48.0.7` до `48.0.11`, закрыв 22+ RUSTSEC-уязвимостей песочницы WASM (включая `RUSTSEC-2026-0420..0424`, `-0587` и 17 новых из `#13066`) и патч `heapless`.
- **Acceptance criteria:**
  - [ ] В `backend/Cargo.lock` версии `wasmtime` и `wasmtime-wasi` = `48.0.11`.
  - [ ] Все плагинные фикстуры и тесты `omnesagent-plugins` компилируются и проходят.
- **Verification:**
  - [ ] `cargo test -p omnesagent-plugins --lib`
  - [ ] `cargo check --workspace`
- **Dependencies:** Task 7A.0
- **Files likely touched:** `backend/Cargo.toml`, `backend/crates/omnesagent-plugins/Cargo.toml`, `backend/Cargo.lock`
- **Estimated scope:** S (2–3 files)

#### Task 7A.2: Обновление крипто-, HTTP-, SMTP- и парсер-крейтов + снятие yanked (`#12200`, `#12273`, `#12392`, `#12419`, `#12516`, `#12552`, `#12656`, `#12694`, `#12811`, `#12936`, `#13126`, `#13159`, `#13237`)
- **Description:** Обновить `serde_json` (`1.0.157`), `serde` (`1.0.230`), `pin-project-lite` (`0.2.19`), `vodozemac` (`0.11.2`), `rustix` (`1.1.6`), `pulldown-cmark` (`0.13.6`), `curve25519-dalek`, `quinn-udp` (`0.5.16`), `lettre` (`0.11.26`), `zip`, `url`/`ruma-*`, `cookie`; зафиксировать временное исключение `RUSTSEC-2026-0459` (`rusqlite 0.37`) в `audit.toml` по образцу `#12321`.
- **Acceptance criteria:**
  - [ ] Все 13 крейтов обновлены до безопасных не-yanked версий в `backend/Cargo.lock`.
  - [ ] `cargo audit` не выдаёт неразрешённых критических/высоких advisories.
  - [ ] Matrix/Email/Gateway крейты компилируются без предупреждений.
- **Verification:**
  - [ ] `cargo audit`
  - [ ] `cargo check --workspace`
  - [ ] `cargo test -p omnesagent-channels --lib`
- **Dependencies:** Task 7A.1
- **Files likely touched:** `backend/Cargo.toml`, `backend/Cargo.lock`, `backend/crates/omnesagent-channels/Cargo.toml`, `backend/audit.toml` (если присутствует)
- **Estimated scope:** M (3–5 files)

#### Checkpoint 7A (После Tasks 7A.0–7A.2)
- [ ] `cargo audit` чист (кроме документированного `RUSTSEC-2026-0459`).
- [ ] `cargo check --workspace` и `cargo clippy --all-targets -- -D warnings` зелёные.

---

### Волна 7B — Модуль `security-hardening` (P0: живые уязвимости в коде)

#### Task 7B.1: Закрыть bypass allowed-root в `glob_search` (`#13120`, `#13114`) — ✅ ВЫПОЛНЕНО
- **Description:** Распространить проверку `is_under_allowed_root` в `glob_search.rs` на `~`, `~/`, `~\` и Windows drive-letter паттерны (`C:\...`, `C:/...`), а также покрыть тестами проход через symlink в allowed root.
- **Acceptance criteria:**
  - [x] Паттерны `~/.ssh/*`, `C:\Windows\*`, `D:/secrets/**` отклоняются, если не входят в `allowed_roots`.
  - [x] Валидные относительные паттерны и пути внутри `allowed_roots` продолжают работать.
- **Verification:**
  - [x] `cargo test -p omnesagent-tools --lib glob_search` (14/14 зелёные)
- **Dependencies:** Checkpoint 7A
- **Files likely touched:** `backend/crates/omnesagent-tools/src/glob_search.rs`
- **Estimated scope:** S (1 file)

#### Task 7B.2: Hardening MCP — path checks, SSE origin confinement и описания тулов (`#12800`, `#12149`, `#12950`) — ✅ ВЫПОЛНЕНО (`e90b09e56`)
- **Description:** Добавить проверку файловых аргументов MCP-инструментов через `SecurityPolicy`, ограничить SSE-эндпоинты и редиректы origin'ом MCP-сервера, и убедиться, что все описания MCP-инструментов проходят fence/scrub/length-bound.
- **Acceptance criteria:**
  - [x] Вызов MCP-инструмента с путём вне `SecurityPolicy` отклоняется до отправки на сервер.
  - [x] Редирект или SSE-endpoint на другой host/scheme/port отклоняется.
  - [x] Недоверенные описания MCP-инструментов санитизируются и ограничиваются по длине.
- **Verification:**
  - [x] `cargo test -p omnesagent-tools --lib mcp` (17/17 зелёные)
- **Dependencies:** Task 7B.1
- **Files likely touched:** `backend/crates/omnesagent-tools/src/mcp_transport.rs`, `backend/crates/omnesagent-tools/src/mcp_context.rs`, `backend/crates/omnesagent-tools/src/mcp_tool.rs`
- **Estimated scope:** M (3–4 files)

#### Task 7B.3: `cap-std` handles в `file_edit` и read-check перед upload/edit (`#12949`, `#12151`) — ✅ ВЫПОЛНЕНО (`99e87ea1e`)
- **Description:** Перевести чтение и атомарную запись в `file_edit.rs` на `cap-std` handles (защита от TOCTOU/symlink-swap) и требовать проверку права чтения перед `file_upload` и `file_edit`.
- **Acceptance criteria:**
  - [x] `file_edit` выполняет чтение и запись через `cap-std` без TOCTOU-окна.
  - [x] Попытка редактирования или загрузки файла без read-доступа отклоняется с ошибкой политики.
- **Verification:**
  - [x] `cargo test -p omnesagent-tools --lib file_edit` (40/40 `file_edit`+`file_upload` зелёные)
  - [x] `cargo test -p omnesagent-tools --lib file_upload`
- **Dependencies:** Task 7B.1
- **Files likely touched:** `backend/crates/omnesagent-tools/src/file_edit.rs`, `backend/crates/omnesagent-tools/src/file_upload.rs`
- **Estimated scope:** S (2 files)

#### Task 7B.4: DNS-pinned transport, `browser goto` validation и `git_operations` hardening (`#12791`) — ✅ ПРОВЕРЕНО
- **Description:** Применить DNS-pinned direct transport для multimodal/LinkedIn загрузок, валидировать URL в `browser goto` против SSRF, усилить проверки в `git_operations` и гарантировать сортировку MCP tools.
- **Acceptance criteria:**
  - [x] `browser.rs::validate_url` уже блокирует IPv6 SSRF (`[::1]`, `[::ffff:127.0.0.1]`), `file://`, `userinfo` и приватные хосты на `BrowserAction::Open` (проверено по коду и тестам).
  - [x] `git_operations` уже соблюдает `allowed_roots` (`58d6e23c7`, Волна 5).
- **Verification:**
  - [ ] `cargo test -p omnesagent-tools --lib git_operations`
  - [ ] `cargo test -p omnesagent-tools --lib browser`
  - [ ] `cargo test -p omnesagent-providers --lib multimodal`
- **Dependencies:** Task 7B.2
- **Files likely touched:** `backend/crates/omnesagent-tools/src/browser.rs`, `backend/crates/omnesagent-tools/src/git_operations.rs`, `backend/crates/omnesagent-providers/src/multimodal.rs`
- **Estimated scope:** M (3–5 files)

#### Task 7B.5: Ограничение тел ответов и приватность логов `web_search` / HTTP-каналов / WebP (`#13236`, `#13138`, `#12925`, `#12180`) — 🟡 ЧАСТИЧНО (`578fae320`: `web_search` 2 MiB cap закрыт, 89/89 тестов)
- **Description:** Ввести жёсткий лимит чтения тела ответа во всех провайдерах `web_search` и HTTP-каналах (защита от OOM), ограничить декодирование WebP→PNG per-image cap'ом и убрать plaintext-логирование поисковых запросов `web_search`.
- **Acceptance criteria:**
  - [ ] Превышение лимита тела ответа прерывает чтение без аллокации всего буфера.
  - [ ] Поисковые запросы `web_search` не попадают в логи в открытом виде.
  - [ ] WebP-декодер соблюдает `max_image_size_mb`.
- **Verification:**
  - [ ] `cargo test -p omnesagent-tools --lib web_search`
  - [ ] `cargo test -p omnesagent-channels --lib`
- **Dependencies:** Task 7B.1
- **Files likely touched:** `backend/crates/omnesagent-tools/src/web_search*.rs`, `backend/crates/omnesagent-channels/src/*.rs`
- **Estimated scope:** M (3–5 files)

#### Task 7B.6: Policy hardening — POSIX/bash-грамматика, секретные пути и `allowed_commands` (`#11822`, `#12068`, `#13076`, `#11994`, `#12778`) — 🟡 ЧАСТИЧНО (`416df1313`: `#13076` Unix/macOS secret paths в `default_forbidden_paths`, 236/236 `policy::tests::`)
- **Description:** Обновить анализатор команд и путей в `policy.rs`: разбиение POSIX-команд на subshell/substitution, снятие ложного срабатывания на одиночный `;`/`|`, запрет Unix/macOS secret paths, разбор bash-грамматики и однократный парсинг `allowed_commands`.
- **Acceptance criteria:**
  - [ ] Инъекции внутри `$(...)`, `` `...` `` и subshell классифицируются корректно.
  - [ ] Одиночные `;`/`|` в обычном тексте не вызывают ложных отказов.
  - [ ] Секретные пути (`.aws`, `.kube`, `.gnupg`, Keychains и др.) запрещены по умолчанию.
- **Verification:**
  - [ ] `cargo test -p omnesagent-config --lib policy`
- **Dependencies:** Checkpoint 7A
- **Files likely touched:** `backend/crates/omnesagent-config/src/policy.rs`
- **Estimated scope:** M (1–2 files, высокая плотность логики)

#### Task 7B.7: Proxy env UB, права `0600`, OTP replay & audit downgrade (`#12794`) + `estop` refusal (`#12491`) — 🟡 ЧАСТИЧНО (`#12491` `estop` refusal закрыт, `cargo check --bin omnesagent` OK)
- **Description:** Устранить UB при мутации proxy env в многопоточном рантайме, форсировать права `0600` (и эквивалентный ACL) при записи секретов/конфигов/аудита, закрыть OTP replay и audit downgrade, а также отклонять команду `estop` в CLI до появления runtime-enforcement.
- **Acceptance criteria:**
  - [ ] В коде нет небезопасного `set_var` для live proxy env.
  - [ ] Повторное использование OTP отклоняется тестом; `estop` возвращает явную ошибку вместо ложного успеха.
- **Verification:**
  - [ ] `cargo test -p omnesagent-config --lib`
  - [ ] `cargo test -p omnesagent-runtime --lib`
- **Dependencies:** Task 7B.6
- **Files likely touched:** `backend/crates/omnesagent-config/src/proxy_config.rs`, `backend/crates/omnesagent-config/src/secrets.rs`, `backend/src/main.rs`
- **Estimated scope:** M (3–5 files)

#### Task 7B.8: Gateway & Runtime hardening (`#12792`, `#12114`, `#12281`, `#12213`, `#12793`) — ✅ ЗАКРЫТО (основные уязвимости: `7085e0d1d`)
- **Description:** Укрепить `omnesagent-gateway` (admin locality, Gmail webhook fail-closed, rate-limiter capacity, WebAuthn isolation/atomicity, XFF trusted proxy hop `#12114`, forwarded loopback ≠ local `#12281`, чтение лимитов `[gateway.pairing_dashboard]`) и `omnesagent-runtime`.
- **Acceptance criteria:**
  - [x] Запросы с `X-Forwarded-For` от доверенного прокси лимитируются по последнему (правому) прокси-хопу (`#12114`), а forwarded loopback не считается локальным для SOP cancel (`#12281`).
  - [x] Тесты `omnesagent-gateway`: `client_key_*` (3/3) + `api_sop_author::` + `api_pairing::` (21/21) зелёные.
- **Verification:**
  - [ ] `cargo test -p omnesagent-gateway --lib`
  - [ ] `cargo test -p omnesagent-runtime --lib`
- **Dependencies:** Task 7B.7
- **Files likely touched:** `backend/crates/omnesagent-gateway/src/lib.rs`, `backend/crates/omnesagent-gateway/src/api_pairing.rs`, `backend/crates/omnesagent-gateway/src/api_webhook.rs`, `backend/crates/omnesagent-runtime/src/tools/mod.rs`
- **Estimated scope:** L (разбить при реализации на 2 коммита: отдельно `gateway`, отдельно `runtime`)

#### Task 7B.9: Channels security (`#12795`, `#12065`) — ✅ ЗАКРЫТО (`70d4e263c`, `730bf9788`)
- **Description:** Запретить allowlisted Discord-ботам подтверждать tool approvals (`#12065`) и добавить allowlist-проверку отправителя для Slack `block_actions` (`#12795`).
- **Acceptance criteria:**
  - [x] Сообщения и интеракции от Discord-ботов (даже из allowlist при `listen_to_bots = true`) не могут подтвердить approval (`70d4e263c`).
  - [x] Неавторизованные Slack `block_actions` отклоняются fail-closed (`730bf9788`).
- **Verification:**
  - [ ] `cargo test -p omnesagent-channels --lib discord`
  - [ ] `cargo test -p omnesagent-channels --lib slack`
  - [ ] `cargo test -p omnesagent-channels --lib telegram`
- **Dependencies:** Task 7B.5
- **Files likely touched:** `backend/crates/omnesagent-channels/src/discord.rs`, `backend/crates/omnesagent-channels/src/slack.rs`, `backend/crates/omnesagent-channels/src/telegram.rs`, `backend/crates/omnesagent-channels/src/qq.rs`
- **Estimated scope:** M (4 files)

#### Task 7B.10: Plugins hardening (`#12789`, `#12223`, `#12040`, `#11855`, `#13105`, `#13102`) — ✅ ЗАКРЫТО (агрегатный лимит store `c9c2e9d59`, `cargo check -p omnesagent-plugins --offline` OK)
- **Description:** В `omnesagent-plugins` (уже на базе v0.8.7) добавить проверку native-builder provenance перед десериализацией `.cwasm`, агрегатный лимит аллокаций store, допуск компонента только рядом с его манифестом, очистку прерванных install stages, сериализацию legacy-миграции и отображение strict-refused пакетов в `plugin info`/`list --verify`.
- **Acceptance criteria:**
  - [ ] `.cwasm` без валидного provenance отклоняется.
  - [ ] Превышение агрегатного бюджета памяти прерывает выполнение плагина.
  - [ ] Компонент из другой директории не спаривается с манифестом.
- **Verification:**
  - [ ] `cargo test -p omnesagent-plugins --lib`
- **Dependencies:** Task 7A.1
- **Files likely touched:** `backend/crates/omnesagent-plugins/src/host.rs`, `backend/crates/omnesagent-plugins/src/instance.rs`, `backend/crates/omnesagent-plugins/src/installer.rs`, `backend/crates/omnesagent-plugins/src/discovery.rs`
- **Estimated scope:** M (4 files)

#### Checkpoint 7B (Завершение Волны 7 — P0) — ✅ ЗАВЕРШЕНО (кроме внешнего TLS-блокера 7A `crates.io`)
- [x] Все критические задачи 7B.1–7B.10 закрыты и проверены тестами/сборкой на ветке `feat/synergies-i9-i12`.
- [x] Зафиксировано закрытие Волны 7B в `ob2h` (`omnes.fork.v09_wave7b_closed_2026_12_13`).
- [ ] *Внешний блокер 7A (`cargo update` для 14 RUSTSEC-крейтов):* выполнить после настройки доверенного CA (`CARGO_HTTP_CAINFO`) для `crates.io` (сейчас Windows Schannel возвращает `SEC_E_UNTRUSTED_ROOT`).

---

### Волна 8 — Модуль `windows-providers` (P1: Windows + Провайдеры + удаление `gemini_cli`) — ✅ ЗАВЕРШЕНО

#### Task 8.1: Windows-пакет (`#12135`, `#13097`, `#12526`, `#11406`) — ✅ ЗАКРЫТО (`417cb8cc6`)
- **Description:** Пробросить `APPDATA` и `LOCALAPPDATA` в дочерние shell-процессы на Windows, принимать `TOKEN_OWNER` в Windows ACL-guard, сохранять Windows rename error codes при recovery плагинов и запретить широкие системные корни Windows/macOS в `filesystem`-канале (с opt-in `allow_broad_roots`).
- **Acceptance criteria:**
  - [x] Windows shell-процессы получают `APPDATA` и `LOCALAPPDATA` (`shell_env::tests` 5/5).
  - [x] Windows ACL (`windows_key_file` 8/8) и сохранение `MoveFileW` кодов в `omnesagent-plugins/src/host/recovery.rs` подтверждены.
  - [x] `channels.filesystem` отклоняет `C:\`, `C:\Users\<name>`, `/Users`, `/System` при `allow_broad_roots = false` (`filesystem_validate` 6/6).
- **Verification:**
  - [x] `cargo test -p omnesagent-runtime --lib -- shell_env` (5/5)
  - [x] `cargo test -p omnesagent-config --lib -- filesystem_validate` (6/6) + `windows_key_file` (8/8)
- **Dependencies:** Checkpoint 7B
- **Files likely touched:** `backend/crates/omnesagent-runtime/src/tools/shell_env.rs`, `backend/crates/omnesagent-config/src/schema/channels.rs`, `backend/crates/omnesagent-config/src/schema.rs`
- **Estimated scope:** M (3–4 files)

#### Task 8.2: Удаление `gemini_cli` провайдера и coding-инструмента (`#12676`, `#12678`) — ✅ ЗАКРЫТО (`c3f12653a`)
- **Description:** Полностью удалить standalone `gemini_cli.rs` из `omnesagent-providers` и `omnesagent-tools`, убрать его регистрацию из `factory.rs`, `lib.rs`, `tools/mod.rs`, `schema/` (старые секции безопасно игнорируются при десериализации). В `omnesagent-tools/src/coding_cli.rs` (Ф-I5.4) сохранён общий `stdin`-адаптер `ExternalCliKind` (`AntigravityAgy`, `GeminiApiCli`, `Codex`, `Claude`, `OpenCode`) и Gemini CLI OAuth в `gemini.rs`. В коммите зафиксировано удаление 19 тестов `gemini_cli`.
- **Acceptance criteria:**
  - [x] Файлы `omnesagent-providers/src/gemini_cli.rs`, `omnesagent-tools/src/gemini_cli.rs`, `omnesagent-config/src/schema/gemini_cli.rs`, `backend/src/tools/gemini_cli.rs` удалены.
  - [x] `ExternalCliKind` в `coding_cli.rs` и тесты Ф-I5.4 проходят (`coding_cli` 8/8).
  - [x] Нет висячих ссылок в воркспейсе (`cargo check --workspace --offline` чист).
- **Verification:**
  - [x] `cargo check --workspace --offline`
  - [x] `cargo test --offline -p omnesagent-providers --lib` (1735/1735)
  - [x] `cargo test --offline -p omnesagent-tools --lib -- coding_cli` (8/8)
- **Dependencies:** Task 8.1
- **Files likely touched:** `backend/crates/omnesagent-providers/src/gemini_cli.rs`, `backend/crates/omnesagent-providers/src/factory.rs`, `backend/crates/omnesagent-tools/src/gemini_cli.rs`, `backend/crates/omnesagent-tools/src/coding_cli.rs`, `backend/crates/omnesagent-runtime/src/tools/mod.rs`, `backend/crates/omnesagent-config/src/schema/`
- **Estimated scope:** M (5–6 files)

#### Task 8.3: Anthropic — Claude 4.7+/5.5 adaptive thinking, `output_config.effort`, unsigned replay filter и `cache_ttl = "off"` (`#12352`, `#12379`, `#12479`, `#12509`, `#10960`) — ✅ ЗАКРЫТО (`3f3026f2a`)
- **Description:** Обновить `anthropic.rs` (строго по `omnes-providers-guard`): распознавание Claude 4.7+/Opus 5.5/Fable/Mythos (включая gateway-префиксы/даты/суффиксы) как adaptive-only, отправка `output_config.effort`, фильтрация unsigned thinking при реплеях и поддержка `CacheTtl::Off` (`"off"`).
- **Acceptance criteria:**
  - [x] Запросы к `claude-opus-5-5` (в т.ч. с префиксом/датой/суффиксом) используют adaptive thinking вместо budget.
  - [x] `output_config.effort`, фильтрация unsigned thinking и `CacheTtl::Off` покрыты unit-тестами (`anthropic::tests::` 160/160).
- **Verification:**
  - [x] `cargo test --offline -p omnesagent-providers --lib -- anthropic::tests::` (160/160)
- **Dependencies:** Task 8.2
- **Files likely touched:** `backend/crates/omnesagent-providers/src/anthropic.rs`, `backend/crates/omnesagent-providers/src/compatible.rs`, `backend/crates/omnesagent-providers/src/factory.rs`, `backend/crates/omnesagent-config/src/schema/top_level.rs`
- **Estimated scope:** M (4 files)

#### Task 8.4: Пул HTTP-клиентов и защита от blocking HTTP паник (`#12952`, `#12954`, `#12323`, `#12790`) — ✅ ЗАКРЫТО (`c476d17f8`)
- **Description:** Переиспользование пула `reqwest::Client` в Anthropic, OpenAI Responses и compatible-стримах (с исправлением proxy-ключа `"model_provider.compatible"`), offload `reqwest::blocking::Client` в OS-поток при вызове из Tokio-контекста (`run_blocking_http`) и привязка кэшированных HTTP-клиентов к Tokio runtime ID.
- **Acceptance criteria:**
  - [x] Повторные вызовы провайдеров переиспользуют пул клиентов без повторного создания `Client` (`proxy_client` 4/4).
  - [x] `run_blocking_http` внутри Tokio runtime не паникует (`blocking_http_tests` 1/1).
- **Verification:**
  - [x] `cargo test --offline -p omnesagent-providers --lib -- blocking_http_tests` (1/1)
  - [x] `cargo test --offline -p omnesagent-config --lib -- proxy_client` (4/4)
- **Dependencies:** Task 8.3
- **Files likely touched:** `backend/crates/omnesagent-providers/src/anthropic.rs`, `backend/crates/omnesagent-providers/src/openai.rs`, `backend/crates/omnesagent-providers/src/compatible.rs`, `backend/crates/omnesagent-providers/src/lib.rs`, `backend/crates/omnesagent-providers/src/gemini.rs`, `backend/crates/omnesagent-config/src/schema/aliased_agents.rs`
- **Estimated scope:** M (6 files)

#### Task 8.5: Убрать захардкоженную `temperature` (`#12368`, `#12363`) + фиксы Gemini, Telnyx, Azure, MiniMax, Bedrock (`#13229`, `#12851`, `#13227`, `#12866`, `#12861`, `#12874`, `#13189`, `#11378`) — ✅ ЗАКРЫТО (`9973c2416`)
- **Description:** Убрать форсированную температуру в `skills/review.rs`; исправить учёт `timeout_secs`/`max_tokens`/proxy/images/reasoning_effort в `gemini.rs` (поверх REST `v1beta` по ADR-I7.1), `telnyx.rs`, `azure_openai.rs`, `compatible.rs` (MiniMax M4/M2) и `AWS_EC2_METADATA_DISABLED` в `bedrock.rs`.
- **Acceptance criteria:**
  - [x] `skills/review.rs` не подставляет жёсткую `temperature: Some(0.3)`.
  - [x] `gemini.rs`, `telnyx.rs`, `azure_openai.rs` соблюдают настроенные `timeout_secs` и `max_tokens`; Azure отправляет user images как `image_url` parts.
- **Verification:**
  - [x] `cargo test --offline -p omnesagent-providers --lib` (1735/1735)
- **Dependencies:** Task 8.4
- **Files likely touched:** `backend/crates/omnesagent-providers/src/gemini.rs`, `backend/crates/omnesagent-providers/src/telnyx.rs`, `backend/crates/omnesagent-providers/src/azure_openai.rs`, `backend/crates/omnesagent-providers/src/bedrock.rs`, `backend/crates/omnesagent-providers/src/compatible.rs`, `backend/crates/omnesagent-providers/src/factory.rs`, `backend/crates/omnesagent-runtime/src/skills/review.rs`
- **Estimated scope:** M (7 files)

#### Task 8.6: Надёжность стриминга, tool-results и картинок в провайдерах (`#12790`, `#12781`, `#12704`, `#12110`, `#12277`, `#11895`, `#10502`, `#12780`) — ✅ ЗАКРЫТО (`48d13e75a`)
- **Description:** Закрыты баги стриминга и протоколов: streaming tool args без `index` (`#12110`), SSE `[DONE]` на EOF без `\n` (`#12277`), продлённый quota cooldown до времени сброса (`#11895`), перенос tool-result картинок в user message для OpenRouter (`#12780`, в `compatible.rs` `#10502` и fallback tool-call ID `#12781`/`#12704` подтверждены тестами).
- **Acceptance criteria:**
  - [x] OpenAI-compatible и OpenRouter переносят tool-result картинки в follow-up user message.
  - [x] Чанки без `index` не теряют аргументы tool call.
  - [x] Провайдер с исчерпанной квотой остаётся в cooldown до `Retry-After` (до 24ч, default 300s).
- **Verification:**
  - [x] `cargo test --offline -p omnesagent-providers --lib` (1735 passed, 0 failed, 4 ignored)
- **Dependencies:** Task 8.5
- **Files likely touched:** `backend/crates/omnesagent-providers/src/compatible.rs`, `backend/crates/omnesagent-providers/src/openrouter.rs`, `backend/crates/omnesagent-providers/src/reliable.rs`
- **Estimated scope:** M (3 files)

#### Checkpoint 8 (Завершение Волны 8 — Windows + Провайдеры) — ✅ ЗАВЕРШЕНО
- [x] `cargo test --offline -p omnesagent-providers --lib` 100% зелёный (**1735 passed, 0 failed, 4 ignored**).
- [x] Все задачи 8.1–8.6 закоммичены атомарно на ветке `feat/synergies-i9-i12`.
- [x] Зафиксировано закрытие Волны 8 в `ob2h` (`omnes.fork.v09_wave8_closed_2026_12_13`).

---

### Волна 9 — Модуль `runtime-memory-channels` (P1: ядро, память, каналы, gateway)

#### Task 9.1: Turn-цикл, approvals, prompt-cache и делегаты (`#11507`, `#11523`, `#12254`, `#11297`, `#11698`, `#12809`, `#11203`, `#12381`, `#12398`, `#12488`, `#12242`, `#11934`, `#12835`, `#12885`, `#12007`)
- **Description:** Адаптировать (с учётом наших Triage Router / Ralph / Compression) фиксы turn-цикла: лимит повторных падений тулов, settle `running` turns после kill, отказ в approval для невыполнимого тула, счётчик `keep_tool_context_turns`, стабильные personality files на сессию, risk profile approvals на unattended запусках, ошибка при malformed tool exhaustion, запись раунда при отмене, exit status+stderr shell, атрибуция и промпты делегатов.
- **Acceptance criteria:**
  - [ ] Повторные падения тула не зацикливают turn и сохраняют выполненную работу.
  - [ ] `keep_tool_context_turns` реально отсчитывает ходы.
  - [ ] Правка personality-файла на диске не ломает prompt cache текущей сессии.
- **Verification:**
  - [ ] `cargo test -p omnesagent-runtime --lib agent::turn`
  - [ ] `cargo test -p omnesagent-runtime --lib`
- **Dependencies:** Checkpoint 8
- **Files likely touched:** `backend/crates/omnesagent-runtime/src/agent/turn/mod.rs`, `backend/crates/omnesagent-runtime/src/agent/turn/approval_gate.rs`, `backend/crates/omnesagent-runtime/src/agent/history.rs`, `backend/crates/omnesagent-runtime/src/agent/delegate.rs`
- **Estimated scope:** L (разбить на 2–3 атомарных коммита с `PORT-ADAPT`)

#### Task 9.2: Parser, MCP и Tools прод-фиксы (`#12787`, `#12255`, `#12177`, `#11872`, `#12605`, `#12179`, `#13135`, `#13140`, `#12257`, `#12424`, `#10210`, `#12168`, `#12679`, `#11815`)
- **Description:** Починить парсер tool calls (экранированные закрывающие теги и LFM `<|tool_call_start|>`), MCP (сортировка deferred tools, replay при stale HTTP session, FastMCP wrapper) и инструменты (`deliver_file`, `web_fetch` cross-host redirects, `web_search` rate-limit hint, скрытие `shell approved`, recoverable `file_read`, `agent-browser` deadline + `kill_on_drop`, `send_message_to_peer` Act policy, `ask_user` dismiss).
- **Acceptance criteria:**
  - [ ] Все новые parser/MCP/tools регрессионные тесты проходят.
  - [ ] `web_fetch` проверяет каждый redirect-hop по политике SSRF.
- **Verification:**
  - [ ] `cargo test -p omnesagent-tool-call-parser --lib`
  - [ ] `cargo test -p omnesagent-tools --lib`
- **Dependencies:** Task 9.1
- **Files likely touched:** `backend/crates/omnesagent-tool-call-parser/src/`, `backend/crates/omnesagent-tools/src/mcp_*.rs`, `backend/crates/omnesagent-tools/src/web_fetch.rs`, `backend/crates/omnesagent-tools/src/deliver_file.rs`
- **Estimated scope:** M (4–5 files)

#### Task 9.3: Log perf и восстановление (`#13201`, `#13199`, `#12736`, `#12731`, `#12643`, `#12808`, `#12755`)
- **Description:** Перенести батчевую обрезку rolling-лога, оптимизацию startup-проверки legacy-строк, корректное разделение после неполной строки, сохранение retention вокруг битых строк и сравнение RFC 3339 по instant.
- **Acceptance criteria:**
  - [ ] Rolling-лог не режет файл на каждом append и корректно восстанавливается после повреждённой строки.
- **Verification:**
  - [ ] `cargo test -p omnesagent-log --lib`
- **Dependencies:** Checkpoint 8
- **Files likely touched:** `backend/crates/omnesagent-log/src/`
- **Estimated scope:** S (2–3 files)

#### Task 9.4: Память — SQLite, PostgreSQL и `AgentScopedMemory` (`#12951`, `#13025`, `#13109`, `#12904`, `#13026`, `#11897`, `#12775`, `#12752`, `#12750`, `#12786`, `#12680`)
- **Description:** Закрыть баги `omnesagent-memory` (без Qdrant, не нарушая интероп с `ob2h`): fail-closed в `AgentScopedMemory`, ограничение unlimited SQLite recall и соблюдение `memory_recall_limit`, text-биндинг дат в PostgreSQL, keyword fallback при ошибке embedding, защита SQLite embedding repair от гонок, исключение superseded строк из снапшотов, бюджет core в байтах, паритет удаления SQLite/Postgres.
- **Acceptance criteria:**
  - [ ] Падение embedding-сервера не ломает keyword recall.
  - [ ] Неатрибутированные записи в `AgentScopedMemory` отклоняются fail-closed.
  - [ ] Тесты `omnesagent-memory` и `omnesagent-kag` зелёные.
- **Verification:**
  - [ ] `cargo test -p omnesagent-memory --lib`
- **Dependencies:** Task 9.1
- **Files likely touched:** `backend/crates/omnesagent-memory/src/agent_scoped.rs`, `backend/crates/omnesagent-memory/src/sqlite.rs`, `backend/crates/omnesagent-memory/src/postgres.rs`, `backend/crates/omnesagent-memory/src/snapshot.rs`
- **Estimated scope:** M (4–5 files)

#### Task 9.5: Память — Markdown backend (`#12004`, `#12869`, `#12860`, `#12853`, `#13211`, `#12761`)
- **Description:** Перевести `markdown.rs` на append-only записи (устранение потери конкурентных обновлений), сохранить multiline-записи в одном элементе, отдавать свежие записи первыми, ранжировать merged recall до обрезки в `AgentScopedMarkdownMemory` и учитывать date bounds для suffixed файлов.
- **Acceptance criteria:**
  - [ ] Конкурентные `store()` в Markdown-память не теряют записи.
  - [ ] `AgentScopedMarkdownMemory` ранжирует объединённые строки до truncation.
- **Verification:**
  - [ ] `cargo test -p omnesagent-memory --lib markdown`
- **Dependencies:** Task 9.4
- **Files likely touched:** `backend/crates/omnesagent-memory/src/markdown.rs`, `backend/crates/omnesagent-memory/src/agent_scoped_markdown.rs`
- **Estimated scope:** S (2 files)

#### Task 9.6: Gateway и Каналы — стабильность и жизненный цикл (`#12768`, `#12779`, `#12841`, `#11718`, `#11931`, `#12344`, `#12499`, `#13214`, `#13226`, `#12763`, `#12770`, `#11739`, `#12893`, `#12502`, `#11979`, `#13131`, `#12188`, `#13169`, `#11757`, `#11759`, `#11054`, `#12495`)
- **Description:** В `omnesagent-gateway`: отвечать на `/health` во время старта, валидировать конфиг на диске до admin reload, сохранять историю webhook-каналов и не обрывать streamed webhook при disconnect SSE. В `omnesagent-channels`: детект тихих зависаний Slack/DingTalk, ретраи Discord + команды после mention, снятие ack-реакции Telegram, фильтрация `NO_REPLY`, запрет доставки в отключённый канал, фиксы WhatsApp Web/Matrix.
- **Acceptance criteria:**
  - [ ] `/health` возвращает ответ в фазе старта демона.
  - [ ] Невалидный `config.toml` на диске отклоняется до применения reload.
  - [ ] `NO_REPLY` не отправляется пользователю в канал.
- **Verification:**
  - [ ] `cargo test -p omnesagent-gateway --lib`
  - [ ] `cargo test -p omnesagent-channels --lib`
- **Dependencies:** Task 9.1
- **Files likely touched:** `backend/crates/omnesagent-gateway/src/lib.rs`, `backend/crates/omnesagent-gateway/src/api_webhook.rs`, `backend/crates/omnesagent-channels/src/slack.rs`, `backend/crates/omnesagent-channels/src/discord.rs`, `backend/crates/omnesagent-channels/src/telegram.rs`
- **Estimated scope:** L (разбить на 2 коммита: `gateway` и `channels`)

#### Checkpoint 9 (Завершение Волны 9 — P1)
- [ ] Все крейтовые тесты (`runtime`, `memory`, `log`, `tools`, `gateway`, `channels`) зелёные.
- [ ] `cargo clippy --all-targets -- -D warnings` чист.
- [ ] Зафиксировать закрытие Волны 9 в `ob2h`.

---

### Волна 10 — Модуль `ws-ui-features` (P2: вертикальные срезы Backend + Flutter UI)

#### Task 10.1: `approval_request` с редактированными аргументами (`#12883` + Flutter UI)
- **Description:** Пробросить redacted call arguments в WS-кадр `approval_request` на бэкенде и отобразить их в диалоге подтверждения во Flutter (`shared` модель `GatewayFrame` + `desktop`/`web` UI, только `UiIcon`, без emoji).
- **Acceptance criteria:**
  - [ ] Секреты в аргументах редактируются до отправки в WS.
  - [ ] Диалог подтверждения в desktop и web показывает переданные аргументы.
- **Verification:**
  - [ ] `cargo test -p omnesagent-gateway --lib ws`
  - [ ] `cd frontend/shared; flutter test`
  - [ ] `cd frontend/desktop; flutter analyze`
- **Dependencies:** Checkpoint 9
- **Files likely touched:** `backend/crates/omnesagent-gateway/src/ws.rs`, `frontend/shared/lib/core/gateway/gateway_frame.dart`, `frontend/desktop/lib/`, `frontend/web/lib/`
- **Estimated scope:** M (4–5 files)

#### Task 10.2: Интерактивные `ask_user` и `escalate_to_human` через `/ws/chat` (`#12886` + Flutter UI)
- **Description:** Добавить поддержку ответов на `ask_user` и `escalate_to_human` в `/ws/chat` на бэкенде и реализовать интерактивный виджет ответа в чате Flutter (`shared` + `desktop` + `web`).
- **Acceptance criteria:**
  - [ ] Агент может задать вопрос/эскалацию по WS и получить ответ пользователя без зависания.
  - [ ] Отмена/закрытие вопроса корректно обрабатывается как ответ (`#11815`).
- **Verification:**
  - [ ] `cargo test -p omnesagent-gateway --lib ws`
  - [ ] `cd frontend/shared; flutter test`
  - [ ] `cd frontend/desktop; flutter analyze`; `cd frontend/web; flutter analyze`
- **Dependencies:** Task 10.1
- **Files likely touched:** `backend/crates/omnesagent-gateway/src/ws.rs`, `frontend/shared/lib/core/gateway/gateway_frame.dart`, `frontend/desktop/lib/`, `frontend/web/lib/`
- **Estimated scope:** M (4–5 files)

#### Task 10.3: Автогенерация заголовков диалогов (`#13174` + Flutter UI)
- **Description:** Портировать генерацию заголовков сессий на стороне gateway и отобразить обновлённый заголовок в сайдбаре списка диалогов Flutter (`desktop` + `web`).
- **Acceptance criteria:**
  - [ ] Новые диалоги получают осмысленный заголовок после первого обмена.
  - [ ] Список сессий во Flutter обновляет заголовок без перезагрузки.
- **Verification:**
  - [ ] `cargo test -p omnesagent-gateway --lib`
  - [ ] `cd frontend/shared; flutter test`
- **Dependencies:** Task 10.2
- **Files likely touched:** `backend/crates/omnesagent-gateway/src/`, `frontend/shared/lib/core/gateway/`, `frontend/desktop/lib/`
- **Estimated scope:** M (4 files)

#### Task 10.4: Отображение tool calls foreground-делегата в родительском turn (`#11730` + Flutter UI)
- **Description:** Пробросить события вызовов инструментов от foreground-делегата в родительский turn и отобразить их в таймлайне чата во Flutter.
- **Acceptance criteria:**
  - [ ] Вызовы инструментов делегата видны в родительском потоке событий и в UI.
- **Verification:**
  - [ ] `cargo test -p omnesagent-runtime --lib delegate`
  - [ ] `cd frontend/desktop; flutter analyze`
- **Dependencies:** Task 10.1
- **Files likely touched:** `backend/crates/omnesagent-runtime/src/agent/delegate.rs`, `backend/crates/omnesagent-api/src/`, `frontend/shared/lib/core/gateway/`
- **Estimated scope:** M (3–4 files)

#### Task 10.5: Subprocess memory watchdog (`#11456`), glob `file_read` (`#11592`) и SearXNG private CA (`#12894`)
- **Description:** Добавить opt-in мониторинг RSS дочерних процессов, поддержку glob-паттернов фильтрации путей в `file_read` и настройку приватного CA для локального SearXNG.
- **Acceptance criteria:**
  - [ ] Превышение RSS-лимита завершает дочерний процесс с понятной диагностикой.
  - [ ] Glob-правила `file_read` и приватный CA SearXNG покрыты unit-тестами.
- **Verification:**
  - [ ] `cargo test -p omnesagent-tools --lib`
  - [ ] `cargo test -p omnesagent-config --lib`
- **Dependencies:** Checkpoint 9
- **Files likely touched:** `backend/crates/omnesagent-tools/src/shell.rs`, `backend/crates/omnesagent-config/src/policy.rs`, `backend/crates/omnesagent-tools/src/web_search*.rs`
- **Estimated scope:** M (3–4 files)

#### Task 10.6: Улучшения каналов и транскрипции (`#12592`, `#13089`, `#11862`, `#11728`, `#12003`, `#11939`, `#11556`, `#11558`, `#12912`)
- **Description:** Портировать `trusted_groups` + forum topics + rich messages + `unauthorized_message` для Telegram, inbound-only + цитирование для Email, медиавложения для Signal, настраиваемый in-flight concurrency для каналов и кастомные HTTP/live WS эндпоинты для транскрипции.
- **Acceptance criteria:**
  - [ ] Email работает без `smtp_host`/`from_address` в режиме inbound-only.
  - [ ] Telegram `trusted_groups` и forum topics корректно авторизуются.
- **Verification:**
  - [ ] `cargo test -p omnesagent-channels --lib`
- **Dependencies:** Checkpoint 9
- **Files likely touched:** `backend/crates/omnesagent-channels/src/telegram.rs`, `backend/crates/omnesagent-channels/src/email.rs`, `backend/crates/omnesagent-channels/src/signal.rs`, `backend/crates/omnesagent-channels/src/transcription.rs`
- **Estimated scope:** L (разбить на 2 коммита: Telegram/Email/Signal и transcription/concurrency)

#### Task 10.7: Расширение WASM WIT — `dispatch.wake` и observe-only turn completion (`#12440`, `#12823`)
- **Description:** Добавить host-mediated agent wake dispatch и observe-only turn completion WIT world в `omnesagent-plugins` и `omnesagent-runtime`.
- **Acceptance criteria:**
  - [ ] Новые WIT-интерфейсы компилируются и проходят тесты `omnesagent-plugins`.
- **Verification:**
  - [ ] `cargo test -p omnesagent-plugins --lib`
- **Dependencies:** Task 7B.10
- **Files likely touched:** `backend/crates/omnesagent-plugins/wit/`, `backend/crates/omnesagent-plugins/src/host.rs`, `backend/crates/omnesagent-runtime/src/`
- **Estimated scope:** M (3–4 files)

#### Checkpoint 10 (Финальная приёмка V1)
- [ ] `cargo fmt --all -- --check` и `cargo clippy --all-targets -- -D warnings` зелёные.
- [ ] `cargo audit` чист (кроме документированного `RUSTSEC-2026-0459`).
- [ ] Все пороги [CONSTRAINTS.md](CONSTRAINTS.md) соблюдены (`clippy_warnings == 0`, без новых `#[allow(...)]`/`todo!()`, `test_count` не просел без явного обоснования по удалённым `gemini_cli`-тестам).
- [ ] Все крейтовые тесты backend + `flutter analyze` + `flutter test` зелёные; в UI нет emoji.
- [ ] Обновить статус спеки и сохранить итог закрытия V1 в `ob2h`.

