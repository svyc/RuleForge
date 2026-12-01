# ARCHITECTURE.md — RuleForge

**Versão 1.1 — 2026-11-30** (v1.1: auditoria final de diferencial vs RSigma 0.28.0 — ADR-023). Este documento descreve a arquitetura de referência para o MVP (Fases 0–5) e os pontos de extensão pós-MVP. Alterações exigem ADR em `DECISIONS.md`.

---

## 1. Visão geral

RuleForge é um pipeline local, offline, determinístico: descobre regras Sigma e datasets JSONL no filesystem, valida os insumos, avalia cada par (regra, evento) com o motor RSigma, calcula a matriz de confusão por regra a partir das **expectativas por (regra, evento)**, compara com baselines para regressão e emite relatórios reproduzíveis.

Decisão estruturante (ADR-003): o motor Sigma é a biblioteca **RSigma** (`rsigma-parser` + `rsigma-eval` =0.28.0), consumida **em processo**, isolada atrás de um adapter. O RuleForge não implementa parser/evaluator Sigma; seu diferencial é a camada de QA (expectativas por par, matriz de confusão, regressão A/B, evidências com hashes, reprodutibilidade).

**Fronteira de funcionalidade com o RSigma (ADR-003, verificado na tag v0.28.0 em 2026-11-30)** — o leitor de arquitetura precisa conhecer antes de desenhar qualquer componente: o RSigma 0.28.0 **já fornece** `rule lint` (catálogo da tag: 91 checks emitidas + 1 reservada; README diz "90", desatualizado), `rule backtest` (expectativas de contagem por regra + JSON/JUnit + exit codes), `rule test` (exemplares embutidos por regra), `rule tune`, `rule scorecard` (`precision_proxy = (fires − unexpected)/fires`, `recall = expectativas aprovadas/total`), `rule coverage` (ATT&CK por tags), `engine explain` e a action `timescale/rsigma-action@v1`. **Nenhum desses é re-implementado aqui.** O que a tag não oferece — e portanto é arquitetura do RuleForge: dataset externo com ground truth por par `(rule_id, event_id)`, matriz de confusão por regra com denominadores e null-aware, comparação A/B entre versões com delta por evento, baselines com hashes de insumos e reprodutibilidade byte a byte. Sempre que uma fase tocar uma área em que o RSigma já atua (FP analysis, ATT&CK, CI), a tarefa começa lendo ADR-003/ADR-023.

### Crates (workspace Cargo, Edition 2024, resolver 3)

| Crate | Papel | Depende de |
|---|---|---|
| `ruleforge-core` | Domínio puro: tipos (`SigmaRuleRef`, `DatasetEvent`, `Expectation`, `EvaluationOutcome`, `ConfusionMatrix`, `MetricValue`, `Diagnostic`), loading de datasets, métricas, análise de regressão. **Sem I/O além de leitura de arquivos de dataset; sem dependência do motor.** | serde, serde_json, blake3, thiserror, walkdir (descoberta de datasets) |
| `ruleforge-sigma` | Adapter do motor: descoberta de regras, parse+validação via `rsigma-parser`, avaliação via `rsigma-eval`, mapeamento de erros do motor para `Diagnostic`. **Única crate que importa `rsigma-*`.** | rsigma-parser, rsigma-eval (=0.28.0), ruleforge-core, walkdir, thiserror |
| `ruleforge-report` | Renderização de relatórios: JSON (contrato versionado), Markdown, resumo de terminal. Sem lógica de decisão/gates. | ruleforge-core, serde_json, thiserror |
| `ruleforge-cli` | Binário `ruleforge`: CLI `clap`, config (`ruleforge.json`), orquestração do pipeline, exit codes. `anyhow` permitido apenas aqui. | todas as acima, clap, tracing, tracing-subscriber, anyhow |

