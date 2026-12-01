# Teste de regressão: duas versões de uma regra Sigma

Este cenário mostra como validar insumos, registrar uma baseline e avaliar o efeito de uma mudança de regra. Os dez eventos são sintéticos (`labels.origin: "synthetic"`).

## Insumos

- [`rules/whoami_v1.yml`](rules/whoami_v1.yml): regra original. Dispara quando `CommandLine` contém `whoami`.
- [`rules/whoami_v2.yml`](rules/whoami_v2.yml): regra candidata. Acrescenta uma condição que exclui as linhas com `/all` para reduzir alertas indevidos.
- [`datasets/process_creation_demo.jsonl`](datasets/process_creation_demo.jsonl): eventos e expectativas por regra, no [formato JSONL v1](../dataset-v1.md).

As duas versões têm o mesmo `id` Sigma. Passe cada uma separadamente em `--rules`.

| Evento | Contexto no dataset | Expectativa para a regra |
|---|---|---|
| `evt-001` a `evt-003`, `evt-005` | Execução de `whoami` em cenário de detecção | `match` |
| `evt-004` | Execução de `whoami /all` em cenário de detecção | `match` |
| `evt-006` | Cenário malicioso de outra técnica, fora do escopo da regra | `applicable: false`; excluído |
| `evt-007` | Checagem legítima de monitoração com `whoami /all` | `no_match` |
| `evt-008` | Script legítimo de diagnóstico que menciona `whoami` | `no_match` |
| `evt-009` | Execução de `notepad.exe` | `no_match` |
| `evt-010` | Evento com classificação global `unknown` | `no_match` |

`evt-006` não conta como falso negativo: a expectativa declara que a regra não se aplica. Já `evt-010` conta como verdadeiro negativo nas duas versões, pois sua expectativa é conhecida mesmo com classificação global `unknown`.

## Executar

Compile o binário conforme o [README](../../README.md#compilar). Na raiz do repositório:

```sh
rf=./target/release/ruleforge
dataset=docs/examples/datasets/process_creation_demo.jsonl
out=reports/demo
mkdir -p "$out"

"$rf" validate --rules docs/examples/rules/whoami_v2.yml
"$rf" dataset check --dataset "$dataset"
"$rf" baseline create --rules docs/examples/rules/whoami_v1.yml \
  --dataset "$dataset" -o "$out/baseline.json"
"$rf" test --rules docs/examples/rules/whoami_v2.yml \
  --dataset "$dataset" --baseline "$out/baseline.json" --report-dir "$out"
```

O último comando grava `report.json` e `report.md` e retorna `1` porque o gate `fail_on_new_fn` reprova a perda de `evt-004`. `baseline check` usa a mesma comparação e o mesmo código de saída, com saída apenas no terminal.

### Saídas de referência

| Arquivo | Conteúdo |
|---|---|
| [`outputs/baseline_v1.json`](outputs/baseline_v1.json) | Baseline capturada sobre a v1. Pode ser passada diretamente em `--baseline`. |
| [`outputs/test_v2_report.json`](outputs/test_v2_report.json) | Relatório JSON da comparação. |
| [`outputs/test_v2_report.md`](outputs/test_v2_report.md) | Matriz, métricas, deltas e gates em Markdown. |
| [`outputs/terminal_output.txt`](outputs/terminal_output.txt) | Resumo capturado e código de saída. |

Os hashes da baseline são calculados com BLAKE3 sobre os bytes originais do arquivo de regras e do dataset. O hash do dataset já inclui as expectativas. Se qualquer byte do dataset mudar, gere outra baseline com a regra original usando o dataset atualizado. Os horários dos relatórios são os horários de execução, por isso variam entre execuções.

## Interpretar os resultados

| Resultado | v1 (baseline) | v2 (candidata) |
|---|---:|---:|
| Verdadeiros positivos | 5 | 4 |
| Falsos positivos | 2 | 1 |
| Verdadeiros negativos | 2 | 3 |
| Falsos negativos | 0 | 1 |
| Excluídos | 1 | 1 |
| Precisão `TP / (TP + FP)` | 5/7 ≈ 71,43% | 4/5 = 80% |
| Recall `TP / (TP + FN)` | 5/5 = 100% | 4/5 = 80% |
| F1 `2TP / (2TP + FP + FN)` | 10/12 ≈ 83,33% | 8/10 = 80% |
| Taxa de falsos positivos `FP / (FP + TN)` | 2/4 = 50% | 1/4 = 25% |
| Acurácia `(TP + TN) / (TP + FP + TN + FN)` | 7/9 ≈ 77,78% | 7/9 ≈ 77,78% |

- **`noise_removed` em `evt-007`:** a v2 suprimiu um alerta indevido.
- **`detection_lost` em `evt-004`:** a v2 perdeu um alerta esperado, reduzindo o recall em 20 pontos percentuais.

A acurácia fica igual porque um evento passou a ser classificado corretamente e outro deixou de ser. Os deltas por evento mostram o que a métrica agregada não revela. O gate sinaliza a perda de detecção de acordo com a política configurada; a decisão sobre a mudança cabe à equipe. Esses resultados descrevem apenas os eventos testados no RSigma 0.28.0, sem indicar eficácia em produção ou cobertura de uma técnica inteira.
