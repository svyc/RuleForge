# RuleForge

> **Detection Quality Assurance** para regras Sigma — ground truth por par `(rule_id, event_id)`, matriz de confusão honesta e teste de regressão com baselines reproduzíveis.

O RuleForge é uma CLI (Rust) que valida regras Sigma, avalia-as contra datasets JSONL rotulados e mede o impacto de uma mudança de regra **antes** do deploy. Ele não é um parser nem um motor de detecção: o motor é o [RSigma](https://github.com/timescale/rsigma) (`rsigma-parser`/`rsigma-eval` `=0.28.0`, MIT), consumido como biblioteca e isolado atrás de um adapter.

## O que ele resolve

O problema central do MVP:

> Uma regra modificada para reduzir falsos positivos passou a deixar de detectar comportamentos maliciosos conhecidos — e ninguém conseguiu demonstrar isso com evidências antes do deploy.

O RuleForge responde com **evidências reproduzíveis**: matriz de confusão por regra (com denominadores explícitos e métricas null-aware), comparação A/B entre duas versões da mesma regra com **delta por evento**, gates de regressão configuráveis e rastreabilidade por hashes (blake3) dos insumos e da versão do motor.

## Instalação

Requer Rust **1.97.1** (o `rust-toolchain.toml` seleciona a toolchain). Compile o binário:

```sh
cargo build --release
```

O binário fica em `target/release/ruleforge`.

## Comandos

```sh
# Valida as regras (duplicatas de id, placeholders, correlações).
ruleforge validate --rules <dir|file>

# Valida um dataset JSONL (schema, unicidade de event_id).
ruleforge dataset check --dataset <file>

# Avalia e reporta matriz de confusão + métricas por regra.
ruleforge test --rules <dir|file> --dataset <file> [--baseline <file>] [--report-dir <dir>] [--config <file>]

# Cria uma baseline (congela outcomes + hashes).
ruleforge baseline create --rules <dir|file> --dataset <file> -o <file>

# Compara contra uma baseline (regressão + gates).
ruleforge baseline check --rules <dir|file> --dataset <file> --baseline <file>
```

`ruleforge test` grava `report.json` (estável byte a byte com relógio fixo) e `report.md` em `--report-dir`, e imprime um resumo no terminal. Exit codes: `0` sucesso · `1` gates reprovados · `2` insumos inválidos · `3` erro interno.

## Exemplo

Com o cenário canônico em [`docs/examples/`](docs/examples/EXECUTION_EXAMPLE.md), a regra v1 detecta `whoami` em qualquer linha de comando; a v2 adiciona um filtro `not '/all'` para reduzir falsos positivos:

```sh
$ ruleforge baseline create \
    --rules docs/examples/rules/whoami_v1.yml \
    --dataset docs/examples/datasets/process_creation_demo.jsonl \
    -o baseline.json

$ ruleforge test \
    --rules docs/examples/rules/whoami_v2.yml \
    --dataset docs/examples/datasets/process_creation_demo.jsonl \
    --baseline baseline.json
```

O teste reporta o trade-off: a v2 **removeu** o falso positivo de `evt-007` (`noise_removed`) mas **perdeu** a detecção de `evt-004` (`detection_lost`), e o gate `fail_on_new_fn` reprova (exit 1). O relatório **não** declara a v2 "melhor" — ele apresenta as duas direções do delta.

## Configuração

A configuração opcional `ruleforge.json` ajusta limites e gates (defaults como opinião do projeto):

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

## Documentação

| Arquivo | Conteúdo |
|---|---|
| [SCOPE.md](SCOPE.md) | Escopo fechado do MVP e critérios de aceite |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Limites entre crates e contratos |
| [docs/dataset-v1.md](docs/dataset-v1.md) | Contrato do dataset JSONL v1 |
| [docs/rsigma-contract.md](docs/rsigma-contract.md) | Contrato real do adapter RSigma |
| [docs/examples/](docs/examples/EXECUTION_EXAMPLE.md) | Cenário canônico ponta a ponta |

## Limitações

- As métricas valem **apenas** para o dataset declarado, no motor `rsigma 0.28.0` — não constituem garantia de eficácia em produção.
- Regras de **correlação** e **filtros** são parseadas mas não avaliadas no MVP (diagnóstico `correlation_not_evaluated`/`filter_not_evaluated`); placeholders são rejeitados (`RF-RU-003`).
- Sem banco de dados, HTTP, Tokio ou paralelismo no MVP.

## Licença

Licença pendente de decisão do mantenedor (ver `LICENSE`).
