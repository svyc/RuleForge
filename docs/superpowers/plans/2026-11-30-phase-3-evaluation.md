# Fase 3 — Avaliação: suíte de semântica e comando `ruleforge eval`

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Provar que o motor avalia os modificadores Sigma conforme a especificação e tornar a avaliação usável por um comando `ruleforge eval`.

**Architecture:** A Fase 2 já entregou o `RsigmaEngine` (build + `evaluate` + normalização para `EvaluationOutcome`) e o matching canônico. A Fase 3 fecha o que falta da "avaliação": uma suíte de semântica que percorre o motor (`rsigma-parser`/`rsigma-eval` 0.28.0) caso a caso, e um subcomando CLI que orquestra `load_rules` → `RsigmaEngine::build` → `evaluate` e imprime os pares `(rule_ref, event_id)` com `match`/`no_match`.

**Tech Stack:** Rust 1.97.1, Edition 2024; `rsigma-parser`/`rsigma-eval =0.28.0`; `clap` 4.6 (derive), `anyhow` 1 (somente no binário); `ruleforge-core`, `ruleforge-sigma`.

**Spec:** `IMPLEMENTATION_PLAN.md` (Fase 3), `TESTING_STRATEGY.md` §4, `ARCHITECTURE.md` §9/§10, `SCOPE.md` §8–9, `DECISIONS.md` ADR-010/017.

## Global Constraints

- MSRV 1.97.1, Edition 2024; `unsafe_code = forbid`; `expect_used`/`unwrap_used` são `warn` (viram erro via `-D warnings`).
- Erros: `thiserror` nas bibliotecas, `anyhow` só no binário. Proibido `unwrap()`/`expect()` em produção sem invariante.
- Nenhum tipo `rsigma_*` fora de `ruleforge-sigma`; o binário só consome a API pública do adapter.
- Sem paralelismo, sem Tokio, sem `tracing` nesta fase (lote/progresso e a trait `SigmaEngine` ficam para Fase 4+; YAGNI).
- Exit codes: 0 sucesso · 2 insumos inválidos/dados · 3 erro interno (o gate 1 é da Fase 5).
- Saída da CLI é a camada de saída (`println!` permitido); diagnóstico de erro vai para stderr.

## Review Focus

Estes cinco modos de falha o spec implica mas nenhum teste da Fase 2 cobre — cada um ganha um teste na Task 3.

1. **Regra sem nenhum match** — `eval` deve imprimir só `no_match` e sair 0, nunca tratar como erro.
2. **Regra sem `id`** — o `rule_ref` é o slug do arquivo e aparece no output, sem pânico.
3. **`--rules` apontando para um diretório** — todas as regras são avaliadas (descoberta recursiva).
4. **Evento que não casa com nenhuma regra carregada** — sai `no_match` limpo por regra, sem resultado órfão.
5. **`id` duplicado entre arquivos** — `eval` reporta `RF-RU-001` e sai 2, em vez de avaliar só uma regra.

---

### Task 1: Suíte de semântica — Grupo A (núcleo)

**Files:**
- Create: `crates/ruleforge-sigma/tests/semantics.rs`

**Interfaces:**
- Consumes: `rsigma_parser::parse_sigma_yaml`, `rsigma_eval::{Engine, event::JsonEvent}` (contrato da Fase 2).
- Produces: helper `fn matches(detection: &str, event: &serde_json::Value) -> bool` e os testes `core_modifiers_match_the_spec` e `condition_combinators_match_the_spec`.

- [ ] **Step 1: Escreva o helper `matches`**

O helper monta o YAML com wrapper fixo e devolve `!engine.evaluate(&JsonEvent::borrow(&event)).is_empty()`:

```rust
fn matches(detection: &str, event: &serde_json::Value) -> bool {
    let yaml = format!("title: Case\nlogsource:\n  category: test\ndetection:\n{detection}");
    let collection = parse_sigma_yaml(&yaml).expect("rule parses");
    let mut engine = Engine::new();
    engine.add_collection(&collection).expect("rule compiles");
    !engine.evaluate(&JsonEvent::borrow(event)).is_empty()
}
```

O argumento `detection` é o corpo do bloco `detection:` (seleções + `condition`), já indentado.

