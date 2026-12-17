# Spec: Единая дорожная карта OmnesAgent (E2E Agent Driver + Оставшиеся модули) — V1

- **Статус:** `completed` — **ВСЕ 4 МОДУЛЯ V1 ЗАВЕРШЕНЫ** (`e2e-agent-driver`, `desktop-ui-s1`, `editor-ide-complete`, `windows-installer` + заимствования `R1`–`R9` из `rokartur/rscode`) на ветке `feat/omnes-roadmap-v1`.
- **Дата:** 2026-12-17
- **Ветка разработки:** `feat/omnes-roadmap-v1`
- **Связанные записи `ob2h`:** `omnes.specs.roadmap_v1_approved_2026_12_17`, `omnes.research.rscode_borrow_2026_12_17`, `omnes.arch.single_operator_only`
- **Родительские незавершённые спеки (оставлены как детальные референсы до закрытия соответствующих модулей):**
  - ~~PLAN.md~~ — полностью завершён (54/54), архивирован в `ob2h` и удалён 2026-12-17
  - ~~PLAN_FILE_EDITOR_ZED.md~~ — Ф0–Ф8 завершены в `omnesagent-editor`, архивирован в `ob2h` и удалён 2026-12-17
  - ~~PLAN_WINDOWS_INSTALLER.md~~ — завершён (`packaging/windows/omnesagent.iss`, `build_installer.ps1` + `R6` portable zip SHA256SUMS), архивирован в `ob2h` и удалён 2026-12-17

---

## 1. Objective (Цель и ценность)

Консолидировать все оставшиеся нереализованные возможности OmnesAgent в единую спецификацию V1 и **первым шагом** добавить сквозную систему управляемого E2E-тестирования (**Вариант D: `e2e-agent-driver`**), чтобы любой харнесс или IDE-агент (Antigravity, Claude Code, Codex, Hermes) мог сам запускать OmnesAgent, открывать реальный интерфейс (Desktop Windows и Web), нажимать кнопки, проверять контраст/геометрию попапов, прогонять диалоги через Rust Gateway и валидировать все последующие доработки в замкнутом цикле.

**Ключевые допущения (Explicit Assumptions):**
1. OmnesAgent остаётся **персональным / single-operator** приложением (`omnes.arch.single_operator_only`); multi-user OIDC/Principals исключены навсегда.
2. Debug-мост UI (`OMNES_TEST_BRIDGE`) включается **строго opt-in** через `--dart-define=OMNES_TEST_BRIDGE=true` (или в `debug`-сборках) и **вырезается** из production release-сборок; слушает только `127.0.0.1` с одноразовым bearer-токеном сессии.
3. Все новые элементы UI строго соблюдают [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) и [AGENTS.md](AGENTS.md): **ноль эмодзи** (включая бейдж S1 — только SVG `UiIcon.bolt` вместо `⚡`), только токены `DesktopTheme.*`, никаких хардкодных цветов под одну тему.
4. Все изменения соблюдают пороги [CONSTRAINTS.md](CONSTRAINTS.md) (`clippy_warnings == 0`, запрет новых `#[allow(...)]` / `todo!()` / `unimplemented!()`).

---

## 2. Capability Map & Build Order (Карта модулей)

Инициатива состоит из **4 независимо тестируемых модулей** с однонаправленными зависимостями:

