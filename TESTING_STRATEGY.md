# TESTING_STRATEGY.md — RuleForge

**Versão 1.1 — 2026-11-30** (v1.1: correção de datas — ADR-023). Regra geral: funcionalidade sem teste na mesma fase não é concluída (ver `AGENTS.md`). Comandos de porta: `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

---

## 1. Pirâmide e distribuição

| Nível | Onde | Escopo |
|---|---|---|
| Unitários | junto ao módulo (`#[cfg(test)]`) | funções puras: métricas, deltas, schema |
| Integração | `crates/*/tests/*.rs` | loader com arquivos reais (`tempfile`), adapter do motor, renderers |
| CLI ponta a ponta | `crates/ruleforge-cli/tests/cli.rs` via `env!("CARGO_BIN_EXE_ruleforge")` | comandos, exit codes, arquivos de saída |
| Golden/snapshot | `crates/ruleforge-report/tests/golden.rs` | contratos JSON/MD byte-a-byte (relógio fixo) |
| Propriedades | `crates/ruleforge-core/tests/proptest_*.rs` | invariantes com entrada aleatória |
| Benchmarks | `benches/` (Criterion, Fase 9) | throughput de load/avaliação — **medições de engenharia, nunca claims de superioridade** |

Fixtures reais de referência: `docs/examples/` (cenário didático completo — o mesmo usado nos critérios de aceite do `SCOPE.md`).

## 2. Testes de parsing e datasets (Fase 1)

Casos obrigatórios (cada um com resultado esperado exato):

1. Linha JSONL válida (evento didático `evt-001`) → `DatasetEvent` com campos corretos.
2. JSON inválido na linha 7 de um arquivo de 10 → `RF-DS-001` com `path`, `line: 7`, `raw_excerpt`.
3. `event_id` duplicado (duas linhas `evt-003`) → `RF-DS-002` citando as duas posições.
4. Campo desconhecido (`"foo": 1`) → rejeitado (`deny_unknown_fields`) → `RF-DS-003`.
5. `schema_version: 2` → `RF-DS-004` (versão não suportada; mensagem cita versão atual).
6. `classification: "unknown"` + sem `expectations` → carrega OK; contabilizado como excluído nas métricas (não erro).
7. `expectations[].rule_ref` vazio → `RF-DS-005`.
8. Linha acima do limite de bytes → `RF-DS-006` (limite configurável; teste usa limite pequeno injetado).
9. Arquivo de dataset acima do tamanho máximo → rejeitado **antes** de ler (verifica `fs::metadata`, não o conteúdo).
10. Dataset vazio (0 eventos) → erro explícito `RF-DS-007` (não relatório vazio silencioso).

Propriedades (proptest, ≥200 casos):

- **P-DS-01 roundtrip**: `DatasetEvent → serde_json::to_string → parse → ==` original (campo a campo).
- **P-DS-02**: qualquer linha gerada inválida produz `Diagnostic` com `line ≥ 1` e `code` prefixado `RF-DS-`.
- **P-DS-03**: `event_id` gerado único ⇒ zero diagnósticos de duplicidade.

## 3. Testes de ingestão de regras (Fase 2)

Fixtures nominais (tabela executável):

| Fixture | Esperado |
|---|---|
| `rule_ok.yml` (especificação 2.1.0: title/id/logsource/detection/condition/level/tags) | 0 erros; `rule_hash` blake3 estável |
| `rule_no_title.yml` | `RF-RU-010` |
| `rule_dup_id_1.yml` + `rule_dup_id_2.yml` (mesmo `id`) | `RF-RU-001` citando **ambos** os caminhos |
| `rule_correlation.yml` | carrega; diagnóstico `correlation_not_evaluated`; excluída da avaliação |
| `rule_placeholder.yml` (valor `%dns_server%`) | `RF-RU-003`; excluída da avaliação |
| `rule_bad_condition.yml` (condition cita seleção inexistente) | erro do motor mapeado para `RF-RU-02x` com mensagem original anexada |
| `rule_oversized.yml` (> limite) | rejeitada antes do parse, `RF-RU-005` |
| YAML sintaticamente inválido | erro mapeado (nunca panic) com caminho |
| multi-documento (3 docs YAML com `action: global`) | carrega como coleção (comportamento do motor documentado no teste) |

