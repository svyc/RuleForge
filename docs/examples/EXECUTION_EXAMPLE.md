# EXECUTION_EXAMPLE.md — Cenário didático de uso completo do RuleForge

**Versão 1.1 — 2026-11-30** (v1.1: correção de datas e hashes — ADR-023). Este cenário demonstra o ciclo completo do MVP: validação → baseline → teste com regressão → decisão. Todos os números são pequenos, verificáveis à mão e foram conferidos por script (`scripts/gen_examples.py` — aritmética e hashes blake3 reais). Os eventos são **sintéticos e didáticos** (`labels.origin: "synthetic"`); não representam atividade maliciosa real.

Arquivos deste diretório:

| Caminho | Papel |
|---|---|
| `rules/whoami_v1.yml` | Regra original (v1) |
| `rules/whoami_v2.yml` | Regra modificada (v2 — tentativa de tuning) |
| `datasets/process_creation_demo.jsonl` | Dataset: 10 eventos com rótulos e expectativas por (regra, evento) |
| `outputs/baseline_v1.json` | Baseline capturada sobre a v1 |
| `outputs/test_v2_report.json` | Relatório JSON do teste da v2 **com regressão** vs baseline |
| `outputs/test_v2_report.md` | O mesmo, em Markdown |
| `outputs/terminal_output.txt` | Resumo no terminal (exit 1) |

---

## 1. A regra

Regra didática `id: 49e1f2c3-8a9b-4c1d-9e2f-0123456789ab` ("Suspicious Whoami Execution", `tags: attack.discovery, attack.t1033`).

**v1** — detecta qualquer linha de comando contendo `whoami`:

```yaml
detection:
    selection:
        CommandLine|contains: 'whoami'
    condition: selection
```

**v2** (mesmo `id`, `modified: 2026-11-30`) — um engenheiro decide reduzir falsos positivos adicionando um filtro para invocações "verbosas":

```yaml
detection:
    selection:
        CommandLine|contains: 'whoami'
    filter_verbose_output:
        CommandLine|contains: '/all'
    condition: selection and not filter_verbose_output
```

## 2. O dataset (10 eventos)

| Evento | CommandLine (resumo) | classification | técnica | expectativa p/ a regra |
|---|---|---|---|---|
| evt-001 | `cmd /c whoami` | malicious | T1033 | `match` (aplicável) |
| evt-002 | `powershell -NoProfile -Command whoami` | malicious | T1033 | `match` |
| evt-003 | `cmd.exe /c whoami /priv` | malicious | T1033 | `match` |
| evt-004 | `C:\...\cmd.exe /c whoami /all` | malicious | T1033 | `match` |
| evt-005 | `powershell.exe -Command whoami` | malicious | T1033 | `match` |
| evt-006 | `net stop WinDefend` | malicious | **T1562.001** | `applicable: false`, `expected: unknown` → **excluído** |
| evt-007 | `"C:\Monitoring\healthcheck.cmd" whoami /all` | benign | — | `no_match` |
| evt-008 | `powershell.exe -NoProfile -File C:\Monitoring\diag.ps1 -Cmd whoami` | benign | — | `no_match` |
| evt-009 | `notepad.exe` | benign | — | `no_match` |
| evt-010 | `powershell -NoProfile -Command Get-Process` | **unknown** | — | `no_match` |

Repare nas três construções semânticas que o schema v1 torna explícitas:

1. **evt-006 é malicioso, mas de OUTRA técnica** (T1562.001 — Impair Defenses). A regra `whoami` não o destina; `applicable: false` ⇒ **não** é falso negativo dela. Sem essa correção, qualquer ferramenta ingênua contabilizaria FN fantasma.
2. **evt-010 tem `classification: unknown`** (parcialmente rotulado) e ainda assim uma expectativa (`no_match`) — as duas noções são independentes: a classificação é contexto global; a expectativa é verdade por par (regra, evento).
3. **evt-007/008 são benignos in-scope**: são exatamente o cenário no qual a regra deve calar (`no_match`) — logo podem ser FP sem nenhuma ambiguidade.