| Module ID | Ответственность | Зависит от | Приоритет |
| --- | --- | --- | --- |
| `e2e-agent-driver` | **Вариант D (Rust):** сквозные lints/dev-speed (`R1`), стабильные `ValueKey` + `Semantics` (`shared`/`desktop`/`web`), debug-only loopback Test Bridge, sandbox/mock-режим `omnesagent-gateway`, Rust MCP-сервер `omnesagent-test-mcp` с `pixeldiff` и step-сценариями (`R2`) | — | ✅ **Завершено** |
| `desktop-ui-s1` | Оставшиеся 15 пунктов [PLAN.md](PLAN.md): UI управления `System One` (Laya), иерархия субагентов в сайдбаре, Sidecar-вкладки, `RateLimitWatchdog`, `Steer Current Step`, `ContextBreakdownPopover` + `R7` (OSC shell integration / ConPTY 200ms exit drain для терминала) | `e2e-agent-driver` | ✅ **Завершено** |
| `editor-ide-complete` | Оставшиеся фазы Ф3–Ф8 [PLAN_FILE_EDITOR_ZED.md](PLAN_FILE_EDITOR_ZED.md) + заимствования `rscode` (`R3` WASM tree-sitter на `wasmtime 48.0.11`, `R4` `EventCoalescer` watcher, `R5` diff/unchanged_regions/brackets/search/`TextModel` `sync_with_model`, `R8` hot-exit backups + `BulkEditPreview`, `R9` atomic config write) | `e2e-agent-driver` | ✅ **Завершено** |
| `windows-installer` | Сборка и упаковка Windows-установщика `OmnesAgent-Setup-x64.exe` (Inno Setup) + portable zip с SHA-256 (`R6`) по [PLAN_WINDOWS_INSTALLER.md](PLAN_WINDOWS_INSTALLER.md) | `desktop-ui-s1`, `editor-ide-complete` | ✅ **Завершено** |

**Порядок сборки:** `e2e-agent-driver` → `desktop-ui-s1` → `editor-ide-complete` → `windows-installer`.

---

## 3. Tech Stack

- **Backend:** Rust workspace (`edition = "2024"`, `rust-version = "1.96.0"`), Tokio, Axum `0.8`, `omnesagent-gateway`, `omnesagent-runtime`, `omnesagent-s1`, `omnesagent-editor`, `omnesagent-providers`.
- **Frontend:** Flutter (`frontend/shared`, `frontend/desktop` Windows, `frontend/web`), GetX, `GetStorage`, `flutter_svg` (`UiIcon`), `window_manager`.
- **E2E Agent Driver (Вариант D, Rust):**
  - Внутри Flutter: `dart:io` loopback `HttpServer` (Desktop) / `SemanticsBinding.instance.ensureSemantics()` (Web), `RepaintBoundary` screenshot capture, `RenderBox` geometry & contrast inspector.
  - Внутри Backend: `--sandbox` / `OMNES_E2E_SANDBOX=1` + детерминированный `mock_replay` LLM-провайдер.
  - Внешний MCP-сервер на Rust: `backend/crates/omnesagent-test-mcp/` (stdio JSON-RPC 2.0 MCP-бинарник, управление процессами `omnesagent` + `omnes_desktop` / Web, попиксельный `pixeldiff` скриншотов и декларативные step-файлы по образцу `rscode`).
- **Заимствования из `rokartur/rscode` (Apache-2.0):** workspace lints (`R1`), `pixeldiff` + `debug_bounds` (`R2`), WASM tree-sitter на `wasmtime 48.0.11` (`R3`), `EventCoalescer` file watcher (`R4`), `diff`/`unchanged_regions`/`brackets`/`search`/`sync_with_model` (`R5`), portable zip + SHA-256 (`R6`), terminal OSC shell integration + ConPTY exit drain (`R7`), hot-exit backups + `BulkEditPreview` (`R8`), atomic config write (`R9`).
- **Windows Packaging:** Inno Setup 6 (`iscc.exe`), PowerShell build script.

---

## 4. Commands (Исполняемые команды)

