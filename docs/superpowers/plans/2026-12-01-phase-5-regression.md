# Fase final do MVP — Regressão entre versões, fechamento e v1.0.0

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Entregar a regressão entre versões (baselines, deltas por evento, gates com exit 1), fechar as features adiadas (`validate`, `dataset check`, Markdown, config, RFC 3339), publicar a versão 1.0.0 e reescrever o README como apresentação do projeto.

**Architecture:** `ruleforge-core` ganha baseline, análise de regressão (classificação de deltas) e gates; `ruleforge-report` ganha o renderizador Markdown e o timestamp RFC 3339; `ruleforge-cli` ganha config (`ruleforge.json`), `validate`, `dataset check`, `baseline create|check` e a opção `--baseline`/`--config` no `test`. O relógio injetável continua garantindo determinismo.

**Tech Stack:** Rust 1.97.1; `jiff` (timestamp RFC 3339, substituto recomendado do `chrono`); `ruleforge-core/sigma/report/cli` existentes.

**Spec:** `IMPLEMENTATION_PLAN.md` (Fase 5), `ARCHITECTURE.md` §4.3–4.5, `SCOPE.md` §3/§5/§8, `TESTING_STRATEGY.md` §6/§9, `docs/examples/EXECUTION_EXAMPLE.md` §3–5, ADRs 007/014/015/013.

## Global Constraints

- MSRV 1.97.1; sem `unsafe`; sem `unwrap()`/`expect()` em produção.
- Sem "Fase" nas mensagens de commit (conventional commits: `feat`/`fix`/`docs`/`test`/`chore`).
- Exit codes: 0 sucesso · 1 gates reprovados · 2 insumos inválidos · 3 interno.
- `rule_hash` = BLAKE3 dos bytes originais do arquivo (decisão ADR-018); `dataset_hash` = BLAKE3 dos bytes do dataset. Sem `expectations_hash` separado (redundante: as expectativas estão nos bytes do dataset).
- Gates são configuráveis (`ruleforge.json`), com defaults como opinião do projeto (ADR-015).
- Classificação de deltas: `match→no_match` (`match`) = `detection_lost`; `match→no_match` (`no_match`) = `noise_removed`; `no_match→match` (`match`) = `detection_recovered`; `no_match→match` (`no_match`) = `noise_added`; `→evaluation_error` = `evaluation_degraded`; `evaluation_error→` = `evaluation_recovered`.

## Review Focus

Cinco modos de falha que o spec implica mas nenhum teste cobre — cada um ganha um teste na task dona.

1. **Baseline com `dataset_hash` divergente** — `baseline check`/`test --baseline` retorna erro claro sugerindo re-baseline, sem comparar datasets distintos.
2. **Regra nova melhor em tudo** — `detection_recovered`/`noise_removed`, exit 0, e o relatório **não** contém "melhor" (assert de conteúdo negativo).
3. **Anti-regressão silenciosa** — mudança que remove FP mas perde TP lista **ambas** as direções (FP e FN) no mesmo relatório.
4. **`--baseline` sem regra correspondente no baseline** — a regra é reportada como sem baseline (não comparada), sem pânico.
5. **`ruleforge.json` com campo desconhecido** — rejeitado (`deny_unknown_fields`), não silenciosamente ignorado.

---

### Task 1: Config `ruleforge.json` (core + cli)

**Files:** Create `crates/ruleforge-core/src/config.rs`; Create `crates/ruleforge-cli/src/config.rs`; Modify `crates/ruleforge-core/src/lib.rs`, `crates/ruleforge-cli/src/main.rs`, `crates/ruleforge-cli/src/commands/{eval,test}.rs`.

**Interfaces:**
- Consumes: `serde` (derive), `thiserror`.
- Produces: `struct Gates { fail_on_new_fn: bool, fail_on_evaluation_error: bool, warn_on_new_fp: bool, max_recall_drop_pct: Option<f64> }`, `struct Limits { max_rule_file_bytes: u64, max_event_line_bytes: usize, max_events_per_dataset: usize, max_rules: usize }`, `struct Config { limits: Limits, gates: Gates }` com `Default`; `fn load_config(path: Option<&Path>) -> Result<Config, ConfigError>` (CLI) com precedência `defaults < ruleforge.json < flags`.

