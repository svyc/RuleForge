# Relatório RuleForge

- Motor: rsigma 0.28.0
- Dataset: docs/examples/datasets/process_creation_demo.jsonl (10 eventos)

## Suspicious Whoami Execution (49e1f2c3-8a9b-4c1d-9e2f-0123456789ab)

| TP | FP | TN | FN | erros | excluídos |
|---|---|---|---|---|---|
| 4 | 1 | 3 | 1 | 0 | 1 |

| métrica | valor |
|---|---|
| precision | 0.8 |
| recall | 0.8 |
| f1 | 0.8 |
| fpr | 0.25 |
| accuracy | 0.7777777777777778 |

### Deltas vs baseline

| evento | antes | depois | classificação |
|---|---|---|---|
| evt-004 | match | no_match | detection_lost |
| evt-007 | match | no_match | noise_removed |

### Gates de regressão

| Gate | Resultado |
|---|---|
| fail_on_new_fn | FAIL |
| fail_on_evaluation_error | ok |
| warn_on_new_fp | ok |
| max_recall_drop_pct | ok |

## Limitação de interpretação

As métricas refletem o comportamento das regras sobre o dataset declarado, em um motor e versão específicos; não constituem garantia de eficácia em produção.