```powershell
# Backend build & tests (Windows offline-safe)
cargo check --workspace --offline
cargo test --offline -p omnesagent-gateway --lib
cargo test --offline -p omnesagent-editor --lib
cargo clippy --workspace --all-targets --offline -- -D warnings

# Frontend tests & static analysis
Push-Location frontend\shared; flutter test; Pop-Location
Push-Location frontend\desktop; flutter test; dart analyze lib test; Pop-Location
Push-Location frontend\web; dart analyze lib; Pop-Location

# E2E launch (target after Module 1)
# Gateway sandbox + mock LLM:
cargo run --offline --bin omnesagent -- gateway --port 42619 --sandbox --mock-provider
# Desktop with Test Bridge enabled:
Push-Location frontend\desktop; flutter run -d windows --dart-define=OMNES_TEST_BRIDGE=true --dart-define=OMNES_TEST_BRIDGE_PORT=42699 --dart-define=OMNES_GATEWAY_URL=http://127.0.0.1:42619; Pop-Location
# E2E smoke suite via Rust MCP/CLI binary:
cargo run --offline -p omnesagent-test-mcp -- --smoke desktop
cargo run --offline -p omnesagent-test-mcp -- --smoke web
# MCP stdio server mode (for IDE / harness registration):
cargo run --offline -p omnesagent-test-mcp -- --mcp
```

---

## 5. Project Structure

```text
backend/
  crates/
    omnesagent-gateway/    → REST/WS gateway + sandbox/mock-provider endpoints + s1/subagent events
    omnesagent-providers/  → детерминированный mock_replay провайдер для E2E (feature/env-gated)
    omnesagent-editor/     → Ф3–Ф8 встроенного редактора (FS, Git, LSP, Search, Agent collab, R3–R5, R8)
    omnesagent-test-mcp/   → Rust MCP-сервер (stdio JSON-RPC) + pixeldiff + E2E smoke-раннер (Module 1, R2)
frontend/
  shared/lib/              → GatewayHttpClient, GatewayWsClient, модели, UiIcon, OmnesTestKeys
  desktop/lib/             → Desktop ADE + debug-only OmnesTestBridge + System One / Sidecar / Editor UI
  web/lib/                 → Web ADE + Semantics + Playwright parity
packaging/
  windows/                 → Inno Setup .iss + build_installer.ps1 + portable zip SHA-256 (Module 4, R6)
```

---

## 6. Code Style & UI Standards

- **Стабильные ключи тестирования (единый реестр в `frontend/shared/lib/core/testing/omnes_test_keys.dart`):**
```dart
// Canonical test keys shared between Desktop, Web, and omnes-test-mcp.
abstract final class OmnesTestKeys {
  static const composerInput = ValueKey('omnes.composer.input');
  static const composerSend = ValueKey('omnes.composer.send');
  static const composerPermissionBtn = ValueKey('omnes.composer.permission_btn');
  static const composerProviderBtn = ValueKey('omnes.composer.provider_btn');
  static const composerModelBtn = ValueKey('omnes.composer.model_btn');
  static const composerThoughtBtn = ValueKey('omnes.composer.thought_btn');
  static const themeToggleBtn = ValueKey('omnes.titlebar.theme_toggle');
  static const settingsOpenBtn = ValueKey('omnes.sidebar.settings_btn');
}
```
- **UI-правила:** без эмодзи (только `UiIcon` SVG 24×24), цвета исключительно через `DesktopTheme.*`, попапы строго по [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) §4.2 (зазор 4–6px, контраст WCAG AA ≥ 4.5:1 в обеих темах).
- **Коммиты:** Conventional Commits на русском (`feat(e2e): ...`, `fix(ui): ...`), без AI-атрибуции.

---

## 7. Детальные требования по модулям

### 7.1 Модуль 1: `e2e-agent-driver` (Вариант D — P0)

#### 0. Сквозное усиление workspace (`R1` из `rokartur/rscode`)
- В `backend/Cargo.toml`:
  - Добавить `[profile.dev.package."*"] opt-level = 1` для ускорения dev-тестов (зависимости компилируются оптимизированно, крейты воркспейса — быстро на `opt-level = 0`).
  - Добавить/усилить `[workspace.lints]` (`unsafe_op_in_unsafe_fn = "deny"`, `clippy::await_holding_lock = "deny"`, `clippy::undocumented_unsafe_blocks = "deny"`, `clippy::allow_attributes_without_reason = "deny"`, `clippy::todo = "deny"`, `clippy::unimplemented = "deny"` — с проверкой совместимости воркспейса).

