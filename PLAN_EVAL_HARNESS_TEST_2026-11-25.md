# План ручного теста eval-harness системы (`omnesagent eval`)

Дата: 2026-11-25. Тестируемый компонент: Phase 0 — детерминированный replay-харнесс
агентской оценки: crate [`omnesagent-eval`](./backend/crates/omnesagent-eval) +
CLI-подкоманда `omnesagent eval run` ([`backend/src/commands/eval.rs`](./backend/src/commands/eval.rs),
диспатч в [`backend/src/main.rs`](./backend/src/main.rs)).

## 1. Цель

Проверить харнесс так, как его будет использовать живой пользователь / CI:
запуск из консоли, разные наборы аргументов, разные состояния suite-каталога,
коды возврата и читаемость отчёта. Выявить дефекты и доработки, реализовать их,
повторно прогнать сценарии.

## 2. Что проверяется (контракт)

- Фикстура = JSON-trace (`model_name`, `turns[].steps[].response`, `expects`).
- `expects`-проверки: `response_contains`, `response_not_contains`, `response_matches`,
  `tools_used`, `tools_not_used`, `max_tool_calls`, `all_tools_succeeded`.
- Режимы: `replay` (реализован), `live` (зарезервирован, обязан вернуть понятную ошибку).
- Дефолты берутся из конфига `[eval] suite_dir` / `mode`; покрываются флагами `--suite` / `--mode`.
- Код возврата: 0 — все кейсы прошли; ненулевой — хотя бы один упал (гейт CI).

## 3. Эшелон A — юнит-слой

| ID | Действие | Ожидаемый результат |
|---|---|---|
| A1 | `cargo test -p omnesagent-eval --release` | все тесты зелёные (runner/grader/report/case/observer/replay/tools) |

## 4. Эшелон B — CLI как пользователь (baseline на существующей сборке)

Все команды — из каталога `backend/`, бинарь `./target/release/omnesagent`.

| ID | Команда | Ожидаемый результат |
|---|---|---|
| B1 | `omnesagent eval --help` | есть подкоманда `run`, флаги `--suite/--mode/--format`, примеры |
| B2 | `omnesagent eval run` | таблица: 3 кейса из `./evals` (smoke_greeting, single_tool_echo, multi_tool_chain), «3/3 cases passed», exit 0 |
| B3 | `omnesagent eval run --format json` | валидный JSON: `passed/failed/total/all_passed/cases[]`, exit 0 |
| B4 | `omnesagent eval run --mode replay` | как B2 |
| B5 | `omnesagent eval run --mode live` | понятная ошибка «live mode is not implemented…», exit ≠ 0 |
| B6 | `omnesagent eval run --mode banana` | ошибка парсинга режима с подсказкой допустимых значений, exit ≠ 0 |
| B7 | `omnesagent eval run --suite nosuch_dir` | ошибка с путём каталога, exit ≠ 0 |
| B8 | `omnesagent eval run --suite <пустой каталог>` | «no *.json trace fixtures found …», exit ≠ 0 |
| B9 | `omnesagent eval run --suite <каталог с битой JSON-фикстурой>` | **гипотеза дефекта:** падает весь suite, остальные кейсы не видны |
| B10 | `omnesagent eval run --suite <каталог с непроходящим expects-кейсом>` | в таблице `✗` + строка упавшей проверки, exit 1 |
| B11 | `omnesagent eval run --suite <каталог с over-specified кейсом>` | кейс помечен «run error», остальное читается |

Вспомогательные fixture-каталоги для B8–B11 создаются в `backend/target/eval-manual/`
(не попадает в git).

## 5. Эшелон C — содержательные сценарии replay

| ID | Сценарий | Ожидаемый результат |
|---|---|---|
| C1 | Кейс со ссылкой на несуществующий тул в `tool_calls` | агент получает ошибку инструмента, кейс грейдится без паники |
| C2 | Две фикстуры с одинаковым `model_name` | кейсы различимы по имени файла (`source`) |
| C3 | Наблюдаемость: токены/длительность | **гипотеза доработки:** `RunRecord` копит токены, но отчёт их не показывает; в таблице нет заголовка (suite, режим) |

## 6. Доработки (по итогам baseline)

Кандидаты, проверяемые по результатам B/C:

- **Д1. Устойчивость к битым фикстурам.** Реализовано: `case::load_suite_lenient` +
  новая ветка в `run_suite` — непарсящаяся фикстура становится отдельным упавшим
  кейсом (`run error: parsing trace fixture …`, имя — стем файла), остальные
  исполняются; exit ≠ 0 сохранён.