## 4. Testes de semântica Sigma (Fase 3) — suíte de modificadores

**Objetivo**: provar, caso a caso, que a semântica que usamos é a da especificação — e explicitar o que não testamos.

**Grupo A (núcleo, obrigatório na Fase 3)** — para cada caso: regra YAML + evento + `expected: match|no_match`:

| Recurso | Caso positivo | Caso negativo |
|---|---|---|
| igualdade exata | `Image: 'C:\\...\\whoami.exe'` idêntico | valor diferente |
| `|contains` | `CommandLine|contains: 'whoami'` em `cmd /c whoami` | `Get-Process` |
| `|startswith` / `|endswith` | prefixo/sufixo exatos | fora |
| wildcards `*`/`?` | `CommandLine: '*whoami*'` | sem o padrão |
| lista de valores (OR) | `Image: [a.exe, b.exe]` com `b.exe` | `c.exe` |
| `|all` (lista AND) | dois valores presentes | um só |
| `|exists` | campo presente com valor não-nulo | campo ausente |
| `keywords` (busca livre) | termo no payload | ausente |
| `condition` and/or/not/`1 of selection*`/`all of them` | combinações canônicas | — |
| null como valor (campo existe e é null) | spec: casa com null | valor não-null |

**Grupo B (exóticos — marcados e executados, com cobertura documentada)**: `|re` (regex), `|base64`, `|base64offset`, `|windash`, `|cidr`, `|cased`, `|fieldref`, comparadores numéricos (`|lt/gt/lte/gte`). Cada caso documenta o comportamento **observado**; divergência vs. especificação ⇒ issue no motor + teste `#[ignore = "divergência registrada — ver issue"]` (nunca apagado silenciosamente).

**Grupo C (fora do MVP, explícito)**: correlação (stateful), placeholders, pipelines de campo — diagonal "não suportado no MVP" com diagnóstico. A lista de suporte/não-suporte é golden file consumido pelo relatório (AC-MVP-10).

## 5. Testes de métricas (Fase 4) — com verificação aritmética manual

**Caso didático canônico** (dataset `docs/examples/datasets/process_creation_demo.jsonl`, regra `whoami_v1/v2`, motor `rsigma-eval` 0.28.0):

- 10 eventos: 5 maliciosos in-scope (expectativa `match`), 4 eventos com expectativa `no_match` (3 benignos + 1 com `classification: "unknown"` — evt-010), 1 malicioso de **outra técnica** (`T1562.001`, expectativa `applicable: false`, `expected: unknown` → excluído).
- **v1** (`CommandLine|contains: 'whoami'`): matches em evt-001…005 (TP=5) e evt-007/008 (FP=2); no-match em evt-009/010 (TN=2); FN=0; excluído: evt-006.
  - Cálculo manual conferido: `precision = 5/(5+2) = 0.7143`; `recall = 5/(5+0) = 1.0000`; `f1 = 2TP/(2TP+FP+FN) = 10/12 = 0.8333`; `fpr = 2/(2+2) = 0.5000`; `accuracy = (5+2)/9 = 0.7778`.
- **v2** (v1 + `filter: CommandLine|contains: '/all'` ⇒ `condition: selection and not filter`): perde evt-004 (`whoami /all`) ⇒ TP=4, FN=1; remove evt-007 (`healthcheck.cmd … whoami /all`) ⇒ FP=1; evt-008 continua match ⇒ FP=1; evt-009/010 TN; TN=3.
  - `precision = 4/(4+1) = 0.8000`; `recall = 4/(4+1) = 0.8000`; `f1 = 8/10 = 0.8000`; `fpr = 1/(1+3) = 0.2500`; `accuracy = (4+3)/9 = 0.7778`.
