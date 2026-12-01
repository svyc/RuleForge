# RuleForge

> **Detect regressões de detecção antes do deploy.** O RuleForge valida regras Sigma, avalia-as contra datasets rotulados e mede o impacto de uma mudança com **evidência reproduzível por evento** — não com "achismo".

Uma regra ajustada para reduzir falsos positivos pode, silenciosamente, deixar de detectar comportamentos maliciosos conhecidos. O RuleForge torna esse trade-off explícito: matriz de confusão por regra, comparação A/B entre versões com **delta por evento** e gates de regressão configuráveis.

## Destaques

- **Ground truth por par `(rule_id, event_id)`** — cada evento carrega `applicable` + `expected` por regra, com a classificação global (`benign`/`malicious`/`unknown`) semanticamente independente.
- **Matriz de confusão honesta** — TP/FP/TN/FN por regra, com denominadores explícitos, métricas *null-aware* (`null` + `reason` quando o denominador é zero) e identidade de contagem `TP+FP+TN+FN+errors+excluded = total`.
- **Regressão por evento** — compara duas versões da mesma regra e classifica cada delta (`detection_lost`, `noise_removed`, `detection_recovered`, `noise_added`), em vez de resumir a uma contagem.
- **Gates configuráveis** — `fail_on_new_fn`, `fail_on_evaluation_error`, `warn_on_new_fp`, `max_recall_drop_pct`, com exit code `1` e motivo visível no relatório.
- **Reprodutibilidade** — relatório JSON estável byte a byte (relógio injetável), hashes blake3 dos insumos e da versão do motor em cada artefato.

## Como funciona

O RuleForge **não** é um parser nem um motor de detecção. O motor é o [RSigma](https://github.com/timescale/rsigma) (`rsigma-parser`/`rsigma-eval` `=0.28.0`, MIT), consumido como biblioteca e isolado atrás de um adapter. O RuleForge é a **camada de QA** em volta dele.

```
ruleforge-cli → ruleforge-sigma (adapter RSigma) → ruleforge-core (domínio/métricas/regressão)
                                                      ↑
                              ruleforge-report (JSON / Markdown / terminal)
```

## Instalação

Requer Rust **1.97.1** (o `rust-toolchain.toml` seleciona a toolchain):

```sh
cargo build --release
```

O binário fica em `target/release/ruleforge`.

## Uso rápido

```sh
# 1. Valida as regras e o dataset.
ruleforge validate --rules rules/
ruleforge dataset check --dataset datasets/events.jsonl

# 2. Cria uma baseline da versão atual da regra.
ruleforge baseline create \
    --rules rules/whoami.yml \
    --dataset datasets/events.jsonl \
    -o baseline.json

# 3. Testa a versão modificada contra a baseline.
ruleforge test \
    --rules rules/whoami.yml \
    --dataset datasets/events.jsonl \
    --baseline baseline.json
```

Se a regra nova perdeu uma detecção conhecida, o `test` reprova com a evidência:

```text
Suspicious Whoami Execution (49e1f2c3-8a9b-4c1d-9e2f-0123456789ab)
  TP=4 FP=1 TN=3 FN=1 errors=0 excluded=1
  precision=0.8 recall=0.8 f1=0.8 fpr=0.25 accuracy=0.7778

  regression vs baseline:
    detection_lost     evt-004 (expected match)
    noise_removed      evt-007 (expected no_match)
    metrics_delta      precision +0.0857  recall -0.2000

  gates:
    fail_on_new_fn           FAIL
    fail_on_evaluation_error ok
    warn_on_new_fp           ok
    max_recall_drop_pct      ok

error: quality gates failed    # exit code 1
```

O relatório **não** declara a regra nova "melhor": ele apresenta as duas direções do trade-off (perdeu `evt-004`, removeu o FP de `evt-007`), e o gate decide o exit code.

## Comandos

| Comando | O que faz |
|---|---|
| `ruleforge validate --rules <dir\|file>` | Valida regras Sigma (duplicatas de `id`, placeholders, correlações). |
| `ruleforge dataset check --dataset <file>` | Valida um dataset JSONL (schema, unicidade de `event_id`). |
| `ruleforge test --rules <dir\|file> --dataset <file> [--baseline <file>] [--report-dir <dir>] [--config <file>]` | Avalia e reporta matriz + métricas; com `--baseline`, adiciona regressão. |
| `ruleforge baseline create --rules <dir\|file> --dataset <file> -o <file>` | Congela outcomes + hashes em uma baseline. |
| `ruleforge baseline check --rules <dir\|file> --dataset <file> --baseline <file>` | Compara contra uma baseline (regressão + gates). |

`ruleforge test` grava `report.json` e `report.md` em `--report-dir` e imprime o resumo no terminal. Exit codes: `0` sucesso · `1` gates reprovados · `2` insumos inválidos · `3` erro interno.

## Configuração

A configuração opcional `ruleforge.json` ajusta limites e gates (os defaults são a opinião do projeto — FN é mais caro que FP):

```json
{
  "limits": {
    "max_rule_file_bytes": 1048576,
    "max_event_line_bytes": 1048576,
    "max_events_per_dataset": 1000000,
    "max_rules": 100000
  },
  "gates": {
    "fail_on_new_fn": true,
    "fail_on_evaluation_error": true,
    "warn_on_new_fp": true,
    "max_recall_drop_pct": null
  }
}
```

`max_recall_drop_pct` reprova quando a queda de recall (em pontos percentuais) excede o valor.

## Por que não usar só o RSigma?

O RSigma já traz `rule lint`, `rule backtest` (expectativas de **contagem** por regra), `rule test`, `rule tune` e `rule scorecard`. O RuleForge é **complementar** e cobre o que a `v0.28.0` não oferece: ground truth por par `(rule_id, event_id)` em dataset externo, matriz de confusão com TN/FPR/F1 e métricas *null-aware*, comparação A/B com delta **por evento** e rastreabilidade por hashes.

## Documentação

| Documento | Conteúdo |
|---|---|
| [SCOPE.md](SCOPE.md) | Escopo fechado do MVP e critérios de aceite |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, contratos e fluxo de dados |
| [docs/dataset-v1.md](docs/dataset-v1.md) | Contrato do dataset JSONL v1 |
| [docs/rsigma-contract.md](docs/rsigma-contract.md) | Contrato real do adapter RSigma (0.28.0) |
| [docs/examples/](docs/examples/EXECUTION_EXAMPLE.md) | Cenário canônico ponta a ponta |

## Limitações

- As métricas valem **apenas** para o dataset declarado, no motor `rsigma 0.28.0` — não constituem garantia de eficácia em produção (o texto de limitação é fixo em todo relatório).
- Regras de **correlação** e **filtros** são parseadas mas não avaliadas no MVP (`correlation_not_evaluated`/`filter_not_evaluated`); placeholders são rejeitados (`RF-RU-003`).
- Remover uma regra inteira não é detectado como regressão (a comparação cobre regras presentes nas duas versões).
- Sem banco de dados, HTTP, Tokio ou paralelismo no MVP.

## Licença

Licença pendente de decisão do mantenedor (ver `LICENSE`).