**Avaliação da hipótese original de 8 crates** (proposta no levantamento): `ruleforge-dataset`, `ruleforge-evaluator`, `ruleforge-metrics`, `ruleforge-regression` como crates separadas foram **rejeitadas** (ADR-002): todas compartilham os mesmos tipos de domínio (`DatasetEvent`, `Expectation`, outcomes) e evoluem juntas — separá-las hoje é module-itis. As 4 crates acima mantêm as fronteiras reais: (a) adapter do motor externo, (b) contratos de relatório, (c) domínio puro, (d) aplicação.

```
ruleforge/
├── Cargo.toml              # workspace (resolver 3, edition 2024, MSRV 1.97.1)
├── rust-toolchain.toml
├── AGENTS.md, SCOPE.md, ARCHITECTURE.md, IMPLEMENTATION_PLAN.md, DECISIONS.md,
│   TESTING_STRATEGY.md, THREAT_MODEL.md, OPENCODE_AGENT_STRATEGY.md, HANDOFF_PROMPT.md
├── .github/workflows/ci.yml
├── .opencode/              # agents/, skills/ (criados nas fases conforme estratégia)
├── crates/
│   ├── ruleforge-core/     # lib
│   ├── ruleforge-sigma/    # lib
│   ├── ruleforge-report/   # lib
│   └── ruleforge-cli/      # bin "ruleforge"
├── datasets/               # datasets do projeto (JSONL)
├── rules/                  # regras Sigma do projeto
├── baselines/             # baselines versionadas (JSON)
├── tests/                  # fixtures de integração (código-teste em crates/*/tests/)
├── docs/                   # RUST_STACK_GUIDE.md, examples/
└── benches/                # Criterion (Fase 9)
```

## 2. Diagrama de componentes e fluxo de dados

```mermaid
flowchart TB
    subgraph CLI["ruleforge-cli (bin)"]
        CFG["Config\nruleforge.json + flags"]
        ORCH["Orquestrador de pipeline"]
        EXIT["Exit codes\n0/1/2/3"]
    end

    subgraph SIGMA["ruleforge-sigma (adapter do motor)"]
        DISC_R["Descoberta de regras\nwalkdir + limites"]
        PARSE["Parse + validação\nrsigma-parser"]
        EVAL["Avaliação\nrsigma-eval Engine"]
        EXPL["Evidências\nexplain_rule (Fase 6+)"]
    end

    subgraph CORE["ruleforge-core (domínio puro)"]
        DISC_D["Loader de datasets\nJSONL streaming"]
        DOM["Modelo de domínio\nDatasetEvent / Expectation"]
        MET["Métricas\nConfusionMatrix por regra"]
        REG["Regressão\ndeltas vs baseline"]
        DIAG["Diagnósticos estruturados"]
        CLOCKS["Clock injetável (determinismo)"]
        HASH["Hashes blake3 de insumos"]
    end

    subgraph REPORT["ruleforge-report"]
        JSONR["Relatório JSON\n(schema versionado)"]
        MDR["Relatório Markdown"]
        TERM["Resumo no terminal"]
    end

    RULES[("rules/*.yml\n(inputs não confiáveis)")]
    DATA[("datasets/*.jsonl\n(inputs não confiáveis)")]
    BASE[("baselines/*.json")]

    RULES --> DISC_R --> PARSE --> EVAL
    DATA --> DISC_D --> DOM
    PARSE --> DIAG
    EVAL --> DOM
    DOM --> MET --> REG
    BASE --> REG
    EVAL --> DIAG
    DIAG --> MET
    MET --> JSONR
    REG --> MDR
    MET --> TERM
    HASH --> JSONR
    ORCH --> DISC_R & DISC_D & EVAL & MET & REG & JSONR & MDR & TERM
    CFG --> ORCH
    ORCH --> EXIT
```

## 3. Fluxo completo (fluxo de referência ponta a ponta)

`ruleforge test --rules ./rules --dataset ./datasets --baseline ./baselines --report-dir ./reports`:

```mermaid
sequenceDiagram
    participant U as Analista/CI
    participant CLI as ruleforge-cli
    participant SIG as ruleforge-sigma
    participant CORE as ruleforge-core
    participant REP as ruleforge-report

    U->>CLI: ruleforge test --rules --dataset [--baseline] [--report-dir]
    CLI->>CLI: carrega config (defaults < ruleforge.json < flags)

    CLI->>SIG: discover_rules(dir) [limites de tamanho/quantidade]
    SIG->>SIG: walkdir; parse_sigma_yaml por arquivo (rsigma-parser)
    SIG-->>CLI: Vec<SigmaRuleRef> + Diagnostics (regras inválidas/duplicadas/correlação/placeholder)

    CLI->>CORE: load_datasets(dir) [streaming linha a linha]
    CORE->>CORE: valida schema v1, event_id único, limits
    CORE-->>CLI: Vec<DatasetEvent> + DatasetErrors (arquivo, linha, motivo)

    CLI->>SIG: evaluate(rules, events) [batch]
    SIG->>SIG: Engine::new(); add_collection(); para cada evento: JsonEvent::borrow + engine.evaluate
    SIG-->>CLI: Vec<EvaluationOutcome> por (rule_ref, event_id): match | no_match | evaluation_error + evidências

    CLI->>CORE: compute_metrics(outcomes, expectations)
    CORE->>CORE: matriz por regra; excluídos com motivo; métricas null-aware
    CORE-->>CLI: ConfusionMatrixSet + MetricSummary

    CLI->>CORE: compare_baseline(outcomes, baseline) [se --baseline]
    CORE->>CORE: deltas por evento e por métrica; classificação (detecção perdida/recuperada, ruído)
    CORE-->>CLI: RegressionAnalysis + vereditos de gates

    CLI->>REP: render(report_model)
    REP-->>U: reports/report.json, report.md, resumo terminal
    CLI-->>U: exit code 0/1/2/3 conforme gates + política de falha parcial
```

Como os dados atravessam cada camada:

1. **Entrada bruta** (YAML/JSONL) é tratada como não confiável: verificação de tamanho (`fs::metadata`) **antes** de ler; linha de JSONL lida com limite de bytes; erros nunca entram nos tipos de domínio sem virar `Diagnostic`.
2. **ruleforge-sigma** converte a saída do motor em tipos do domínio (`EvaluationOutcome`), perdendo o mínimo: preserva `rule_ref` (id/title), identificação de pares, e mapa `field → matched` como evidência.
3. **ruleforge-core** é puro: dados já carregados → métricas → regressão. Determinístico por construção (ordenação estável por `(rule_ref, event_id)`; BTreeMap/BTreeSet ou sort explícito no fim).
4. **ruleforge-report** recebe um **modelo de relatório** já resolvido e apenas renderiza; nenhum cálculo novo.
5. **ruleforge-cli** decide exit code e imprime; contém a única dependência de `anyhow`.

## 4. Contratos de entrada e saída

### 4.1 Tipos centrais

Os contratos implementados estão em [docs/dataset-v1.md](docs/dataset-v1.md) (dataset, Fase 1) e [docs/rsigma-contract.md](docs/rsigma-contract.md) (adapter, Fase 2). Os tipos de domínio ficam em `ruleforge-core` (`model`, `dataset`, `diagnostic`, `hash`, `clock`, `rule`, `outcome`); `ruleforge-sigma` converte a saída do motor para eles.