#### 1. Реестр `OmnesTestKeys` + `Semantics` (`frontend/shared`, `desktop`, `web`)
- Добавить `frontend/shared/lib/core/testing/omnes_test_keys.dart` с ключами всех основных элементов: composer (ввод, отправка, `+`, режим доступа, провайдер, модель, уровень рассуждений), сайдбар (новая сессия, список сессий, настройки), заголовок (переключатель темы), диалог настроек (вкладки и контролы), баннеры `approval_request` и `ask_user`, Sidecar/Editor.
- В `frontend/web/lib/main.dart` при `OMNES_TEST_BRIDGE=true` вызывать `SemanticsBinding.instance.ensureSemantics()`, чтобы Playwright видел все элементы по `aria-label` / `data-semantics-role`.

#### 2. Debug-only `OmnesTestBridge` внутри Flutter Desktop (`frontend/desktop/lib/core/testing/test_bridge.dart`)
- Активируется **только** при `const bool.fromEnvironment('OMNES_TEST_BRIDGE') == true` (в release-сборке код не стартует).
- Поднимает `HttpServer.bind(InternetAddress.loopbackIPv4, port)` с обязательным заголовком `X-Omnes-Test-Token` (передаётся через env `OMNES_TEST_BRIDGE_TOKEN`).
- Эндпоинты моста:
  - `GET /health` — статус приложения, текущая тема (`dark`/`light`), язык, активная сессия, URL шлюза.
  - `GET /widgets` — список видимых виджетов с `ValueKey` и их экранными прямоугольниками (`x, y, width, height`) + вычисленными цветами текста/фона (для автопроверки контраста и отсутствия наложения попапов!).
  - `POST /tap` (`{"key": "omnes.composer.thought_btn"}` или `{"text": "Max"}`) — программный клик по виджету через `GestureBinding.instance.handlePointerEvent` в центр `RenderBox`.
  - `POST /type` (`{"key": "omnes.composer.input", "text": "...", "submit": false}`) — ввод текста в `TextField` / `EditableText`.
  - `POST /screenshot` (`{"key": null | "omnes.root"}`) — снимок корневого `RepaintBoundary` в PNG (base64 или путь во временной папке), чтобы агент мог визуально проверять UI!
  - `POST /set_theme` (`{"mode": "light" | "dark"}`) — быстрое переключение темы для парных проверок.
  - `GET /errors` — накопленные `FlutterError.onError` / `PlatformDispatcher.instance.onError` за сессию.

#### 3. Sandbox & Mock/Replay режим `omnesagent-gateway` (`backend/`)
- Поддержка запуска gateway в изолированном тестовом профиле (`OMNES_E2E_SANDBOX=1` или `--sandbox`):
  - временный каталог состояния/SQLite (не трогает боевые настройки, память и ключи пользователя);
  - детерминированный провайдер `mock_replay` (отвечает по заранее заданному JSON-сценарию: обычный текст, `tool_call` с `approval_request`, интерактивный `ask_user`, симуляция `HTTP 429`, обновление заголовка сессии) — позволяет гонять E2E без расхода реальных токенов и без сети.

