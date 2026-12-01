# Fase 4 — Matriz de confusão, métricas e relatório JSON/terminal

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Calcular a matriz de confusão por regra a partir das expectativas por par e dos outcomes, derivar métricas null-aware, e emitir um relatório JSON estável e um resumo de terminal — expostos por `ruleforge test`.

**Architecture:** `ruleforge-core` ganha `metrics.rs` (matriz + métricas puras); `ruleforge-report` ganha o modelo de relatório (serde), o renderizador JSON e o resumo de terminal; `ruleforge-cli` ganha `commands/test.rs` que orquestra `load_rules` → `RsigmaEngine::build` → `evaluate` → `compute_confusion_matrix` → render. O relógio injetável (`Clock`) garante o golden byte a byte.

**Tech Stack:** Rust 1.97.1; `serde`/`serde_json`; `ruleforge-core` (domínio/métricas), `ruleforge-sigma` (motor), `ruleforge-report` (render), `ruleforge-cli` (clap/anyhow).

**Spec:** `IMPLEMENTATION_PLAN.md` (Fase 4), `TESTING_STRATEGY.md` §5 e §9, `ARCHITECTURE.md` §4.2/§4.4, `SCOPE.md` §7–8, `DECISIONS.md` ADR-006/013.

## Global Constraints

- MSRV 1.97.1, Edition 2024; `unsafe_code = forbid`; sem `unwrap()`/`expect()` em produção.
- `ruleforge-core` não conhece `rsigma-*`/`clap`/`tracing`; `ruleforge-report` só renderiza (não calcula); a regra de negócio (métrica) vive no `core`.
- Métricas `null` nunca viram `0`; toda exclusão tem motivo.
- Determinismo: ordenação estável (`BTreeMap`/ordenação), `Clock` injetável; sem `HashMap` em caminho que afete a saída.
- Exit codes: 0 sucesso · 2 insumos inválidos · 3 interno (o 1 dos gates é da Fase 5).
- **Adiado para a Fase 5 (confirmado pelo mantenedor):** `ruleforge.json` (config), `dataset check` + `RF-DS-010`, renderizador Markdown, gates/exit 1, regressão/baseline.

## Review Focus

Cinco modos de falha que o spec implica mas nenhum teste das fases anteriores cobre — cada um ganha um teste na task que o dono do código.

1. **Evento com `classification: malicious` mas sem expectativa aplicável** — não altera nenhuma célula (só `excluded`), nunca deriva FP/FN da classificação.
2. **Regra com `errors > 0`** — o par `evaluation_error` entra em `errors`, não em FN, e a métrica fica marcada `degraded`.
3. **Dataset com zero eventos ou regra sem par participante** — métricas todas `null` com `reason`, sem divisão por zero.
4. **Ordem dos eventos embaralhada** — o relatório JSON é idêntico (ordenação estável).
5. **`rule_ref` na expectativa sem regra carregada** — o par não aparece em nenhuma matriz (fica para o `RF-DS-010` da Fase 5).

---

### Task 1: Matriz de confusão (core)

**Files:**
- Create: `crates/ruleforge-core/src/metrics.rs`
- Modify: `crates/ruleforge-core/src/lib.rs` (módulo `metrics`)
- Test: `crates/ruleforge-core/tests/metrics.rs`

**Interfaces:**
- Consumes: `crate::model::{DatasetEvent, EventId, ExclusionReason, PairExpectation, RuleRef}`, `crate::outcome::Outcome`.
- Produces: `struct ConfusionMatrix` e `fn compute_confusion_matrix(rule: &RuleRef, events: &[DatasetEvent], outcomes: &BTreeMap<EventId, Outcome>) -> ConfusionMatrix`.

- [ ] **Step 1: Adicione `PartialOrd, Ord, Hash` a `ExclusionReason` e escreva o teste `matrix_matches_the_canonical_scenario`**