```rust
// ruleforge-core (esqueleto conceitual — ver guia de stack para o modelo completo)
pub struct SigmaRuleRef { pub rule_ref: RuleRef, pub title: String, pub source_path: PathBuf, pub rule_hash: Blake3Hex }
pub struct DatasetEvent { schema_version: u64, pub event_id: EventId, pub event: serde_json::Map<String, serde_json::Value>, pub labels: Labels, expectations: Vec<Expectation> }
pub struct Labels { pub classification: Classification /* benign|malicious|unknown */, pub technique: Option<String>, pub scenario: Option<String>, pub origin: Option<String> }
pub struct Expectation { pub rule_ref: RuleRef, pub applicable: bool, pub expected: Expected /* match|no_match|unknown */ }
pub enum Outcome { Match { evidence: Vec<FieldHit> }, NoMatch, EvaluationError { code: EvalErrorCode, message: String } }
pub struct EvaluationOutcome { pub rule_ref: RuleRef, pub event_id: EventId, pub outcome: Outcome }
```

`RuleRef` — referência estável à regra: `id` (UUID Sigma) se existir; senão slug do caminho do arquivo (ex.: `whoami_exec`). O `rule_ref` é a chave das expectativas, das matrizes e das baselines.

### 4.2 Matriz de confusão e métricas (contrato matemático)

Por regra R, sobre o dataset D:

- Universo contável: `total_events = |D|`.
- Pares participes: `labeled = |{e : exp(e,R).applicable ∧ exp.expected ∈ {match,no_match}}|`.
- Células: `TP`, `FP`, `TN`, `FN` conforme `SCOPE.md` §7; `errors` = outcomes `EvaluationError` sobre pares participantes; `excluded` = eventos sem expectativa aplicável, com motivos (`no_expectation` | `not_applicable` | `expected_unknown`).
- Identidade de contagem (testada, ver `TESTING_STRATEGY.md`): `TP+FP+TN+FN+errors+excluded = total_events`.

| Métrica | Fórmula | Valor quando denominador 0 |
|---|---|---|
| precision | `TP/(TP+FP)` | `null` — `reason: no_predictions` |
| recall (detection rate) | `TP/(TP+FN)` | `null` — `reason: no_positive_expectations` |
| f1 | `2TP/(2TP+FP+FN)` | `null` — `reason: no_labeled_pairs` |
| fpr | `FP/(FP+TN)` | `null` — `reason: no_negative_expectations` |
| accuracy (informativo) | `(TP+TN)/labeled` | `null` — `reason: no_labeled_pairs` |

Regras de honestidade: métricas `null` nunca viram `0`; regra com `errors > 0` carrega flag `degraded: true` e o relatório lista cada erro; métricas valem **apenas** para o dataset declarado (texto fixo de limitação no relatório).

### 4.3 Baseline e regressão

**Baseline JSON** (gerada por `ruleforge baseline create`): registra `created_at` (RFC 3339 via `Clock`), `tool_version`, `engine_version` e `dataset_hash` (BLAKE3 dos bytes do dataset, incluindo expectativas). Para cada regra, guarda `rule_ref`, `rule_hash` (BLAKE3 dos bytes originais do arquivo), outcome por `event_id`, matriz e métricas.

**Comparação** (`baseline check` / `test --baseline`): exige `dataset_hash` idêntico e pelo menos uma `rule_ref` em comum. O `rule_hash` pode mudar; ele registra qual versão foi usada na baseline. A comparação percorre apenas as regras em comum e classifica os deltas por evento:

| Delta baseline → atual | Expectativa atual | Classificação |
|---|---|---|
| match → no_match | `match` | `detection_lost` (novo FN) |
| match → no_match | `no_match` | `noise_removed` |
| no_match → match | `match` | `detection_recovered` |
| no_match → match | `no_match` | `noise_added` (novo FP) |
| — → evaluation_error | qualquer | `evaluation_degraded` |
| evaluation_error → — | qualquer | `evaluation_recovered` |

O relatório apresenta os deltas por evento e por métrica; os gates configuráveis decidem o código de saída. O adapter atual reserva os tipos de erro por evento, pois o RSigma pinado não os emite.

**Gates (padrões do projeto, configuráveis em `ruleforge.json`; não são universais):**

