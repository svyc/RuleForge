# SCOPE.md — RuleForge

**RuleForge — Automated Detection Quality Assurance & Regression Testing Framework**

| Campo | Valor |
|---|---|
| Documento | Definição de escopo fechado |
| Versão | 1.1 (auditoria final de diferencial vs RSigma 0.28.0 — ADR-023) |
| Data | 2026-11-30 |
| Estado | Aprovado para implementação incremental |
| Dono do escopo | Equipe de Detection Engineering |
| Alterações | Somente via novo ADR em `DECISIONS.md` + atualização deste arquivo |

---

## 1. Visão geral

RuleForge é uma ferramenta CLI de **Detection Quality Assurance (QA de detecção)**, escrita em Rust, que valida, testa, mede e monitora a qualidade de regras Sigma **antes** de sua implantação em ambientes de segurança.

RuleForge **não é** um parser de YAML e **não é** um motor de detecção. O motor Sigma é delegado à biblioteca RSigma (`rsigma-parser` + `rsigma-eval`, 0.28.0, MIT, mantida pela Timescale). Importante para o posicionamento (verificado na tag v0.28.0 em 2026-11-30, ADR-003): o RSigma **já traz** uma superfície de QA própria — `rule lint` (91 checks emitidas no catálogo da versão; o README da própria tag diz "90", desatualizado), `rule backtest` (expectativas de **contagem por regra** + relatórios JSON/JUnit), `rule test` (exemplares embutidos por regra), `rule tune` (filtro verificado por re-execução), `rule scorecard` (vereditos keep/tune/retire com `precision_proxy`/`recall` derivados de contagens), `rule coverage` (ATT&CK por tags) e action de CI (`timescale/rsigma-action@v1`). O RuleForge **não replica nada disso**. Seu diferencial — o que a tag 0.28.0 **não** oferece — é a camada de QA em volta do motor:

1. **Ground truth individual por par (rule_id, event_id)** em dataset externo versionável: cada evento carrega `applicable` + `expected` por regra, com classificação global semanticamente independente — além das contagens por regra do `rule backtest` e dos exemplares embutidos por regra do `rule test`.
2. **Matriz de confusão por regra com resultados matematicamente corretos**: TP/FP/TN/FN com denominadores explícitos, identidade de contagem, métricas null-aware (`null` + `reason` quando o denominador é 0) — não proxies derivados de contagens.
3. **Comparação A/B entre versões de uma mesma regra** sobre o mesmo dataset, com classificação de deltas **por evento** (detecção perdida/recuperada, ruído adicionado/removido).
4. **Rastreabilidade de resultados por hashes** (blake3) de regras, datasets, expectativas e configuração + versão do motor e da ferramenta em cada relatório e baseline.
5. **Evidências reproduzíveis** para justificar decisões de qualidade: relatórios estáveis byte a byte (relógio injetável, ordenação determinística), política de falha parcial, texto fixo de limitação de interpretação.

Os gates de regressão de CI (códigos de saída determinísticos) **não são diferencial por si** — o `rule backtest` do RSigma também tem exit codes para CI; o diferencial é a **semântica** dos gates: reprovar por delta por evento contra baseline (ex.: `fail_on_new_fn` citando `evt-004`), o que o backtest não modela.

### Princípios (obrigatórios para toda decisão técnica)

1. **Correctness over performance** — semântica correta antes de otimização.
2. **Security by design** — regras, datasets e arquivos externos são entradas não confiáveis.
3. **Reproducibility** — mesmos insumos (regras, datasets, configuração, versão do motor) ⇒ mesmo resultado, com exceção do relógio.
4. **Explicit limitations** — nunca afirmar cobertura ou precisão não demonstrada; limitações explícitas, preferencialmente com diagnóstico estruturado.
5. **Modular architecture** — domínio, motor, relatórios e CLI separados (ver `ARCHITECTURE.md`).
6. **Testability** — todo componente com testes adequados (ver `TESTING_STRATEGY.md`).
7. **Incremental delivery** — fases pequenas, independentes e verificáveis (ver `IMPLEMENTATION_PLAN.md`).
8. **Explainability** — toda métrica acompanhada de origem (denominador) e interpretação.
9. **Maintainability** — sem abstrações ou dependências desnecessárias (ver `DECISIONS.md`).
10. **Agent-friendly engineering** — documentação utilizável por agentes de IA sem histórico de conversa (ver `AGENTS.md` e `OPENCODE_AGENT_STRATEGY.md`).