## 3. Sessão do analista (comandos e saídas)

### 3.1 Validar insumos

```console
$ ruleforge validate --rules docs/examples/rules/whoami_v2.yml
 OK    whoami_v2.yml  1 rule(s), 0 duplicate ids, 0 placeholders, 0 correlation rules
```

```console
$ ruleforge dataset check --dataset docs/examples/datasets/process_creation_demo.jsonl
 OK    process_creation_demo.jsonl  10 events, 10 unique ids, 10 expectations, 0 errors
```

### 3.2 Capturar a baseline com a regra vigente (v1)

```console
$ ruleforge baseline create \
    --rules docs/examples/rules/whoami_v1.yml \
    --dataset docs/examples/datasets/process_creation_demo.jsonl \
    -o docs/examples/outputs/baseline_v1.json
 baseline  49e1f2c3…  TP=5 FP=2 TN=2 FN=0  (excluded=1)  → baseline_v1.json
```

A baseline congela: matriz, métricas, **outcome por evento** e os hashes blake3 (regra normalizada, dataset, expectativas) — ver `outputs/baseline_v1.json`.

### 3.3 Testar a regra modificada (v2) contra a baseline

```console
$ ruleforge test \
    --rules docs/examples/rules/whoami_v2.yml \
    --dataset docs/examples/datasets/process_creation_demo.jsonl \
    --baseline docs/examples/outputs/baseline_v1.json \
    --report-dir docs/examples/outputs
```

Saída no terminal (`outputs/terminal_output.txt`):

```text
 rule  49e1f2c3… Suspicious Whoami Execution
        TP=4  FP=1  TN=3  FN=1  excluded=1  eval_errors=0
        precision=0.8000  recall=0.8000  F1=0.8000  FPR=0.2500
 regression vs baseline:
        detection_lost    evt-004 (expected match)      <-- novo FN
        noise_removed     evt-007 (expected no_match)   <-- 1 FP removido
        metrics_delta     recall -0.2000  precision +0.0857
 gates:
        fail_on_new_fn           FAIL  (1)
        fail_on_evaluation_error ok    (0)
        warn_on_new_fp           ok    (0)
 exit code: 1  (gates reprovados)
```

### 3.4 Os números (verificação de dedo — conferida por script)

| | v1 (baseline) | v2 | delta |
|---|---|---|---|
| TP | 5 (evt-001…005) | 4 (evt-001,002,003,005) | **−1** (perdeu evt-004) |
| FP | 2 (evt-007, 008) | 1 (evt-008) | **−1** (removeu evt-007) |
| TN | 2 (evt-009,010) | 3 (evt-007,009,010) | +1 |
| FN | 0 | 1 (evt-004) | **+1** |
| Excluídos | 1 (evt-006: `not_applicable`) | 1 | — |
| precision | 5/7 = **0.7143** | 4/5 = **0.8000** | +0.0857 |
| recall | 5/5 = **1.0000** | 4/5 = **0.8000** | **−0.2000** |
| F1 | 10/12 = **0.8333** | 8/10 = **0.8000** | −0.0333 |
| FPR | 2/4 = **0.5000** | 1/4 = **0.2500** | −0.2500 |
| accuracy (informativo) | 7/9 = **0.7778** | 7/9 = **0.7778** | **0** |

Contas abertas: precision_v1 = TP/(TP+FP) = 5/(5+2) = 0,714285… ≈ 0,7143 · recall_v2 = 4/(4+1) = 0,8 · F1_v2 = 2TP/(2TP+FP+FN) = 8/(8+1+1) = 0,8 · FPR_v2 = FP/(FP+TN) = 1/4 = 0,25. Identidade de contagem: v1 = 5+2+2+0+0(erros)+1(excluído) = 10 ✓ · v2 = 4+1+3+1+0+1 = 10 ✓.