```json
{
  "gates": {
    "fail_on_new_fn": true,
    "fail_on_evaluation_error": true,
    "warn_on_new_fp": true,
    "max_recall_drop_pct": null
  }
}
```

### 4.4 Relatórios (contratos versionados)

- **JSON** (`reports/report.json`): `schema_version`, versões da ferramenta e do motor, horário, hash BLAKE3 e contagem do dataset; por regra: matriz, métricas (sem `value` e com `reason` quando indisponíveis), motivos de exclusão, deltas de regressão e resultados dos gates quando há comparação. Os diagnósticos de entrada aparecem em `dataset_errors` e `rule_diagnostics`. Estável byte a byte para insumos e relógio fixos.
- **Markdown** (`reports/report.md`): matriz e métricas por regra, deltas por evento, resultados dos gates e diagnósticos de entrada. Inclui uma seção fixa sobre os limites da interpretação.
- **Terminal**: resumo colorido (tabela compacta por regra + veredito).

### 4.5 CLI (superfície do MVP)

```
ruleforge eval         --rules <dir|file> --dataset <file>
ruleforge test         --rules <dir|file> --dataset <file> [--baseline <file>] [--report-dir <dir>] [--config <file>]
ruleforge validate      --rules <dir|file>
ruleforge dataset check --dataset <file>
ruleforge baseline create --rules <...> --dataset <...> -o <file>
ruleforge baseline check   --rules <...> --dataset <...> --baseline <file>
ruleforge --version | --help
```

Exit codes: `0` sucesso · `1` gates reprovados · `2` insumos inválidos/dados (inclui erros de uso do clap) · `3` erro interno. `--jobs N` fica deliberadamente **de fora** do MVP (ADR-010).

## 5. Estratégia de erros

| Camada | Mecanismo | Regras |
|---|---|---|
| `ruleforge-core` | `thiserror` (`CoreError`) | erros de schema/limite/IO de dataset |
| `ruleforge-sigma` | `thiserror` (`SigmaAdapterError`) | envolve `rsigma_parser`/`rsigma_eval` sem vazar tipos do motor |
| `ruleforge-report` | `thiserror` (`ReportError`) | renderização/escrita |
| `ruleforge-cli` | `anyhow` + mapa para exit codes | único lugar com contexto ad-hoc |

Padrões obrigatórios: erros **estruturados** carregam posição (arquivo, linha do JSONL, caminho da regra) e código estável (ex.: `RF-DS-001`); falhas de insumo **não** usam `panic!`/`abort` — viram `Diagnostic` e seguem a política de falha parcial (`SCOPE.md` §9); a UI imprime diagnóstico e o exit code reflete a classe.

## 6. Memória e processamento em lotes

