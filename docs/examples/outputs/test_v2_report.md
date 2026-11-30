# RuleForge — Relatório de teste e regressão (didático)

Run: `ruleforge test --rules whoami_v2.yml --dataset process_creation_demo.jsonl --baseline baseline_v1.json`
Gerado em 2026-11-30T10:00:00Z · tool 0.1.0 · engine rsigma 0.28.0 · dataset_hash `e54842820357afb9…` · rule_hash(v2) `635de7006ce0b854…`

## Regra: Suspicious Whoami Execution (`49e1f2c3-8a9b-4c1d-9e2f-0123456789ab`)

| TP | FP | TN | FN | Excluídos | Erros de avaliação |
|---|---|---|---|---|---|
| 4 | 1 | 3 | 1 | 1 (motivo: `not_applicable`/`expected_unknown`) | 0 |

Métricas: precision=0.8 · recall=0.8 · F1=0.8 · FPR=0.25 · accuracy=0.7778 (informativo).

Baseline (v1): TP=5 FP=2 TN=2 FN=0 · precision=0.7143 · recall=1.0 · F1=0.8333 · FPR=0.5.

## Deltas por evento (v1 → v2)

| Evento | v1 | v2 | Esperado | Classificação | Delta |
|---|---|---|---|---|---|
| evt-004 | match | no_match | match | malicious | `detection_lost` |
| evt-007 | match | no_match | no_match | benign | `noise_removed` |

## Veredito dos gates

- `fail_on_new_fn`: **REPROVADO** — 1 novo FN (evt-004, esperado `match`).
- `fail_on_evaluation_error`: ok — 0 erros de avaliação.
- `warn_on_new_fp`: ok — 0 novos FPs (1 FP removido).

**Exit code: 1 (gates reprovados).**

## Interpretação

Houve redução de ruído (FP 2→1) e perda de capacidade de detecção em um cenário conhecido (evt-004: `whoami /all`). O ajuste da v2 (`filter_verbose_output: '/all'`) é grosseiro demais: elimina o falso positivo do script de monitoração (evt-007) **e** a detecção de uso ofensivo com o mesmo flag. Este relatório **não** declara qual versão é "melhor": o custo de um FN em SOC costuma superar o de um FP; a decisão é humana, com esta evidência.

## Limitações

Metricas refletem o comportamento das regras sobre o dataset testado, no motor rsigma 0.28.0; nao constituem garantia de eficacia em producao. Métricas valem apenas para este dataset (10 eventos sintéticos) e motor declarados; `accuracy` idêntica (0.7778) entre v1 e v2 exemplifica por que ela é enganosa isoladamente.