---

## 2. Problema operacional

Regras de detecção mal calibradas produzem: excesso de falsos positivos, falsos negativos em cenários conhecidos, fadiga de alertas, regressões silenciosas após modificações, cobertura insuficiente e ausência de evidências reproduzíveis de qualidade. Hoje não existe, no fluxo da equipe, uma forma estruturada de testar regras Sigma contra **datasets rotulados com resultado esperado por regra**, medir o impacto de uma mudança e **impedir** que um tuning de falsos positivos remova detecções conhecidas sem que ninguém perceba.

O problema central que o MVP ataca:

> Uma regra modificada para reduzir falsos positivos passou a deixar de detectar comportamentos maliciosos conhecidos — e ninguém conseguiu demonstrar isso com evidências antes do deploy.

### Correção fundamental do modelo de métricas (requisito não negociável)

Classificar globalmente um evento como benign/malicious **não é suficiente**. O dataset deve permitir determinar, para cada par (evento, regra):

- se o evento **é aplicável** ao teste daquela regra; e
- qual o **resultado esperado** daquela regra naquele evento.

Um evento malicioso que pertence a outro comportamento (ex.: outra técnica ATT&CK) **não** pode ser contabilizado automaticamente como falso negativo de uma regra que não o destina. As três noções a seguir são **semanticamente independentes** e nunca devem ser misturadas:

| Noção | Definição | Fonte |
|---|---|---|
| Classificação real do evento | benign / malicious / unknown (rótulo global de ground truth) | campo `labels.classification` do dataset |
| Resultado esperado da regra | match / no_match / unknown **para o par (regra, evento)** | campo `expectations[].expected` |
| Resultado observado | match / no_match / evaluation_error, produzido pelo motor | saída do motor, nunca editada |

A matriz de confusão de uma regra considera **apenas** eventos com expectativa aplicável (`applicable: true` e `expected ∈ {match, no_match}`). O restante é contabilizado e reportado como excluído (motivo explícito), nunca convertido em FP/FN/TN.

---

## 3. Objetivos

Objetivos mensuráveis do MVP (Fases 0–5):

1. `ruleforge validate` — validar estrutura e metadados de regras Sigma de um diretório, com diagnóstico de duplicatas por `id`, em < 1 s para 1.000 regras.
2. `ruleforge dataset check` — validar schema, unicidade de `event_id` e referências de expectativas de datasets JSONL.
3. `ruleforge test` — avaliar N regras contra M eventos com resultados **por par (regra, evento)**, distinguindo `no_match` de `evaluation_error`.
4. Métricas por regra: TP, FP, TN, FN, precision, recall, F1, FPR — com valor `null` + motivo quando o denominador é 0.
5. `ruleforge baseline create|check` — capturar e comparar baselines, classificando deltas por evento (detecção perdida/recuperada, ruído adicionado/removido) e por métrica.
6. Relatórios JSON (estável, versionado), Markdown (humano) e resumo no terminal — contendo erros de avaliação e eventos excluídos, sempre.
7. Códigos de saída determinísticos para CI (ver §8).

---

## 4. Público-alvo

- **Detection Engineers** (usuário primário do CLI e dos relatórios de regressão).
- **Analistas SOC N1/N2/N3** (consomem resumos de matriz de confusão e relatórios Markdown).
- **Threat Hunters** (constroem datasets a partir de cenários de caça).
- **Equipes de Blue Team e pipelines de Detection as Code** (consomem o gate em CI).

---

## 5. Proposta de valor