- **Streaming**: `BufReader` consome linhas com limite de bytes antes do parsing. A [leitura da Fase 1](docs/dataset-v1.md#leitura-e-determinismo) limita arquivo, linha e quantidade de registros, e calcula BLAKE3 enquanto consome os bytes. `scan_dataset` entrega eventos e diagnósticos incrementalmente; `load_dataset` os coleta em memória.
- **Profundidade**: `serde_json` limita recursão de `Value` a 128 níveis por padrão (proteção gratuita contra nesting malicioso; documentada como barreira, ADR-014).
- **Lotes**: avaliação por bloco (`batch_size` default 10.000 eventos × todas as regras carregadas) para emitir progresso (`tracing`) e manter picos de memória previsíveis; um `EvaluationOutcome` por par é acumulado e agregado no fim (ordenação estável antes da renderização).
- **YAML de regras**: checagem de tamanho antes de ler; o parse delegado ao `rsigma-parser` (que usa `yaml_serde` 0.10 internamente) — limites do YAML são do motor; os nossos limites de arquivo valem antes.
- **Regex**: tempo linear presumido do `regex` crate usado pelo motor (verificação de segurança em `THREAT_MODEL.md` §4) — sem catastrophic backtracking clássico; mesmo assim, regras com `|re` têm contagem separada no relatório (sinal de custo).

## 7. Concorrência

**MVP: single-threaded** (ADR-010). Racional: correção e determinismo primeiro; `rsigma-eval::Engine` é usada por referência e a garantia `Send+Sync` **não está confirmada** na documentação da versão pinada — o adapter deve **verificar** no primeiro dia da Fase 3 (teste de compilação `fn assert_send_sync<T: Send + Sync>()`) e registrar o resultado em ADR. Plano Fase 9: se `Send+Sync` confirmado, `rayon` sobre eventos com `Engine` compartilhada; senão, uma `Engine` por worker (recompilação por worker, custo aceitável medido com Criterion). **Sem Tokio** (sem I/O assíncrona no MVP; ADR-011). Sem timeouts internos de execução no MVP (operações são síncronas e limitadas por tamanho de entrada; timeouts revisitados apenas se a Fase 9 medir necessidade).

## 8. Persistência

MVP: **somente arquivos** — relatórios em `--report-dir` e baselines em `baselines/*.json` (versionadas em Git). Sem banco (ADR-007): memória + arquivos bastam para os volumes declarados; rusqlite/sqlx ficam para pós-MVP **somente** com justificativa medida (Fase 9).

## 9. Pontos de extensão

1. **`SigmaEngine` (trait no `ruleforge-sigma`)** — hoje implementado por `RsigmaEngine` (biblioteca). Extensões futuras: `ExternalRsigmaCli` (binário `rsigma` via subprocess, p/ pipelines/backtest avançado) ou motor alternativo — sem tocar em `core/report/cli`.
2. **`Renderer` (trait no `ruleforge-report`)** — JSON/MD/terminal; futura renderização HTML/dash.
3. **`Clock` (trait no `ruleforge-core`)** — relógio do sistema vs. fixo (testes golden).
4. **Schema de dataset versionado** (`schema_version`) — migrações aditivas (ex.: `technique` como lista em v2).
5. **Gates plugáveis via config** — novos critérios de gate sem mudança de código (lista declarativa).

## 10. Dependências externas (runtime)

| Crate | Versão pinada | Papel |
|---|---|---|
| `rsigma-parser` | =0.28.0 | parse/validação Sigma (AST tipado) |
| `rsigma-eval` | =0.28.0 | avaliação de regras contra eventos |
| `serde`, `serde_json` | 1.x | domínio + JSONL + relatórios |
| `clap` | 4.6 (derive) | CLI |
| `walkdir` | 2.5 | descoberta recursiva |
| `blake3` | 1.8 | hashes de insumos/baselines |
| `thiserror` | 2.x | erros de bibliotecas |
| `anyhow` | 1.x | erros da CLI |
| `tracing`, `tracing-subscriber` | 0.1 / 0.3 | logs |
| dev: `proptest` 1.12, `tempfile` 3.27, `criterion` 0.8 | — | testes/benches |

Justificativa individual, alternativas e rejeições (Tokio, rayon no MVP, serde_yaml, banco, HTTP): `DECISIONS.md` ADR-005…014 e `RUST_STACK_GUIDE.md`. **Sem dependência YAML própria no MVP** — regras são lidas via `rsigma-parser` (que usa `yaml_serde` internamente); datasets e config são JSON.

## 11. Invariantes arquiteturais (verificáveis em revisão)

1. `ruleforge-core` compila sem conhecer `rsigma-*`, `clap` ou `tracing-subscriber`.
2. Nenhum tipo do motor (`rsigma_*`) aparece fora de `ruleforge-sigma`.
3. Nenhuma regra de negócio (métrica/gate/regressão) em `ruleforge-cli` além de orquestração.
4. Relatório JSON de duas execuções (mesmos insumos, relógio fixo) é idêntico byte a byte.
5. Toda métrica exibida tem denominador visível ou `reason` de indisponibilidade.
6. Toda exclusão de evento da matriz tem motivo registrado no relatório.