#### 4. Rust MCP-сервер `backend/crates/omnesagent-test-mcp/` (`R2` из `rokartur/rscode`)
- Единый Rust-крейт и бинарник `omnesagent-test-mcp` в воркспейсе (`--mcp` режим stdio JSON-RPC 2.0 для IDE/харнесса + `--smoke <desktop|web>` CLI-режим для локальных и CI-прогонов).
- Встроенный **pixeldiff** (попиксельное сравнение PNG-скриншотов с настраиваемым порогом) и поддержка декларативных JSON step-сценариев (`ui-steps`) по образцу `rokartur/rscode`.
- Инструменты MCP:
  - `omnes_e2e_launch(target: "desktop" | "web", theme?: "light" | "dark", scenario?: string)` — поднимает изолированный gateway + Flutter клиент, ждёт готовности `/health`, возвращает `session_id` и порты.
  - `omnes_e2e_tap(key | text)` / `omnes_e2e_type(key, text, submit)` — взаимодействие с UI (через Test Bridge для Desktop, через Playwright/Semantics для Web).
  - `omnes_e2e_inspect(key?)` — возвращает дерево `ValueKey`, координаты `Rect` (`debug_bounds`), активные попапы и проверку, что попап не перекрывает кнопку и находится на расстоянии 4–8px.
  - `omnes_e2e_screenshot(name, baseline_path?)` — сохраняет PNG-скриншот и при указании `baseline_path` возвращает процент попиксельного расхождения (`pixeldiff`).
  - `omnes_e2e_check_ui_health()` — проверяет 0 Flutter-ошибок, отсутствие невидимого/низкоконтрастного текста (WCAG AA) и корректность геометрии открытых оверлеев.
  - `omnes_e2e_gateway_logs(tail?)` — хвост логов Rust gateway.
  - `omnes_e2e_shutdown()` — чистое завершение обоих процессов и уборка временного sandbox-каталога.

---

### 7.2 Модуль 2: `desktop-ui-s1` (Оставшиеся 15 пунктов [PLAN.md](PLAN.md) — P1)

1. **System One (Laya) UI (5 пунктов):**
   - `SystemOneState` в `task_workspace_controller.dart` (`provider`, `status`, `progress`, `localPath`, `moduleToggles`).
   - REST-методы в `GatewayHttpClient`: `GET /api/v1/s1/status`, `POST /api/v1/s1/download`, `POST /api/v1/s1/config` (+ проверка наличия соответствующих роутов на gateway).
   - Секция настроек `System One` в `desktop_settings_dialog.dart` (в стиле [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md)).
   - WS-слушатель `s1_download_progress`.
   - Бейдж локального инференса `S1` с SVG-иконкой `UiIcon.bolt` (без эмодзи!) в карточках сообщений.
2. **Субагенты в сайдбаре (3 пункта):**
   - `TaskSession.parentId` и `subAgentStatus` (`working`, `waitingInput`, `completed`, `failed`).
   - Иерархическое отображение дочерних сессий в `desktop_sidebar.dart` со сдвигом и статус-индикаторами.
   - WS-события `subagent_spawn` и `subagent_status_changed` в `omnesagent-gateway`.
3. **Sidecar-панель и UX-улучшения (6 пунктов):**
   - Постоянный collapsible сплит-экран справа (40–50% ширины) с вкладками **Diff Viewer**, **Turn Timeline**, **Artifacts / Markdown Preview** и авто-раскрытием при правках файлов.
   - `RateLimitWatchdog` карточка при получении `HTTP 429` от провайдера.
   - Кнопка `Steer Current Step` в `_buildQueuedPromptBar` (инъекция уточнения в текущий turn без полной отмены).
   - Поповер `ContextBreakdownPopover` при клике на индикатор контекстного бюджета.
   - Опциональный тумблер `Vim Mode` в настройках поля ввода промпта (отмечен как опциональный/последний в модуле).
4. **Встроенный терминал (`R7` из `rokartur/rscode`):**
   - Добавить OSC-сканер shell integration (определение начала/конца команды и exit code) и надёжный 200ms drain-порядок `pty-read` → `pty-wait` в `ws_terminal.rs` / Windows ConPTY, чтобы `Exit` никогда не приходил раньше последнего чанка вывода.

---