Carregue o dataset canônico e monte o mapa de outcomes conhecido (v1: match para evt-001…005,007,008; no_match para evt-006,009,010). Afirme `ConfusionMatrix { tp: 5, fp: 2, tn: 2, fn_: 0, errors: 0 }` e `excluded` com `{NotApplicable: 1}`. Afirme `matrix.total() == 10`.

- [ ] **Step 2: Rode e veja falhar**

Run: `cargo test -p ruleforge-core --test metrics`
Expected: falha (módulo `metrics` não existe).

- [ ] **Step 3: Implemente `ConfusionMatrix` e `compute_confusion_matrix`**

```rust
pub struct ConfusionMatrix {
    pub tp: u64, pub fp: u64, pub tn: u64, pub fn_: u64, pub errors: u64,
    pub excluded: BTreeMap<ExclusionReason, u64>,
}
impl ConfusionMatrix {
    pub fn excluded_total(&self) -> u64;
    pub fn total(&self) -> u64;  // tp+fp+tn+fn_+errors+excluded_total
}
```

Classificação por par: `Match` esperado + `Match` → tp; `Match` + `NoMatch` → fn_; `NoMatch` + `Match` → fp; `NoMatch` + `NoMatch` → tn; `EvaluationError` → errors; `Excluded(reason)` → excluded[reason]. Outcome ausente (não deve ocorrer para regra carregada) conta como `NoMatch`.

- [ ] **Step 4: Rode e veja passar**

Run: `cargo test -p ruleforge-core --test metrics`
Expected: `matrix_matches_the_canonical_scenario` passa.

- [ ] **Step 5: Escreva os testes de invariante e anti-mistura**

`matrix_total_is_the_event_count`: para uma matriz sintética (proptest, ≥200 casos), `total() == events.len()`. `classification_is_never_a_cell`: evento `malicious` sem expectativa e evento `applicable: false` entram só em `excluded` com o motivo certo. `matrix_is_order_independent`: calcular a matriz com os mesmos eventos em ordens diferentes produz o mesmo resultado (ordenação estável).

- [ ] **Step 6: Commit**

```bash
git add crates/ruleforge-core/src/metrics.rs crates/ruleforge-core/src/lib.rs crates/ruleforge-core/src/model.rs crates/ruleforge-core/tests/metrics.rs
git commit -m "feat(core): compute per-rule confusion matrix"
```

### Task 2: Métricas null-aware (core)

**Files:**
- Modify: `crates/ruleforge-core/src/metrics.rs`
- Test: `crates/ruleforge-core/tests/metrics.rs`

**Interfaces:**
- Consumes: `ConfusionMatrix` (Task 1).
- Produces: `enum MetricValue { Value(f64), Null { reason: &'static str } }` e `fn precision/recall/f1/fpr/accuracy(&ConfusionMatrix) -> MetricValue`.

- [ ] **Step 1: Escreva o teste `metrics_match_the_manual_arithmetic`**

Para a matriz v1 (TP=5, FP=2, TN=2, FN=0), afirme os literais: precision `Value(5.0/7.0)`, recall `Value(1.0)`, f1 `Value(10.0/12.0)`, fpr `Value(0.5)`, accuracy `Value(7.0/9.0)`. Para v2 (TP=4, FP=1, TN=3, FN=1): precision `4.0/5.0`, recall `4.0/5.0`, f1 `8.0/10.0`, fpr `0.25`, accuracy `7.0/9.0`. Compare com `f64` exato (mesmas operações).

- [ ] **Step 2: Escreva o teste `null_metrics_have_reasons`** (os 4 casos de denominador 0)

| Cenário | Assert |
|---|---|
| TP+FP=0 (sem prediction) | precision `Null{reason:"no_predictions"}` |
| TP+FN=0 (sem positivo) | recall `Null{reason:"no_positive_expectations"}` |
| FP+TN=0 (sem negativo) | fpr `Null{reason:"no_negative_expectations"}` |
| sem pares participes | f1/accuracy `Null{reason:"no_labeled_pairs"}` |