- [ ] **Step 1:** Escreva o teste `config_rejects_unknown_fields` (core, `#[cfg(test)]`): `Config` com `#[serde(deny_unknown_fields)]`; JSON com campo `"foo": 1` → erro.
- [ ] **Step 2:** Implemente `Gates`/`Limits`/`Config` em `core/src/config.rs` com `Default` (limites 1 MiB/1 MiB/10⁶/10⁵; gates `fail_on_new_fn=true`, `fail_on_evaluation_error=true`, `warn_on_new_fp=true`, `max_recall_drop_pct=None`).
- [ ] **Step 3:** Implemente `load_config` na CLI (lê `ruleforge.json`, `deny_unknown_fields`, mescla com defaults).
- [ ] **Step 4:** Passe `Config` para `run_eval`/`run_test` (substituindo os `DatasetLimits::default()`/`RuleLimits::default()`).
- [ ] **Step 5:** Commit — `feat(core): add config with limits and gates`.

### Task 2: Baseline (core + report + cli)

**Files:** Create `crates/ruleforge-core/src/baseline.rs`; Modify `crates/ruleforge-report/src/{model,lib}.rs`; Modify `crates/ruleforge-cli/src/commands/{mod,test}.rs`; Create `crates/ruleforge-cli/src/commands/baseline.rs`.

**Interfaces:**
- Produces: `struct Baseline { schema_version: u64, created_at: CreatedAt, tool_version: String, engine_version: String, dataset: BaselineDataset, rules: Vec<BaselineRule> }`, `struct BaselineRule { rule_ref, title, rule_hash, source_path, outcomes: BTreeMap<String,String>, matrix: MatrixReport, metrics: MetricsReport }`; `fn to_json(&Baseline) -> Result<String, ReportError>`.

- [ ] **Step 1:** Escreva o teste `baseline_roundtrips` (core): `Baseline` → JSON → parse → igual (serde roundtrip).
- [ ] **Step 2:** Implemente `baseline.rs` + serialização JSON; `Baseline::from_run(rules, dataset, outcomes, clock, tool_version, engine_version)`.
- [ ] **Step 3:** Implemente `ruleforge baseline create --rules --dataset -o <file>` (CLI), gravando o baseline JSON.
- [ ] **Step 4:** Commit — `feat(core): add baseline model`.

### Task 3: Regressão — deltas, gates e `baseline check`/`test --baseline` (core + cli)

**Files:** Create `crates/ruleforge-core/src/regression.rs`; Modify `crates/ruleforge-cli/src/commands/{baseline,test}.rs`; Modify `crates/ruleforge-report/src/model.rs` (seção `regression`).

**Interfaces:**
- Produces: `enum DeltaKind { DetectionLost, NoiseRemoved, DetectionRecovered, NoiseAdded, EvaluationDegraded, EvaluationRecovered }`, `struct Delta { event_id: String, before: String, after: String, expected: String, kind: DeltaKind }`, `fn compare_baseline(current: &BaselineRule, baseline: &BaselineRule) -> RegressionOutcome` (deltas + deltas de métrica + veredictos de gate), `enum GateVerdict { Pass, Fail, Warn }`.

- [ ] **Step 1:** Escreva `regression_classifies_the_canonical_deltas` (core): v1→v2 (matrizes/outcomes canônicos) produz `detection_lost=[evt-004]` e `noise_removed=[evt-007]`, gate `fail_on_new_fn` = Fail, `fail_on_evaluation_error` = Pass, `warn_on_new_fp` = Pass, e deltas de métrica (recall −0.2, precision +0.0857).
- [ ] **Step 2:** Implemente `regression.rs` (classificação de deltas + gates + deltas de métrica).
- [ ] **Step 3:** Implemente `ruleforge baseline check --rules --dataset --baseline` e a flag `--baseline` no `test`, com exit 1 quando um gate `Fail`; erro claro quando `dataset_hash` diverge (re-baseline).
- [ ] **Step 4:** Commit — `feat(core): add regression analysis and gates`.

