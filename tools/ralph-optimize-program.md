# Ralph Optimize · Протокол автономной оптимизации (адаптация `autoresearch` для Omnes)

> Источник идеи: `karpathy/autoresearch` (MIT) + `omnesagent-ralph` (`minimality.rs`, `plateau.rs`, `Ob2hBridge`) + `ob2h bench all` (ADR-13).

## Контракт запуска

Перед стартом сессии зафиксируй три вещи:

1. **Read-only evaluator (ЗАПРЕЩЕНО изменять):**
   - Для `ob2h`: `tests/fixtures/`, `data/bench/golden*.jsonl`, `src/cli/bench.rs`
   - Для `Omnes-agent`: `backend/evals/`, `backend/crates/omnesagent-eval/src/grader.rs`
   - Для `OmnesBot`: `OmnesBOT/backend/tests/test_retrieval_bench.py`
2. **Mutable target (единственная поверхность мутации):**
   - Например: `ppr_weights.toml`, `src/extractor/prompt.rs`, `omnesagent-compression/src/model_router.rs`
3. **Единая скалярная метрика + floor-guard:**
   - Пример для `ob2h`: `score = 0.5 * recall@5 + 0.3 * mrr + 0.2 * multi_hop_recall@10` (HigherIsBetter) при жёстком ограничении `p95_ms <= 50.0` и `ast_golden == ok`.

## Журнал экспериментов (`results.tsv`, НЕ коммитить в git!)

```tsv
commit	score	p95_ms	loc_delta	status	description
baseline	0.7840	31.2	0	keep	baseline weights
a1b2c3d	0.8015	32.0	+4	keep	raise CALLS edge weight 1.0 -> 1.35
c3d4e5f	0.7790	29.8	+2	discard	lower damping 0.85 -> 0.65
d4e5f6g	0.8015	30.1	-18	keep	Ponytail: remove unused fallback branch (same score, simpler)
e5f6g7h	0.0000	0.0	+12	crash	invalid TOML key in ppr_weights.toml
```

## Цикл итерации

```text
LOOP (до лимита итераций или ручной остановки):
  1. Проверить git status и последние записи results.tsv + ob2h lesson_recall (не повторять прошлые gotcha!).
  2. Сформулировать ОДНУ проверяемую гипотезу и внести изменение только в mutable target.
  3. Проверить `git diff --name-only`: если задет read-only путь — НЕМЕДЛЕННО откатить.
  4. Сделать временный коммит `git commit -m "exp: <гипотеза>"`.
  5. Запустить evaluator с редиректом вывода (НЕ заливать в контекст!):
       ob2h bench all --json > .ralph/run.log 2>&1
  6. Извлечь метрики и проверить floor-guard (`p95_ms`, `ast_golden`, `CONSTRAINTS.md`).
  7. Если floor-guard нарушен или краш → tail -n 40 .ralph/run.log → status=crash → git reset --hard <best_sha>.
  8. Если score улучшился ИЛИ (score == best И loc_delta < 0 с соблюдением CARVE_OUT_KEYWORDS) →
       status=keep, best_sha = HEAD.
     Иначе → status=discard → git reset --hard <best_sha>.
  9. Дописать строку в results.tsv и отправить ralph_iteration в ob2h:
     - keep    → verdict=verified
     - discard → verdict=failed + finding(kind="gotcha", content="почему гипотеза не сработала")
 10. Если 3 подряд discard/crash на одной идее (is_plateau) →
     запустить протокол doubt-driven-development (свежий контекст, строго ARTIFACT + CONTRACT, без истории!).
```