- [ ] **Step 3: Rode e veja falhar**

Run: `cargo test -p ruleforge-core --test metrics`
Expected: falha (`MetricValue` e as funções não existem).

- [ ] **Step 4: Implemente `MetricValue` e as 5 funções**

`precision = TP/(TP+FP)`; `recall = TP/(TP+FN)`; `f1 = 2TP/(2TP+FP+FN)`; `fpr = FP/(FP+TN)`; `accuracy = (TP+TN)/(TP+FP+TN+FN)`. Denominador 0 → `Null` com o `reason` da tabela. `accuracy` usa `labeled = tp+fp+tn+fn` como denominador.

- [ ] **Step 5: Rode e veja passar**

Run: `cargo test -p ruleforge-core --test metrics`
Expected: os dois testes passam.

- [ ] **Step 6: Commit**

```bash
git add crates/ruleforge-core/src/metrics.rs crates/ruleforge-core/tests/metrics.rs
git commit -m "feat(core): add null-aware metrics"
```

### Task 3: Modelo de relatório + renderizador JSON (report)

**Files:**
- Modify: `crates/ruleforge-report/Cargo.toml` (se faltar `serde`)
- Create: `crates/ruleforge-report/src/model.rs`, `crates/ruleforge-report/src/json.rs`
- Modify: `crates/ruleforge-report/src/lib.rs`
- Test: `crates/ruleforge-report/tests/golden.rs`

**Interfaces:**
- Consumes: `ruleforge_core::{metrics::{ConfusionMatrix, MetricValue}, hash::Blake3Hex, model::RuleRef}`.
- Produces: `struct Report`, `fn to_json(&Report) -> Result<String, ReportError>`, `struct ReportError`.

- [ ] **Step 1: Escreva o teste `report_json_is_stable`**

Monte um `Report` fixo (regra v1, matriz conhecida, métricas, `Clock` fixo `UNIX_EPOCH + 1_796_032_800s`), chame `to_json`, e afirme o JSON exato (string literal) com `schema_version: 1`, `created_at` determinístico, matriz e métricas (`precision` 0.7142857142857143, `recall` 1.0, etc.).

- [ ] **Step 2: Rode e veja falhar**

Run: `cargo test -p ruleforge-report --test golden`
Expected: falha (módulo não existe).

- [ ] **Step 3: Implemente `model.rs` e `json.rs`**

`Report` (serde `Serialize`): `schema_version: u64`, `tool_version: &'static str`, `engine_version: &'static str`, `created_at: CreatedAt` (serializado como `{ "secs": u64, "nanos": u32 }` via `Clock::now()` → `duration_since(UNIX_EPOCH)`), `dataset: DatasetInfo { path: String, dataset_hash: String, event_count: usize }`, `rules: Vec<RuleReport { rule_ref, title, level, degraded: bool, matrix: MatrixReport, metrics: MetricsReport, excluded_by_reason: BTreeMap<&'static str, u64> }>` (`degraded` é `true` quando `errors > 0`), `dataset_errors: Vec<String>`, `rule_diagnostics: Vec<String>`. `MetricsReport` serializa cada métrica como `{ "value": Option<f64>, "reason": Option<&'static str> }` (omite campos `None`). `to_json` usa `serde_json::to_string_pretty` e `ReportError` (thiserror).

- [ ] **Step 4: Rode e veja passar**

Run: `cargo test -p ruleforge-report --test golden`
Expected: `report_json_is_stable` passa.

- [ ] **Step 5: Commit**

```bash
git add crates/ruleforge-report
git commit -m "feat(report): add report model and JSON renderer"
```

### Task 4: Resumo de terminal (report)