- **Testes derivados (asserts literais)**: os valores acima como constantes no teste (ninguém recalcula de cabeça no CI); o teste falha se a conta ou o motor divergirem.

Casos de métrica indisponível (asserts obrigatórios):

| Cenário | Assert |
|---|---|
| Regra sem nenhum match observado (TP+FP=0) | `precision == null`, `reason == "no_predictions"` |
| Regra sem expectativas positivas (TP+FN=0) | `recall == null`, `reason == "no_positive_expectations"` |
| Regra sem expectativas negativas (FP+TN=0) | `fpr == null`, `reason == "no_negative_expectations"` |
| Regra sem pares participes | todas as métricas `null` com `reason` |
| Regra com `evaluation_error` em ≥1 par | `degraded == true` + contagem de erros no relatório |

Invariante de identidade (proptest **P-MT-01**): para toda regra: `TP+FP+TN+FN+errors+excluded == total_events` (gerador constrói outcomes aleatórios consistentes). **P-MT-02**: métricas quando presentes ∈ [0,1].

Anti-mistura de conceitos (testes negativos):

- Evento `classification: malicious` **sem expectativa** para a regra ⇒ **não** altera nenhuma célula (só `excluded/no_expectation`).
- Evento `classification: malicious` com `applicable: false` ⇒ idem (motivo `not_applicable`).
- Evento `classification: benign` sem expectativa ⇒ idem.
- **Nenhum** código pode derivar expectativa a partir de `classification` (a única conversão permitida é feita por humanos editando o dataset; inexistente em código — guardado por teste de revisão + revisão de PR).

## 6. Testes de regressão (Fase 5)

1. **Caso didático v1→v2**: `detection_lost = [evt-004]`, `noise_removed = [evt-007]`, deltas de métrica como na §5; gate `fail_on_new_fn` ⇒ exit 1 com motivo citando evt-004.
2. **Regra nova melhor em tudo** (TP mantém, FP cai): `detection_recovered/noise_removed`, exit 0 — e o relatório **não** contém a frase "melhor" (assert de conteúdo negativo: frases proibidas).
3. **Baseline desatualizada**: `dataset_hash` divergente ⇒ erro explícito sugerindo `baseline create` (não compara silenciosamente).
4. **Erro de avaliação surgido** (fixture com placeholder introduzida na v2): `evaluation_degraded` ⇒ gate `fail_on_evaluation_error` reprova.
5. **Anti-regressão silenciosa** (o teste que dá nome ao produto): mudança que melhora FP mas perde TP conhecido — o relatório precisa listar as duas direções (assert de presença de ambos os blocos).
6. Determinismo: duas execuções com `Clock` fixo ⇒ `report.json` idêntico byte a byte (hash comparado).

### Análise de falsos positivos

- Domínio: deduplicar campos e valores no mesmo evento, usar expectativas por regra, manter FPs sem evidência e listar uma perda de detecção mesmo com delta líquido de TP zero.
- CLI release: analisar a v1 e re-executar a v2 do cenário canônico. Conferir `ΔTP = −1`, `ΔFP = −1`, `evt-004` perdido, `evt-007` removido e valores omitidos no JSON padrão. O gate de `test --baseline` continua retornando `1`.
- Entrada inválida ou conjunto não avaliável: retornar `2` sem relatório de impacto. Zero expectativas conhecidas deve produzir `coverage: "no_expectations"`.
- Compatibilidade externa: `bash scripts/check-sigmahq.sh` compara, por evento e por matriz, três regras SigmaHQ em uma revisão fixa. O teste usa oito eventos sintéticos com expectativas independentes; não é uma estimativa de eficácia em produção.

## 7. Testes de limites e entradas inválidas (série "abuso")