- **Д2. Наблюдаемость отчёта.** Реализовано: `CaseReport` несёт `input_tokens`/
  `output_tokens`/`duration_ms`, `SuiteReport` — `suite_dir`/`mode`/`duration_ms`
  и суммы токенов; таблица начинается с заголовка `eval suite: … | mode: …`,
  каждая строка — `N+M tok  X ms`, футер — суммы и длительность; JSON-контракт
  расширен теми же полями.
- **Д3. ASCII-статусы.** Реализовано: `[OK]`/`[FAIL]` вместо `✓/✗` (переживают
  legacy-кодировки консоли Windows); плюс схлопывание многострочных деталей
  проверок в одну строку (поправка B10-косметики).

Дополнено тестами: 4 юнит-теста в `omnesagent-eval` (lenient-загрузка, отсутствие
аборта suite, токены/контекст в отчёте, коллапс многострочных деталей). README
крата обновлён. Live-mode сознательно не реализован — зарезервирован за последующими
фазами.

## 7. Результат прогона

Заполняется по мере выполнения (см. секции ниже).

### 7.1 Baseline (до доработок)

Прогон 2026-11-25, бинарь `target/release/omnesagent.exe` (сборка 2026-11-16), cwd `backend/`.

| ID | Результат | Статус |
|---|---|---|
| B1 | `eval --help`: подкоманда `run`, флаги `--suite/--mode/--format`, примеры присутствуют | OK |
| B2 | `3/3 cases passed`, exit 0 | OK |
| B3 | Валидный JSON (`passed/failed/total/all_passed/cases[]`), exit 0 | OK |
| B4 | Как B2 | OK |
| B5 | `Error: live mode is not implemented yet (Phase 0 supports --mode replay only)`, exit 1 | OK |
| B6 | `Error: unknown eval mode 'banana' (expected 'replay' or 'live')`, exit 1 | OK |
| B7 | `Error: reading eval suite directory nosuch_dir` + os error 3, exit 1 | OK |
| B8 | `Error: no *.json trace fixtures found in target/eval-manual/empty`, exit 1 | OK |
| B9 | **ДЕФЕКТ:** `Error: parsing trace fixture ...\b_broken.json` — оборвался весь suite, исправный `a_ok.json` не был исполнен, отчёта нет | FAIL |
| B10 | `✗ will-fail 0/2 checks` + строки упавших проверок, exit 1. Косметика: многострочный текст ошибки regex ломает отступ таблицы | OK* |
| B11 | `run error: ... over-specifies ...`, exit 1 | OK |
| C1 | Неизвестный тул отработал без паники, `all_tools_succeeded(false)` прошла, exit 0 | OK |
| C2 | Две фикстуры с одним `model_name` различимы по `source` | OK |
| C3 | **ДОРАБОТКА:** токены копятся в `RunRecord`, но в отчёт (таблица/JSON) не попадают; заголовка с suite/режимом нет | FAIL |
| — | **ДОРАБОТКА:** маркеры `✓/✗` в таблице — не-ASCII; на консоли Windows в CP1251 выводятся как `тЬУ` (mojibake) | FAIL |

Итог baseline: 1 дефект (B9) + 2 доработки наблюдаемости (C3, ASCII-маркеры). Принято к
реализации: **Д1** (устойчивость к битым фикстурам), **Д2** (токены + длительность +
заголовок suite/режима в отчёте), **Д3** (ASCII-статусы в таблице).

### 7.2 После доработок

Прогон 2026-11-25, пересобранный `target/release/omnesagent.exe`.

| ID | Результат | Статус |
|---|---|---|
| A1 | `cargo test -p omnesagent-eval --release`: **42 passed / 0 failed** (вкл. 4 новых теста) | OK |
| R1 (B2) | Таблица с заголовком `eval suite: evals \| mode: replay`, токены по кейсам (`300+65 tok  12 ms` — совпадают со скриптованными в фикстурах), футер `400 in / 105 out tok`, exit 0 | OK |
| R2 (B9) | **Исправлено Д1:** `a_ok.json` исполнен и прошёл (`[OK]`), `b_broken.json` — отдельный `[FAIL] … run error: parsing trace fixture …`, exit 1 | OK |
| R3 (B10) | Статусы ASCII `[OK]`/`[FAIL]`; многострочная ошибка regex схлопнута в одну строку, отступ таблицы не ломается, exit 1 | OK |
| R4 (B3) | JSON содержит `suite_dir`, `mode`, `input_tokens/output_tokens/duration_ms` (и на уровне suite, и на уровне кейса), exit 0 | OK |
| R5 (B11) | Over-specified кейс по-прежнему `run error: … over-specifies …`, exit 1 | OK |

Итог: все baseline-сценарии, прошедшие ранее, остались зелёными (regression-check);
дефект B9 закрыт; наблюдаемость (C3) и кодировка (mojibake) закрыты.