- [ ] **Step 2: Escreva `core_modifiers_match_the_spec`**

Tabela `(nome, detection, event, esperado)`, com `esperado` = `true` casa / `false` não casa:

| Nome | `detection` | `event` | esperado |
|---|---|---|---|
| exact_hit | `sel:\n    Image: 'C:\Windows\System32\whoami.exe'\ncondition: sel` | `{"Image":"C:\Windows\System32\whoami.exe"}` | true |
| exact_miss | idem | `{"Image":"C:\Windows\System32\cmd.exe"}` | false |
| contains_hit | `sel:\n    CommandLine\|contains: 'whoami'\ncondition: sel` | `{"CommandLine":"cmd /c whoami"}` | true |
| contains_miss | idem | `{"CommandLine":"Get-Process"}` | false |
| startswith_hit | `sel:\n    Image\|startswith: 'C:\Windows'\ncondition: sel` | `{"Image":"C:\Windows\System32\cmd.exe"}` | true |
| endswith_hit | `sel:\n    Image\|endswith: '.exe'\ncondition: sel` | `{"Image":"a.exe"}` | true |
| endswith_miss | idem | `{"Image":"a.dll"}` | false |
| wildcard_hit | `sel:\n    CommandLine: '*whoami*'\ncondition: sel` | `{"CommandLine":"x whoami y"}` | true |
| wildcard_miss | idem | `{"CommandLine":"x ls y"}` | false |
| list_or_hit | `sel:\n    Image: ['a.exe','b.exe']\ncondition: sel` | `{"Image":"b.exe"}` | true |
| list_or_miss | idem | `{"Image":"c.exe"}` | false |
| all_and_hit | `sel:\n    CommandLine\|contains\|all: ['-NoProfile','whoami']\ncondition: sel` | `{"CommandLine":"-NoProfile whoami"}` | true |
| all_and_miss | idem | `{"CommandLine":"whoami"}` | false |
| exists_hit | `sel:\n    field\|exists: true\ncondition: sel` | `{"field":"x"}` | true |
| exists_miss | idem | `{}` | false |
| keyword_hit | `keywords:\n    - whoami\ncondition: keywords` | `{"a":"run whoami now"}` | true |
| keyword_miss | idem | `{"a":"run ls now"}` | false |
| null_hit | `sel:\n    field: null\ncondition: sel` | `{"field": null}` | true |
| null_miss | idem | `{"field":"x"}` | false |

O teste itera: `assert_eq!(matches(detection, &event), expected, "{name}")`.

- [ ] **Step 3: Escreva `condition_combinators_match_the_spec`**

| Nome | `detection` | `event` | esperado |
|---|---|---|---|
| and_hit | `a:\n    Image: 'a.exe'\nb:\n    CommandLine\|contains: 'whoami'\ncondition: a and b` | `{"Image":"a.exe","CommandLine":"whoami"}` | true |
| and_miss | idem | `{"Image":"a.exe"}` | false |
| or_hit | `a:\n    Image: 'a.exe'\nb:\n    Image: 'b.exe'\ncondition: a or b` | `{"Image":"b.exe"}` | true |
| not_hit | `a:\n    CommandLine\|contains: 'whoami'\nb:\n    CommandLine\|contains: '/all'\ncondition: a and not b` | `{"CommandLine":"whoami"}` | true |
| not_miss | idem | `{"CommandLine":"whoami /all"}` | false |
| one_of_hit | `sel_1:\n    Image: 'a.exe'\nsel_2:\n    Image: 'b.exe'\nsel_3:\n    Image: 'c.exe'\ncondition: 1 of sel_*` | `{"Image":"b.exe"}` | true |
| all_of_hit | `sel_1:\n    Image: 'a.exe'\nsel_2:\n    CommandLine\|contains: 'whoami'\ncondition: all of them` | `{"Image":"a.exe","CommandLine":"whoami"}` | true |

- [ ] **Step 4: Rode e observe o comportamento real do motor**

Run: `cargo test -p ruleforge-sigma --test semantics`
Expected: revela o comportamento real por caso. Não "consertar" o motor.

- [ ] **Step 5: Reconcilie as expectativas com a spec**