| Sem RuleForge | Com RuleForge (MVP) |
|---|---|
| "Acho que a regra nova ficou melhor" | Delta por evento: perdeu a detecção de `evt-004` (esperado `match`) e removeu o FP de `evt-007` |
| FP/ FN estimados de cabeça | Matriz de confusão por regra com denominadores explícitos |
| Tuning aplicado direto em produção | Tuning testado contra baseline antes do merge, com evidências reproduzíveis |
| Métricas de marketing ("precisão 95%") | Métricas calculadas sobre o dataset declarado, com limites declarados |

A proposta **não** é provar "eficácia em produção"; é produzir evidências reproduzíveis sobre o comportamento da regra **sobre os datasets declarados**.

---

## 6. Funcionalidades por módulo e priorização

Módulos A–I conforme o levantamento original; a coluna “Estado” define o escopo fechado.

| Módulo | Responsabilidade central | Estado |
|---|---|---|
| A — Sigma Rule Ingestion | Descobrir, carregar, validar regras; duplicatas por `id`; diagnósticos contextualizados. (O parse/lint são do motor — `rsigma-parser` + `rule lint` do RSigma; a camada RuleForge soma duplicatas por `id`, campos do projeto e diagnósticos próprios.) | **MVP (Fase 2)** |
| B — Dataset Management | Schema JSONL documentado; loader; rótulos e expectativas por (regra, evento) — inexistente no RSigma | **MVP (Fase 1)** |
| C — Rule Evaluation Engine | Avaliação por (regra, evento) via `rsigma-eval`; separação `no_match` vs `evaluation_error`; evidências | **MVP (Fase 3)** |
| D — Metrics & Confusion Matrix | TP/FP/TN/FN por regra a partir de expectativas; métricas com casos `null` documentados (vs. `precision_proxy`/`recall` derivados de contagens no `rule scorecard`) | **MVP (Fase 4)** |
| E — Detection Regression Testing | Baselines versionadas; comparação por evento e por métrica; gates | **MVP (Fase 5)** |
| F — False Positive Analysis | Campos/valores frequentes em matches; sugestões de tuning **explicáveis e verificadas por re-execução**; nunca automáticas. (O `rule tune` do RSigma propõe filtros verificados por re-execução com TPs exigidos; o módulo F agrega evidências sobre datasets rotulados e é complementar, não réplica.) | Pós-MVP (Fase 6) |
| G — MITRE ATT&CK Coverage | Diferenciação técnica mapeada / representada no dataset / detectada / sem telemetria / não testada. (O `rule coverage` do RSigma mapeia **tags** → Navigator/gaps, sem cruzar com dataset; o diferencial é o cruzamento tags × rótulos × outcomes.) | Pós-MVP (Fase 7) |
| H — Detection Quality Gate | GitHub Action; thresholds configuráveis; status para CI. (O RSigma já publica `timescale/rsigma-action@v1` para lint/validate/backtest/coverage; a action do RuleForge empacota `ruleforge test` com gates de **regressão por evento** — complementar, compõe o pipeline com a action do RSigma.) | Pós-MVP (Fase 8) — códigos de saída e JSON já existem no MVP |
| I — Reporting | Markdown, JSON, terminal, regressão, matriz de confusão, diagnósticos — com hashes de insumos e estabilidade byte a byte (o `rule backtest` emite JSON/JUnit sem hashes; o relatório RuleForge carrega hashes + limitação fixa) | **MVP** (JSON+terminal na Fase 4; Markdown na Fase 5) |

### Funcionalidades dentro do MVP (escopo fechado)