### Task 4: Renderizador Markdown (report)

**Files:** Create `crates/ruleforge-report/src/markdown.rs`; Modify `crates/ruleforge-report/src/lib.rs`.

**Interfaces:**
- Produces: `fn to_markdown(&Report) -> String` com tabela por regra, métricas, deltas e o **texto fixo de limitação de interpretação**.

- [ ] **Step 1:** Escreva `markdown_contains_limitation_text` (report): `to_markdown` contém "não constituem garantia" (texto fixo) e a matriz da regra.
- [ ] **Step 2:** Implemente `to_markdown`.
- [ ] **Step 3:** Commit — `feat(report): add Markdown renderer`.

### Task 5: `validate` e `dataset check` + `RF-DS-010` (cli)

**Files:** Create `crates/ruleforge-cli/src/commands/{validate,dataset}.rs`; Modify `crates/ruleforge-cli/src/commands/mod.rs`, `crates/ruleforge-cli/src/main.rs`.

**Interfaces:**
- Produces: `ruleforge validate --rules [--json]` (diagnósticos, exit 2 se erro); `ruleforge dataset check --dataset [--json]` (diagnósticos + aviso `RF-DS-010` para `rule_ref` sem regra carregada).

- [ ] **Step 1:** Escreva o teste `validate_and_dataset_check` (cli): `validate` sobre o diretório canônico → exit 0; sobre duplicata → exit 2 + `RF-RU-001`; `dataset check` sobre dataset cujo `rule_ref` não tem regra → aviso `RF-DS-010`.
- [ ] **Step 2:** Adicione `DiagnosticCode::UnknownRuleReference` → `"RF-DS-010"` (core) e a verificação no `dataset check`.
- [ ] **Step 3:** Implemente os dois comandos.
- [ ] **Step 4:** Commit — `feat(cli): add validate and dataset check commands`.

### Task 6: Timestamp RFC 3339 (report)

**Files:** Modify `crates/ruleforge-report/src/model.rs`, `crates/ruleforge-report/Cargo.toml`; Modify `crates/ruleforge-report/tests/{golden.rs,fixtures/report_v1.json}`.

**Interfaces:**
- Produces: `CreatedAt` serializado como string RFC 3339 (via `jiff`), substituindo `{secs,nanos}`.

- [ ] **Step 1:** Adicione `jiff` a `ruleforge-report`.
- [ ] **Step 2:** Reescreva `CreatedAt` (nova chave `jiff::Timestamp`), regenere o golden e atualize os testes.
- [ ] **Step 3:** Commit — `feat(report): format timestamps as RFC 3339`.

### Task 7: Versão 1.0.0 e README

**Files:** Modify `Cargo.toml`; Rewrite `README.md`; Modify `crates/ruleforge-report/tests/golden.rs` (tool_version no golden).

**Interfaces:**
- Produces: `version = "1.0.0"` no workspace; README como apresentação do projeto (o que é, o que faz, comandos, exemplos, limitações), sem o enquadramento de "pacote de fundação".

- [ ] **Step 1:** Bump `[workspace.package] version = "1.0.0"`; ajuste o golden (`tool_version: "1.0.0"`).
- [ ] **Step 2:** Reescreva `README.md` (visão geral, instalação, comandos `validate`/`dataset check`/`test`/`baseline`, cenário canônico, limitações, links para `docs/`).
- [ ] **Step 3:** Commit — `chore: release version 1.0.0` e `docs: rewrite README`.

## Final validation

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

Depois: atualizar `IMPLEMENTATION_PLAN.md`, `docs/rsigma-contract.md` e `ARCHITECTURE.md` (§4.5 já marca `validate`/`dataset check`/`baseline` como implementados); verificar o cenário completo de `EXECUTION_EXAMPLE.md` (baseline v1 → test v2 com regressão → exit 1).
