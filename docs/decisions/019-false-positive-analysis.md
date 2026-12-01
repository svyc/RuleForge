# ADR-019 — Análise de falsos positivos

**Status:** aceita para a Fase 6.

## Contexto

A matriz do RuleForge indica quantos alertas foram falsos positivos. O próximo passo é mostrar quais campos aparecem nesses alertas e medir o efeito de uma alteração antes de aprová-la. A informação precisa servir tanto a quem investiga um caso localmente quanto a um job no GitHub Actions.

O adapter RSigma 0.28.0 já normaliza os campos que contribuíram para o match em `Outcome::Match { evidence: Vec<FieldHit> }`. Reutilizar esse resultado conserva a semântica do avaliador de produção. O `explain_rule` percorre a árvore inteira de condições e seria útil para depuração detalhada; não é necessário para ranquear os campos que o resultado existente atribui ao match. O `rule tune` do RSigma já propõe filtros; o RuleForge mede o efeito de candidatas fornecidas pelo analista.

## Alternativas

- **Acrescentar a análise a `test`:** mantém um único comando, mas mistura investigação de ruído com gates e altera o contrato de relatórios já consumidos no CI.
- **Novo `fp analyze` (escolhido):** expõe a fase como operação independente e preserva o comportamento de `test`, das baselines e de seus schemas.

## Interface

```text
ruleforge fp analyze --rules <arquivo-ou-diretório> --dataset <jsonl>
                     [--candidate <arquivo-ou-diretório>]
                     [--format markdown|json] [--include-values]
```

- A classificação usa o par `(rule_ref, event_id)`: `expected: no_match` aplicável com match é FP, qualquer que seja `labels.classification`. Campos e pares campo/valor contam no máximo uma vez por evento. O relatório também mostra em quantos TPs a mesma evidência apareceu. Um FP sem evidência de campo permanece na matriz e tem contagem explícita.
- A saída Markdown é padrão. `--format json` produz um documento versionado próprio, com resultado em `stdout` e diagnósticos em `stderr`. O relatório identifica dataset e regras por hash BLAKE3, registra a versão do motor e apresenta até 20 campos por regra, ordenados por frequência em FPs, com desempate pelo nome. `--include-values` acrescenta até 20 pares campo/valor por regra e destina-se a uso local autorizado.
- Mesmo sem valores brutos, o relatório contém referências de regras, nomes de campos e IDs de eventos afetados. Para compartilhar artefatos, use identificadores sem dados pessoais. Diagnósticos desse comando trazem código, caminho/linha quando disponíveis e motivo resumido, sem copiar trechos dos eventos ou mensagens brutas do parser.
- `--candidate` recebe uma segunda versão, preparada pelo analista. Todo conjunto fornecido deve conter ao menos uma regra de detecção e ser integralmente avaliável, inclusive sem candidata. Para comparar, os dois conjuntos devem ter as mesmas referências de regra. O dataset é lido uma vez e as duas versões são avaliadas por evento, acumulando matrizes e evidências sem reter uma tabela de pares. O relatório mostra as duas matrizes, os deltas de TP/FP/TN/FN e os IDs das detecções perdidas e dos falsos positivos removidos. A verificação mede o impacto nesse dataset; uma redução líquida de FP nunca é apresentada como aprovação.
- Uma regra sem pares com expectativa conhecida e aplicável aparece como `no_expectations`, com contagem zero e sem impacto calculado. Isso não é erro de entrada, nem evidência de que uma mudança preservou as detecções.
- O comando retorna `0` se produzir a análise, mesmo que a candidata perca detecções; `2` para entradas inválidas ou incompatíveis e `3` para erro interno. Uma execução inválida não emite um relatório de comparação bem-sucedido. O gate de regressão continua sendo `test --baseline` ou `baseline check`; a aprovação da candidata continua sendo humana.

### Contrato JSON para CI

- Envelope: `schema_version: 1`, `tool_version`, `engine_version`, `dataset_hash`, `event_count` e `rules`.
- Por regra: `rule_ref`, `rule_hash`, `coverage` (`measured` ou `no_expectations`), `matrix` (`tp`, `fp`, `tn`, `fn`, `errors`, `excluded`), `fp_without_field_hits` e `fields`. Cada item de `fields` tem `field`, `fp_events`, `tp_events`. `values` existe apenas com `--include-values` e acrescenta `value` como JSON e `normalized` como booleano. `normalized: true` indica que só foi possível reportar a representação fornecida pelo motor, não um valor original verificável.
- `candidate` é `null` sem candidata ou sem expectativas aplicáveis para a regra. Quando calculado, contém `rule_hash`, `matrix`, `delta` (`tp`, `fp`, `tn`, `fn`, com sinal), `lost_detections` e `removed_false_positives` (arrays de `event_id`). As regras e os IDs são ordenados por referência; o ranking desempata por campo e, quando houver, representação JSON do valor.

## Critérios de aceite

1. No cenário canônico, a v1 tem dois FPs, e `CommandLine` aparece nos dois e em cinco TPs. Sem `--include-values`, nenhum valor bruto de evento aparece na saída.
2. Ao comparar v1 → v2, a execução confirma `ΔTP = −1`, `ΔFP = −1`, perda de `evt-004` e remoção do falso positivo `evt-007`. Os dois arquivos de regra mantêm os mesmos bytes.
3. Expectativa ausente, não aplicável ou desconhecida não vira FP. Repetições de evidência dentro de um evento não inflam frequências. Regras com zero FPs continuam no relatório, sem ranking.
4. Regra inválida, candidata sem as mesmas referências ou documento que o adapter não avalia retorna `2`; nenhuma análise é publicada. Um conjunto avaliável sem expectativas conhecidas produz `no_expectations`, sem impacto calculado.
5. Um teste de integração aciona a CLI real; o workflow do repositório também executa o binário em release sobre dados sintéticos. O JSON do comando `test`, o schema das baselines e os respectivos códigos de saída continuam cobertos pelos testes atuais.
6. Uma [prova reproduzível](../fp-analysis.md#regras-externas-e-teste-reproduzível) valida as matrizes e os resultados por evento de regras públicas da SigmaHQ em revisão fixa.

## Limites

Sem geração ou aplicação automática de filtros, acesso a telemetria de produção, nova dependência, alteração no motor ou Action reutilizável. A Fase 8 continua responsável pela Action distribuível e pela integração de gates em PRs consumidores.