Para cada caso divergente, confira a especificação Sigma v2.1.0. Motor certo → corrija o `esperado`. Motor divergindo da spec → mova para a Task 2 e anote.

- [ ] **Step 6: Rode e veja o Grupo A verde**

Run: `cargo test -p ruleforge-sigma --test semantics`
Expected: casos do Grupo A passam.

- [ ] **Step 7: Commit**

```bash
git add crates/ruleforge-sigma/tests/semantics.rs
git commit -m "test(sigma): prove core modifier semantics (Grupo A)"
```

### Task 2: Suíte de semântica — Grupo B (exóticos)

**Files:**
- Modify: `crates/ruleforge-sigma/tests/semantics.rs`

**Interfaces:**
- Consumes: `matches` da Task 1.
- Produces: teste `exotic_modifiers_documented_behavior`.

- [ ] **Step 1: Escreva `exotic_modifiers_documented_behavior`**

Casos verificados contra os testes de conformidade do próprio RSigma (`modifier_conformance.rs`); `|base64` codifica o valor da regra, `|base64offset`/`|windash` exigem `|contains`:

| Recurso | `detection.sel` | `event` | esperado (spec) |
|---|---|---|---|
| `\|re` | `CommandLine\|re: 'cmd.*whoami'` | `{"CommandLine":"cmd /c whoami"}` | true |
| `\|re` (neg) | idem | `{"CommandLine":"powershell whoami"}` | false |
| `\|base64` | `Data\|base64: 'whoami'` | `{"Data":"d2hvYW1p"}` | true |
| `\|base64offset` | `Data\|base64offset\|contains: 'Test'` | `{"Data":"VGVzdGluZw=="}` | true |
| `\|windash` | `CommandLine\|windash\|contains: '-NoProfile'` | `{"CommandLine":"/NoProfile"}` | true |
| `\|cidr` | `SourceIp\|cidr: '10.0.0.0/8'` | `{"SourceIp":"10.1.2.3"}` | true |
| `\|cased` | `Image\|cased: 'cmd.exe'` | `{"Image":"cmd.exe"}` | true |
| `\|fieldref` | `Target\|fieldref: Source` | `{"Source":"x","Target":"x"}` | true |
| `\|gt` | `Count\|gt: 5` | `{"Count":10}` | true |

Cada recurso com um caso negativo (`re_miss`, `base64_miss`, `cidr_miss`, `cased_miss`, `gt_miss`) para demonstrar a semântica.

- [ ] **Step 2: Rode e observe**

Run: `cargo test -p ruleforge-sigma --test semantics exotic_modifiers_documented_behavior`
Expected: revela divergências. Não "consertar" o motor.

- [ ] **Step 3: Documente divergências**

Cada caso divergente vira `#[ignore = "divergência registrada — ver <nome>"]` com comentário `observado vs esperado`. Conformes ficam como asserts normais. Inventário no cabeçalho do teste.

- [ ] **Step 4: Rode e veja passar (com `#[ignore]` declarados)**

Run: `cargo test -p ruleforge-sigma --test semantics`
Expected: conformes passam; divergências ficam `#[ignore]` (nunca apagadas).

- [ ] **Step 5: Commit**

```bash
git add crates/ruleforge-sigma/tests/semantics.rs
git commit -m "test(sigma): document exotic modifier behavior (Grupo B)"
```

### Task 3: Teste de integração da CLI (RED)

**Files:**
- Create: `crates/ruleforge-cli/tests/cli.rs`

**Interfaces:**
- Consumes: binário `ruleforge` via `env!("CARGO_BIN_EXE_ruleforge")`; caminhos relativos a `env!("CARGO_MANIFEST_DIR")` para `../../docs/examples/...`.
- Produces: testes de saída e exit code do `eval` que a Task 4 fará passar.

- [ ] **Step 1: Escreva o teste `eval_prints_canonical_matches`**

Rode `ruleforge eval --rules docs/examples/rules/whoami_v1.yml --dataset docs/examples/datasets/process_creation_demo.jsonl`, capture stdout, afirme: exit 0; cabeçalho contém `(49e1f2c3-8a9b-4c1d-9e2f-0123456789ab)`; `match` para `evt-001..005, evt-007, evt-008`; `no_match` para `evt-006, evt-009, evt-010`.