Nota didática sobre `accuracy`: **idêntica** nas duas versões (0,7778) — e, no entanto, as duas regras têm comportamento radicalmente diferente. É o exemplo exato de por que o RuleForge reporta accuracy como métrica informativa e nunca a usa como gate.

## 4. O que o analista CONCLUI e o que NÃO pode concluir

**Pode concluir (com evidência reproduzível):**

1. A v2 **removeu** o falso positivo do script de monitoração (evt-007) — o ruído caiu de 2 para 1 FP no cenário testado.
2. A v2 **perdeu uma detecção conhecida** (evt-004, `whoami /all` com expectativa `match`) — regressão de detecção comprovada no dataset declarado.
3. O mecanismo do filtro (`'/all'`) é **grosseiro demais**: casa tanto o caso benigno quanto o ofensivo. Um tuning melhor precisaria discriminá-los por outro campo (ex.: `Image` em `C:\Monitoring\`), o que o módulo F (pós-MVP) evidenciaria com frequência de campos — e ainda assim exigiria validação por re-execução e aprovação humana.
4. O gate `fail_on_new_fn` reprova o merge (exit 1) **por decisão configurável do projeto**, não por "verdade universal".

**NÃO pode concluir:**

1. Que a v1 é "precisamente melhor" — perdeu 1 TP e 1 FP: o trade-off é uma decisão de risco (custo de FN vs. custo de FP) que pertence ao time, com estas evidências.
2. Qualquer coisa sobre produção: as métricas valem **apenas** para estes 10 eventos sintéticos, neste motor (`rsigma 0.28.0`), nesta configuração — o texto de limitação está fixo no relatório.
3. Que evt-006 é falso negativo — ele é **excluído por design** (malicioso de outra técnica, fora do escopo da regra).
4. Que a regra detecta "a técnica T1033" como um todo — apenas que ela detectou os **eventos T1033 presentes neste dataset**; cobertura de técnica (módulo G, pós-MVP) é um conceito distinto de match pontual.

## 5. Rastreabilidade e reprodução

- Hashes blake3 (calculados sobre os arquivos reais deste diretório — confira com `b3sum`):

  | Insumo | hash blake3 (64 hex) |
  |---|---|
  | `rules/whoami_v1.yml` (normalizado) | `df3cab26370f1c96b8591becb4a6eccdbc7a9208661db843ebf8df75a2366ba5` |
  | `rules/whoami_v2.yml` (normalizado) | `635de7006ce0b854641ad4bddb924cbc6fc44962fed8f3935e518a0a5f866d48` |
  | `datasets/process_creation_demo.jsonl` | `e54842820357afb9d3e0eb43064ea36596b4df14b9fc2f51d30cdebb93e5505a` |
  | expectativas canônicas | `6c834ebd8a5992053c5a42d3812b912113f5b46c053df81bed5ff25d230a7170` |

  Definições didáticas: `rule_hash` = blake3 do YAML com espaços à direita removidos e LF final; `dataset_hash` = blake3 dos bytes do arquivo; `expectations_hash` = blake3 das linhas `event_id|rule_ref|applicable|expected` ordenadas + LF final. (O contrato exato de normalização será fixado em código na Fase 5; o mecanismo de assinatura destas linhas é ADR-013.)

- Baseline válida **enquanto** `dataset_hash`/`expectations_hash` não mudarem: editar o dataset exige `baseline create` de novo (erro explícito caso contrário).

## 6. Como este exemplo conecta ao resto da documentação

- Semântica de exclusão (evt-006/evt-010): `SCOPE.md` §2/§7 — a correção central do modelo de métricas.
- Matrizes/métricas com `null`+`reason`: `ARCHITECTURE.md` §4.2 (aqui todas as métricas são calculáveis; os casos nulos estão em `TESTING_STRATEGY.md` §5).
- Classificação de deltas e gates: `ARCHITECTURE.md` §4.3.
- Asserts destes números como testes canônicos: `TESTING_STRATEGY.md` §5 e §6.1.
- Estes arquivos servem de fixtures golden para o CI do produto (`IMPLEMENTATION_PLAN.md` Fase 4/5).
