# Análise de falsos positivos — plano de implementação

> **Execução:** ADR-019 aprovado; implementação em `3d14541` e correções da revisão em `189b213`, publicadas no PR #9. CI do PR e prova SigmaHQ passaram no commit final.

**Objetivo:** ranquear evidências de falsos positivos e medir, com re-execução, o efeito de uma regra candidata.

**Arquitetura:** o domínio agrega evidências e calcula deltas; o adapter RSigma fornece `Outcome` e `FieldHit`; a CLI carrega e executa os dois conjuntos sobre um único dataset; o crate de relatórios renderiza o resultado.

**Tecnologia:** Rust 1.97.1, clap, serde/serde_json, RSigma 0.28.0 e GitHub Actions já existentes.

**Especificação:** [`docs/decisions/019-false-positive-analysis.md`](../../decisions/019-false-positive-analysis.md).

## Restrições e pontos de revisão

- Esperado por par, não classificação global; contar uma vez por evento e incluir FPs sem campos.
- Análise e comparação exigem conjuntos integralmente avaliáveis. Uma candidata não pode sumir com uma regra nem fingir que um filtro Sigma ignorado foi aplicado.
- Valor bruto só aparece com autorização explícita na CLI; pegadas como IDs e nomes de campos fazem parte do relatório. Diagnósticos não incluem trechos de eventos nem mensagens brutas do parser. Ordenação estável e limite de 20 itens por ranking.
- Dados e regras são somente leitura. O comando não escreve no repositório e não altera schemas anteriores.
- Uma perda de TP não pode ficar oculta por recuperação de outro TP; identificar `event_id` além de mostrar o delta líquido.

## Tarefa 1 — Evidência e impacto no domínio

Arquivos: `crates/ruleforge-core/src/fp_analysis.rs`, `crates/ruleforge-core/src/lib.rs`, testes do novo módulo.

- [x] Cobrir expectativa `no_match` com `classification: unknown`, exclusões, ausência total de expectativas, hits repetidos, FP sem evidência, empate, valores omitidos e dois TPs distintos. Cobrir um TP perdido e outro recuperado com delta líquido zero.
- [x] Executar os testes primeiro com a agregação e a comparação ausentes; confirmar falha.
- [x] Implementar `analyze_false_positives` sobre `&RuleRef`, `&[DatasetEvent]`, o mapa de `Outcome` por `EventId` e a opção de incluir valores. Retornar matriz, contagem de FPs sem campos e rankings. Reutilizar `compute_confusion_matrix` e `expectation_for`. Implementar `compare_candidate` para receber os resultados da referência e da candidata sobre os mesmos eventos e devolver matrizes, deltas e IDs afetados.
- [x] Executar `cargo test --locked -p ruleforge-core`; todos os testes devem passar.

## Tarefa 2 — CLI e relatórios

Arquivos: `crates/ruleforge-cli/src/commands/fp.rs`, `commands/pipeline.rs`, `main.rs`, `commands/mod.rs`, `crates/ruleforge-cli/tests/cli.rs`, `crates/ruleforge-report/src/fp.rs` e `lib.rs`.

- [x] Em integração, verificar o schema JSON do ADR, ranking `CommandLine` com 2 FPs e 5 TPs e ausência de valores na saída padrão. Com a v2 como candidata, exigir `ΔTP = −1`, `ΔFP = −1`, `evt-004` e `evt-007`, e comparar os bytes dos YAMLs antes e depois. Exigir código `2` e `stdout` vazio para um ID divergente, um YAML inválido e um documento Sigma de filtro não aplicado, inclusive no modo sem candidata para os dois últimos casos. Confirmar que uma entrada inválida com texto identificável não copia esse texto no diagnóstico.
- [x] Rodar `cargo test --locked -p ruleforge-cli --test cli fp_`; confirmar que o comando falta.
- [x] Separar no pipeline o carregamento do dataset da avaliação de um `RsigmaEngine` sobre eventos já carregados. O comando compila e valida os dois conjuntos antes da comparação, chama o domínio e escreve um único relatório em `stdout`. O crate `report` implementa o modelo próprio de schema v1 e os renderizadores JSON e Markdown.
- [x] Rodar os testes focados, verificar resultados das duas formas de saída e executar a suíte existente.

## Tarefa 3 — CI e uso documentado

Arquivos: `.github/workflows/ci.yml`, `README.md`, `TESTING_STRATEGY.md`, registro local em `IMPLEMENTATION_PLAN.md` e ADR-019.

- [x] Estender o smoke test do binário release com `fp analyze --format json` sobre v1 → v2, confirmando o impacto e a ausência de valores brutos. O cenário de regressão existente deve continuar retornando `1`.
- [x] Documentar como gerar a análise localmente e redirecionar apenas o JSON para um arquivo no CI. Explicar como usar `test --baseline` para reprovar regressões.
- [x] Testar três regras SigmaHQ inalteradas em revisão fixa, com matrizes e resultados esperados por evento. Permitir execução manual da prova no GitHub Actions sem tornar o PR dependente do repositório externo.
- [x] Executar fmt, check, Clippy, testes do workspace e `cargo deny`; abrir PR para `develop`.
- [x] Conferir a execução remota, incluindo a etapa opcional da prova SigmaHQ.
- [x] Concluir a revisão. Os três problemas de impacto foram reproduzidos e corrigidos. 81 testes e prova SigmaHQ passaram localmente na revisão final.
- [x] Conferir GitHub Actions no commit `189b213`: checks do PR e prova SigmaHQ aprovados.

## Decisões durante a execução

- `scan_dataset` entrega um evento de cada vez às duas avaliações; os acumuladores retêm contagens e IDs necessários ao relatório, não uma tabela de pares. Os testes de domínio e os contratos de saída continuam sendo a referência para verificar a mudança.
- Valores originais verificáveis voltam à evidência sem alterar a avaliação do RSigma. Resultados sem origem verificável são marcados `normalized`.
- Diagnósticos YAML com posição do parser permanecem como melhoria futura.