1. Descoberta recursiva de regras (`.yml`/`.yaml`) e datasets (`.jsonl`/`.ndjson`) via `walkdir`, com limites configuráveis de tamanho/quantidade.
2. Parsing e validação semântica das regras via `rsigma-parser` (inclui rejeição de logsource inutilizável, modificadores conflitantes, regex/CIDR inválidos, conditions que referenciam seleções inexistentes) + camada RuleForge de validação própria (duplicatas de `id`, campos obrigatórios do projeto, avisos de nível/tags).
3. Avaliação de **regras de detecção (stateless)** contra eventos. Regras de **correlação**: parseadas e validadas, mas **não avaliadas** no MVP — emitir diagnóstico estruturado `correlation_not_evaluated` (nunca silêncio).
4. Placeholders (`%...%`): não resolvidos no MVP (sem pipelines) — regra com placeholder ⇒ `evaluation_error` com diagnóstico, contabilizada e reportada.
5. Dataset JSONL v1 (schema §7), loader streaming linha a linha, política de falha parcial (§9).
6. Resultado por par (regra, evento) + matriz de confusão + métricas por regra com semântica de §7.
7. Baselines JSON (conteúdo + hashes blake3 de regras/datasets/expectativas) e comparação de regressão com classificação de deltas e gates configuráveis.
8. Relatórios: JSON estável (versionado), Markdown humano, resumo no terminal. Timestamps via relógio injetável (determinismo em testes).
9. CLI `clap`: `validate`, `dataset check`, `test`, `baseline create`, `baseline check`, `--config`, `--report-dir`, flags de limite. Exit codes: `0` sucesso, `1` gates reprovados, `2` insumos inválidos/dados, `3` erro interno.
10. Configuração `ruleforge.json` (JSON, sem dependência extra): limites, gates, caminhos padrão — precedência: defaults < config < flags.

### Funcionalidades FORA do MVP (e do escopo atual)

1. **Qualquer geração/aplicação automática de tuning** — o RuleForge nunca aplica exclusões nem edita regras; sugestões (Fase 6+) sempre exigirão verificação por re-execução e aprovação humana.
2. Avaliação de regras de correlação (stateful) e testes de janelas temporais.
3. Pipelines de processamento pySigma (mapeamento de campos, placeholders dinâmicos, `sigma-cli`, 30+ backends).
4. Motor Sigma próprio (parser/evaluator) — rejeitado por ADR-003; reutilizar RSigma.
5. Banco de dados, HTTP/API, microserviços, daemon de streaming, ingestão OTLP/NATS/syslog/EVTX — rejeitados para MVP (ADR-007/ADR-008).
6. Paralelismo (rayon) e benchmarks comparativos públicos — Fase 9, após verificação de `Send/Sync` do motor (ADR-010).
7. Painéis HTML/dashboards web.
8. Execução de comandos, payloads ou qualquer capacidade ofensiva — o RuleForge é **somente** ferramenta defensiva de análise e validação.
9. Métricas globais "de portfólio" (somatório entre regras) como gate — permitidas apenas como informação agregada no relatório, sem decisão automática.
10. Mudanças de arquitetura não justificadas por ADR (fluxo obrigatório: proposta → ADR → implementação).

---

## 7. Modelo de dados essencial (resumo; detalhes em `ARCHITECTURE.md`)

Dataset JSONL — uma linha por evento (schema v1):

```json
{
  "schema_version": 1,
  "event_id": "evt-001",
  "event": { "Image": "C:\\Windows\\System32\\cmd.exe", "CommandLine": "cmd /c whoami" },
  "labels": { "classification": "malicious", "technique": "T1033", "scenario": "whoami_cmd", "origin": "synthetic" },
  "expectations": [
    { "rule_ref": "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab", "applicable": true, "expected": "match" }
  ]
}
```

- `labels.classification ∈ {benign, malicious, unknown}` — ground truth global, **informativo; nunca convertido automaticamente em expectativa**.
- `expectations[]` — por regra (`rule_ref` = `id` Sigma da regra, ou slug do arquivo se a regra não tiver `id`): `applicable` (escopo) e `expected ∈ {match, no_match, unknown}`.
- Células da matriz por regra R: **TP** = esperado `match` & observado `match`; **FP** = esperado `no_match` & observado `match`; **TN** = esperado `no_match` & observado `no_match`; **FN** = esperado `match` & observado `no_match`; `evaluation_error` conta à parte; ausência de expectativa ou `applicable:false`/`expected:unknown` ⇒ excluído (motivo reportado).

---

## 8. Critérios de aceite do MVP (verificáveis)