### 7.3 Модуль 3: `editor-ide-complete` (Ф3–Ф8 [PLAN_FILE_EDITOR_ZED.md](PLAN_FILE_EDITOR_ZED.md) — P2)

Поверх уже реализованных Ф0–Ф2 (`omnesagent-editor` + `/ws/editor/{buffer_id}`), с учётом проверенных Apache-2.0 паттернов `rokartur/rscode` (`R3`–`R5`, `R8`–`R9`):
- **Ф3 (`R4`, `R8`, `R9`):** Файловые операции (save, atomic write через temp+rename с сохранением симлинков `R9`, reload при внешнем изменении через `EventCoalescer` watcher `R4` с 100ms debounce на `delete` и авторестартом `notify`, dirty-индикатор, hot-exit crash-safe бэкапы несохранённых буферов `R8`).
- **Ф4 (`R5`):** Git в редакторе (gutter diff markers, inline hunk preview, сворачивание неизменённых блоков `unchanged_regions`, revert hunk).
- **Ф5 (`R3`):** Подсветка на WASM-грамматиках tree-sitter поверх нашего `wasmtime 48.0.11` (дисковый кэш модулей `Config::cache`, пул idle-парсеров, фоновый парсинг «latest wins» + неизменяемый `ParsedTree` по `version_id`) + LSP-интеграция (diagnostics, hover, go-to-definition, completion для Rust/Dart/TS/Python).
- **Ф6 (`R5`):** Навигация, быстрый поиск по буферу/проекту, outline символов, breadcrumbs.
- **Ф7 (`R5`, `R8`):** Совместная работа с агентом (разделение `TextModel` + `OpenEditor` с `sync_with_model` для курсоров/фолдов при правках агента, `BulkEditPreview` с пофайловым и похунковым accept/reject).
- **Ф8 (`R5`):** Полировка (подсветка парных скобок `brackets`, настройки шрифта/табов/переноса строк и E2E-покрытие через `omnesagent-test-mcp`).

---

### 7.4 Модуль 4: `windows-installer` ([PLAN_WINDOWS_INSTALLER.md](PLAN_WINDOWS_INSTALLER.md) + `R6` — P2)

- Скрипт сборки release-артефактов (`omnesagent.exe` + `frontend/desktop` Windows release bundle) `packaging/windows/build_installer.ps1`.
- Конфигурация Inno Setup `packaging/windows/omnesagent.iss` → `OmnesAgent-Setup-x64.exe` (установка без админ-прав в `%LOCALAPPDATA%`, иконка `OmnesProducts`, ярлыки, опция автозапуска, корректная деинсталляция с сохранением/удалением данных по выбору).
- Дополнительно (`R6`): генерация portable-архива `OmnesAgent-portable-win-x64.zip` + файла контрольных сумм `SHA256SUMS.txt`.

---

## 8. Testing Strategy

1. **Unit-тесты:** обязательны для каждого крейта и контроллера (`cargo test --offline`, `flutter test`).
2. **E2E-смоук через `omnes-test-mcp` (после Модуля 1):**
   - Запуск в `light` и `dark` темах → перезапуск → проверка сохранения темы.
   - Открытие всех 5 попапов composer (`+`, `Full access`, провайдер, модель, `Max`) → программная проверка геометрии (зазор 4–8px, 0 перекрытий) и контраста (WCAG AA) + PNG-скриншоты.
   - Полный цикл чата на `mock_replay` провайдере: отправка сообщения → `approval_request` с аргументами → `ask_user` → обновление заголовка сессии → проверка 0 ошибок Flutter и Gateway.
3. **Web parity:** тот же смоук-сценарий на `frontend/web` через Playwright + `Semantics`.

---

## 9. Boundaries