- [ ] **Step 2: Escreva os cinco testes do Review Focus**

Um teste por item (com `tempfile`):
1. Regra sem match → exit 0, só `no_match`.
2. Regra sem `id` → output usa o slug do arquivo.
3. `--rules` = diretório com duas regras → dois cabeçalhos.
4. Evento sem match em nenhuma regra → `no_match` por regra.
5. Dois arquivos com o mesmo `id` → exit 2 e stderr contém `RF-RU-001`.

- [ ] **Step 3: Rode e veja falhar**

Run: `cargo test -p ruleforge-cli --test cli`
Expected: falha — o binário atual é `fn main() {}` e ignora os argumentos (stdout vazio, sem subcomando `eval`).

- [ ] **Step 4: Commit do teste (opcional; se preferir, junte ao commit da Task 4)**

```bash
git add crates/ruleforge-cli/tests/cli.rs
git commit -m "test(cli): specify ruleforge eval output and exit codes"
```

### Task 4: Comando `ruleforge eval` (GREEN)

**Files:**
- Modify: `Cargo.toml`, `crates/ruleforge-cli/Cargo.toml`
- Modify: `crates/ruleforge-cli/src/main.rs`
- Create: `crates/ruleforge-cli/src/commands/mod.rs`, `crates/ruleforge-cli/src/commands/eval.rs`

**Interfaces:**
- Consumes: `ruleforge_sigma::{load_rules, RuleLimits, RsigmaEngine}`, `ruleforge_core::dataset::{load_dataset, DatasetLimits}`, `ruleforge_core::outcome::Outcome`.
- Produces: binário `ruleforge` com `eval`; `fn run_eval(args: EvalArgs) -> anyhow::Result<()>`.

- [ ] **Step 1: Adicione `clap` e `anyhow`**

Em `[workspace.dependencies]`: `clap = { version = "4.6", features = ["derive"] }` e `anyhow = "1"`. Em `crates/ruleforge-cli/Cargo.toml`: `clap.workspace = true` e `anyhow.workspace = true`.

- [ ] **Step 2: Implemente `main.rs` e `commands/eval.rs`**

`main.rs`: `#[derive(Parser)] struct Cli { #[command(subcommand)] command: Command }`, `#[derive(Subcommand)] enum Command { Eval(EvalArgs) }`, `EvalArgs { #[arg(long)] rules: PathBuf, #[arg(long)] dataset: PathBuf }`. `main` chama `run` e mapeia erro → exit code: 0 sucesso; 2 para `SigmaAdapterError`/`DatasetError` (downcast via `anyhow` chain) ou erro de uso do clap; 3 caso contrário.

`commands/eval.rs`: `load_rules(&rules, &RuleLimits::default())?` → `RsigmaEngine::build(&load)?`; `load_dataset(&dataset, &DatasetLimits::default())?`. Para cada evento na ordem do dataset, `engine.evaluate(&event)`. Formato por regra:

```
<title> (<rule_ref>)
  <event_id> match|no_match
```

Linha em branco entre regras. `match` para `Outcome::Match`, `no_match` para `NoMatch`, `evaluation_error` para `EvaluationError` (reservado).

- [ ] **Step 3: Rode os testes e veja passar**

Run: `cargo test -p ruleforge-cli --test cli`
Expected: os seis testes da Task 3 passam.

- [ ] **Step 4: Rode manualmente o cenário canônico**

Run: `cargo run -p ruleforge-cli -- eval --rules docs/examples/rules/whoami_v1.yml --dataset docs/examples/datasets/process_creation_demo.jsonl`
Expected: cabeçalho `Suspicious Whoami Execution (49e1f2c3-8a9b-4c1d-9e2f-0123456789ab)` e exatamente 7 `match` + 3 `no_match`; exit 0.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates/ruleforge-cli
git commit -m "feat(cli): add ruleforge eval command"
```

## Final validation (antes de declarar concluída)

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

Depois: atualizar `IMPLEMENTATION_PLAN.md` (Fase 3), `docs/rsigma-contract.md` (limitações de semântica, se houver divergência) e registrar decisões novas em `DECISIONS.md`.