1. **AC-MVP-1**: `ruleforge test` sobre o cenário didático de `docs/examples/` produz exatamente as matrizes v1 (TP=5, FP=2, TN=2, FN=0) e v2 (TP=4, FP=1, TN=3, FN=1) e as métricas conferíveis manualmente (verificação de aritmética em `TESTING_STRATEGY.md`).
2. **AC-MVP-2**: evento malicioso de outra técnica sem expectativa aplicável para a regra **não altera** nenhuma célula da matriz da regra; aparece apenas em `excluded` com motivo.
3. **AC-MVP-3**: métrica com denominador 0 sai `null` com `reason` (ex.: `no_predictions`), nunca `0`.
4. **AC-MVP-4**: regra com placeholder ou correlação gera diagnóstico estruturado e consta na seção de erros do relatório; nunca é avaliada "silenciosamente errada".
5. **AC-MVP-5**: linha JSONL inválida gera erro com arquivo + número de linha; o relatório inclui `dataset_errors`; política de continuação conforme §9.
6. **AC-MVP-6**: `baseline check` sobre a regra v2 vs baseline v1 reporta: `detection_lost` em `evt-004`, `noise_removed` em `evt-007`, e o gate `fail_on_new_fn` reprova (exit 1) com esse motivo visível no relatório.
7. **AC-MVP-7**: duas execuções com mesmos insumos produzem relatórios JSON idênticos byte a byte (relógio fixado em teste).
8. **AC-MVP-8**: `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo test --workspace` passam no CI sem warnings.
9. **AC-MVP-9**: arquivos de entrada acima dos limites configurados (padrão: regra > 1 MiB; linha de evento > 1 MiB; > 1.000.000 de eventos; > 100.000 de regras) são rejeitados com erro claro antes do parsing, sem OOM/panic.
10. **AC-MVP-10**: a documentação de limitações do motor (o que o `rsigma-eval` suporta; o que o RuleForge avalia) é gerada/verificada em teste (golden file) e referenciada pelo relatório.

### Critérios de sucesso do projeto (não só do MVP)

1. Uma alteração real de regra é analisada por `baseline check` antes do merge, com delta por evento, em menos de 1 minuto para 1.000 regras × 100.000 eventos.
2. Nenhuma regressão de detecção conhecida entra em produção sem ter sido sinalizada pelo gate (cobertura limitada aos eventos do dataset — limitação explícita, §10).
3. Datasets versionados em repo com hash blake3 registrado em cada relatório (trilha de auditoria).

---

## 9. Premissas, restrições e política de falha parcial

**Premissas**
1. Regras e datasets vivem no filesystem (repo Git); processamento local, offline, single-machine.
2. Eventos são JSON (JSONL/NDJSON); sem ingestão de EVTX/syslog no MVP.
3. O usuário controla as versões: RuleForge pinado por Cargo.lock; motor pinado a `rsigma-* =0.28.0`.
4. Regras seguem a Especificação Sigma v2.1.0 (2025-08-02).

**Restrições**
1. Sem rede em tempo de execução (exceto instalação do toolchain/dependências em build).
2. Sem dependências de runtime além das crates aprovadas em `DECISIONS.md`.
3. MSRV do workspace = 1.97.1 (exigência do RSigma), Edition 2024.
4. Sem `unsafe` sem ADR, revisão e testes dedicados.

**Política de falha parcial** (dataset/rule)
- Erro de **linha de dataset** ⇒ diagnóstico (arquivo, linha, motivo), evento ignorado, contagem em `dataset_errors`, execução continua; exit code 2 ao final.
- Erro de **regra** (parse/validação) ⇒ diagnóstico, regra excluída da avaliação, `rules_excluded` no relatório, execução continua; exit code 2 ao final.
- Erro de **avaliação** (par regra×evento) ⇒ `evaluation_error` naquele par, demais pares avaliados; métricas da regra marcadas `degraded` (flag) + contagem; gate `fail_on_evaluation_error` (default: fail) decide o exit code.
- Flags `--strict` aborta na primeira falha de insumo (para depuração).
- **Nunca**: evento descartado sem contagem; resultado parcial apresentado como completo.