- **Always:**
  - Использовать `--offline` для `cargo` на Windows-хосте (если нет настроенного `CARGO_HTTP_CAINFO`).
  - Проверять каждый шаг через `dart analyze` / `flutter test` / `cargo test` и (после Модуля 1) E2E-смоук.
  - Обновлять статус выполненных модулей в этой спеке и фиксировать закрытие в `ob2h`.
- **Ask first:**
  - Добавление новых внешних crates/пакетов в `Cargo.toml` или `pubspec.yaml`.
  - Breaking changes в `config.toml` или REST/WS-протоколе.
  - Изменение production release-сборки Windows.
- **Never:**
  - Не включать `OmnesTestBridge` в release-сборках по умолчанию и не биндить его на `0.0.0.0`.
  - Не трогать реальные данные пользователя (`~/.omnesagent`, боевую БД `ob2h`) при E2E-прогонах (строго изолированный sandbox).
  - Не добавлять эмодзи в UI и не хардкодить цвета вместо `DesktopTheme.*`.

---

## 10. Success Criteria (Критерии приёмки V1)

1. **`e2e-agent-driver`:** IDE-агент вызывает `omnes_e2e_launch` → открывает реальный OmnesAgent (Desktop Windows и Web), переключает тему, открывает попапы, проходит сценарий `mock_replay` (`approval_request` + `ask_user` + `session_title_updated`), получает PNG-скриншот и `0` ошибок UI/Gateway.
2. **`desktop-ui-s1`:** все 15 пунктов из [PLAN.md](PLAN.md) реализованы, протестированы через `omnes-test-mcp`, после чего [PLAN.md](PLAN.md) архивируется в `ob2h` и удаляется.
3. **`editor-ide-complete`:** фазы Ф3–Ф8 редактора работают в Desktop и Web, покрыты unit/E2E тестами, после чего [PLAN_FILE_EDITOR_ZED.md](PLAN_FILE_EDITOR_ZED.md) архивируется в `ob2h` и удаляется.
4. **`windows-installer`:** `build_installer.ps1` воспроизводимо собирает `OmnesAgent-Setup-x64.exe`, установщик проходит чистую установку и удаление, после чего [PLAN_WINDOWS_INSTALLER.md](PLAN_WINDOWS_INSTALLER.md) архивируется в `ob2h` и удаляется.

---

## 11. Out of Scope (Deferred — Бэклог V2)

- **Волна 11 форк-синка:** выделение `omnesagent-security` (`#13190`), рефакторинг `infra` (`#13017`), адаптация SOP-фиксов в `omnesagent-sop-graph`, Docker без emSign (`#11925`), `transcription.rs` RAM-буфер, `pairing.rs` sync mutex, `#10938` tool attachments.
- **`I12.2`:** P2P-транспорт поверх `acp_server.rs` (требует feature-flag и оценки размера бинаря по `CONSTRAINTS.md`).
- **Редактор Ф9:** полноценный Vim-режим внутри `omnesagent-editor`.
- **Навсегда N/A:** multi-user OIDC, Principals, Config Schema v4, ZeroRelay.

---

## 12. Resolved Decisions (Утверждённые решения владельца, 2026-12-17)

1. **Язык `omnesagent-test-mcp`:** **Rust** (`backend/crates/omnesagent-test-mcp/`).
2. **Порядок модулей:** утверждён `e2e-agent-driver` → `desktop-ui-s1` → `editor-ide-complete` → `windows-installer`.
3. **Ветка разработки:** `feat/omnes-roadmap-v1`.
4. **Заимствования из `rokartur/rscode` (Apache-2.0):** утверждены и включены в модули **R1–R9** (workspace lints/dev-speed, `pixeldiff`/step-файлы, WASM tree-sitter на `wasmtime 48.0.11`, `EventCoalescer` watcher, diff/`unchanged_regions`/`brackets`/`search`/`sync_with_model`, portable zip + SHA-256, terminal OSC shell integration + ConPTY exit drain, hot-exit backups + `BulkEditPreview`, atomic config write).