**Files:**
- Create: `crates/ruleforge-report/src/terminal.rs`
- Test: `crates/ruleforge-report/tests/golden.rs` (ou `terminal.rs`)

**Interfaces:**
- Consumes: `Report` (Task 3).
- Produces: `fn to_terminal(&Report) -> String`.

- [ ] **Step 1: Escreva o teste `terminal_summary_lists_each_rule`**

Para o `Report` v1, afirme que `to_terminal` contém o `rule_ref`, a linha `TP`/`FP`/`TN`/`FN` com os números, e uma linha de métrica. Sem cores (a cor fica para Fase 5/`NO_COLOR`).

- [ ] **Step 2: Rode e veja falhar** → **Step 3: Implemente `to_terminal`** (tabela compacta por regra) → **Step 4: Rode e veja passar**

Run: `cargo test -p ruleforge-report --test golden`

- [ ] **Step 5: Commit**

```bash
git add crates/ruleforge-report/src/terminal.rs crates/ruleforge-report/src/lib.rs crates/ruleforge-report/tests/golden.rs
git commit -m "feat(report): add terminal summary renderer"
```

### Task 5: `ruleforge test` (CLI, test-first)

**Files:**
- Create: `crates/ruleforge-cli/src/commands/test.rs`
- Modify: `crates/ruleforge-cli/src/commands/mod.rs`, `crates/ruleforge-cli/src/main.rs`
- Test: `crates/ruleforge-cli/tests/cli.rs`

**Interfaces:**
- Consumes: `ruleforge_sigma::{load_rules, RuleLimits, RsigmaEngine, ENGINE_VERSION}`, `ruleforge_core::{dataset::load_dataset, dataset::DatasetLimits, metrics::compute_confusion_matrix, metrics::{...}, clock::SystemClock}`, `ruleforge_report::{Report, to_json, to_terminal}`.
- Produces: subcomando `test` com `--rules`, `--dataset`, `--report-dir` (default `reports/`); escreve `<report-dir>/report.json` e imprime o resumo.

- [ ] **Step 1: Escreva o teste `test_writes_canonical_report`**

Rode `ruleforge test --rules whoami_v1.yml --dataset demo.jsonl --report-dir <tempdir>`; afirme exit 0; leia `<tempdir>/report.json`, parse com `serde_json`, e afirme: `schema_version == 1`, a regra tem `matrix.tp == 5`, `matrix.fp == 2`, `matrix.tn == 2`, `matrix.fn == 0`, e `metrics.precision.value ≈ 0.7142857142857143`. Afirme também que a saída do terminal contém o `rule_ref`.

- [ ] **Step 2: Escreva `test_reports_invalid_inputs`**

Rode `ruleforge test --rules <arquivo inexistente> --dataset demo.jsonl`; afirme exit 2.

- [ ] **Step 3: Rode e veja falhar**

Run: `cargo test -p ruleforge-cli --test cli`
Expected: falha (`test` ainda não é subcomando).

- [ ] **Step 4: Implemente `commands/test.rs`**

Orquestre: `load_rules` → `RsigmaEngine::build` → `load_dataset` → para cada evento `evaluate` → agrupe outcomes por regra → para cada regra `compute_confusion_matrix` → monte `Report` (com `SystemClock`) → `to_json` (grava) → `to_terminal` (imprime). Reuse a lógica de exit code (2/3) e a checagem de diagnósticos (`is_error`) do `eval`.

- [ ] **Step 5: Rode e veja passar**

Run: `cargo test -p ruleforge-cli --test cli`
Expected: os dois testes passam.

- [ ] **Step 6: Commit**

```bash
git add crates/ruleforge-cli
git commit -m "feat(cli): add ruleforge test command"
```

## Final validation (antes de declarar concluída)

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

Depois: atualizar `IMPLEMENTATION_PLAN.md` (Fase 4), `docs/rsigma-contract.md` (se necessário) e registrar decisões novas em `DECISIONS.md`.