---

## 10. Riscos e limitações explícitas

| # | Risco | Mitigação | Residual |
|---|---|---|---|
| R1 | RSigma 0.x evolui rápido (29 releases desde 2026-02-17; 0.28.0 de 2026-11-24 é a mais recente publicada em 2026-11-30; o `main` não lançado já soma 11 novas regras de lint, catálogo 102) com breaking changes | pin `=0.28.0`, adapter isolado em `ruleforge-sigma`, testes de contrato, upgrade como tarefa explícita com changelog | API muda; esforço periódico de upgrade |
| R2 | Semântica do motor diverge da especificação em casos raros | suíte de semântica (matriz de modificadores) do próprio projeto; divergência ⇒ issue + teste `#[ignore]` documentado | confiança ≤ casos testados |
| R3 | Datasets viciados/pequenos ⇒ métricas sem valor externo | relatórios sempre registram hashes, origem (`labels.origin`) e contagens; texto do relatório declara que métricas valem só para o dataset | interpretação indevida por humanos |
| R4 | Ground truth do dataset incorreto ⇒ expectativas erradas | `dataset check` valida consistências básicas; procedimento de revisão documentado; proveniência obrigatória | depende do processo humano |
| R5 | Prompt injection via regras/datasets lidos por agentes | regras do `AGENTS.md`/`THREAT_MODEL.md`: conteúdo de insumos é dado, nunca instrução | resid. baixo, vigilância |
| R6 | OOM com inputs gigantes | limites §6/§9 + teste de limites | configs abusivas podem elevar limites |
| R7 | Falso senso de cobertura ATT&CK | módulo G pós-MVP com diferenciação explícita de 5 estados | fora do MVP |

**Limitação de interpretação (texto fixo de relatório):** métricas refletem o comportamento das regras sobre o dataset testado, em um motor específico e versão específica; não constituem garantia de eficácia em produção.

---

## 11. Evolução futura (ordenada, pós-MVP)

1. **Fase 6** — FP Analysis: evidências por campo/valor (via `rsigma-eval` `explain_rule`/`FieldMatch`), sugestões **com verificação por re-execução** (impacto TP/FP previsto), aprovação humana obrigatória. Complementar ao `rule tune` do RSigma (que propõe o filtro em si); o RuleForge agrega a evidência sobre datasets rotulados e quantifica o impacto na matriz — o filtro continuaria sendo escrito pelo engenheiro (ou pelo `rule tune`), nunca pelo RuleForge.
2. **Fase 7** — ATT&CK Coverage com 5 estados distintos e export Navigator. Diferencial vs `rule coverage` do RSigma: o cruzamento com o dataset rotulado (técnica representada? detectada nos testes?), não apenas tags → mapa.
3. **Fase 8** — Quality Gates em CI (GitHub Action `ruleforge test`), thresholds por projeto, relatório de evidências por PR. Compõe-se com `timescale/rsigma-action@v1` (lint/validate/backtest/coverage) no mesmo pipeline; a action RuleForge traz o gate de regressão A/B por evento.
4. **Fase 9** — Escala: paralelismo (rayon) após `Send/Sync` verificado; benchmarks Criterion; avaliação de correlação; persistência (somente com justificativa medida); integração opcional com `rsigma` CLI para pipelines/backtest avançado.

Nada nesta lista autoriza implementação antecipada sem novo ADR e atualização do plano.

---

## 12. Checklist de mudança de escopo (para agentes)

Antes de qualquer funcionalidade nova, o agente deve responder:

1. Está no MVP (§6)? Se não, qual ADR a aprovou?
2. Qual critério de aceite a valida?
3. Quais testes a cobrem (`TESTING_STRATEGY.md`)?
4. Qual documento precisa ser atualizado (e qual não)?
5. O que **não** será feito (explicitado no PR/commit)?

Se qualquer resposta for "não sei", **pare e reporte** — não implemente.