- Arquivo de regra de 2 MiB (limite 1 MiB) → rejeição pré-leitura.
- Linha JSONL de 2 MiB → `RF-DS-006` com posição.
- Dataset com 11 eventos sob limite 10 → rejeição por contagem.
- YAML com alias-bomb (referências `&a/*a` aninhadas) → comportamento **do motor registrado** no teste (limite de profundidade do `yaml_serde`/parser do RSigma) — o teste documenta o observado; se o motor explodir memória, vira issue + limite de arquivo ainda menor documentado.
- JSON de evento com nesting > 128 níveis → erro do `serde_json` mapeado a `RF-DS-008` (comportamento do recursion-limit padrão verificado aqui).
- Evento `event` não-objeto (ex.: `5`) → `RF-DS-009`.
- 10⁶ eventos sintéticos (gerados em teste com `tempfile`) → tempo de carga mensurado no CI como smoke (< limite declarado, ajustável), sem OOM.

## 8. Testes de determinismo e reprodutibilidade

- Ordenação estável: outcomes ordenados por `(rule_ref, event_id)` antes de qualquer renderização; teste com dataset embaralhado (mesmos eventos, ordem distinta) ⇒ `report.json` idêntico.
- `Clock` fixo injetado em todos os goldens (data canônica dos fixtures: `2026-11-30` — a mesma data dos exemplos de `docs/examples/`, que usam `2026-11-30T10:00:00Z`; data real, no passado).
- Hashes blake3: mesmos bytes ⇒ mesmo `dataset_hash`/`rule_hash` (e mudança de 1 byte ⇒ hash distinto).
- Sem `HashMap` em caminho que afete saída (usar `BTreeMap`/ordenação) — garantido por golden diff.

## 9. Testes de relatório (goldens)

- `report.json` do cenário didático v1 e v2 — arquivos de referência commitados; qualquer mudança de contrato exige bump de `schema_version` + revisão de ADR-013.
- `report.md`: presença obrigatória das seções: matriz por regra, métricas com `null/reason`, excluídos com motivo, erros, deltas, gates, **limitação de interpretação** (assert de presença textual).
- Terminal: teste de snapshot do resumo (sem cores em CI — `NO_COLOR`).

## 10. Benchmarks (Criterion, Fase 9)

- `bench_dataset_load`: eventos/s em datasets sintéticos (10³/10⁵/10⁶).
- `bench_eval`: eventos/s com 10/100/1.000 regras (motor RSigma).
- Regra de uso: números alimentam decisões internas (ex.: habilitar rayon); **nunca** publicados como prova de superioridade (proibição do levantamento; `SCOPE.md` §6).

## 11. Exemplos didáticos oficiais (dados de teste, não evidência real)

Os eventos do levantamento (notepad benigno / powershell whoami) e os de `docs/examples/` são **didáticos/sintéticos** (`labels.origin: "synthetic"`); não representam atividade maliciosa real. Essa marcação é obrigatória em todo fixture commitado (testes recusam `origin` ausente a partir da Fase 4 — aviso `RF-DS-011`).

## 12. Matriz de rastreabilidade (funcionalidade → teste)

| Critério de aceite (`SCOPE.md` §8) | Testes que o cobrem |
|---|---|
| AC-MVP-1 | §5 caso didático (asserts literais) + golden `report.json` |
| AC-MVP-2 | §5 anti-mistura (3 fixtures) |
| AC-MVP-3 | §5 métricas null-aware (4 asserts) |
| AC-MVP-4 | §3 placeholder/correlação + §6.4 |
| AC-MVP-5 | §2 casos 2/8/9 + §7 |
| AC-MVP-6 | §6.1 |
| AC-MVP-7 | §6.6 + §8 |
| AC-MVP-8 | CI (porta de entrada de todo PR) |
| AC-MVP-9 | §7 série "abuso" |
| AC-MVP-10 | §4 Grupo C golden de suporte |
