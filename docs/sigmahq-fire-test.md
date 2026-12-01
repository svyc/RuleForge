# Teste de fogo com regras públicas

## Objetivo

Confirmar que o RuleForge consome uma quantidade representativa de regras reais da SigmaHQ sem depender de regras didáticas únicas. O teste não estima recall, precisão ou cobertura em produção.

## Execução fixa

Revisão pinada: `ddf1d4f87fd283513ac1dbf7e178c8a4064047df`.

```sh
bash scripts/check-sigmahq-fire.sh ./target/release/ruleforge
```

O script:

1. baixa 30 regras públicas de `rules/windows/process_creation/` e regras emergentes/hunting relacionadas;
2. executa `ruleforge validate` em todo o conjunto;
3. avalia um evento sintético benigno;
4. registra o número de regras carregadas e o resultado da matriz.

## Resultado local

- 30 regras YAML reais carregadas;
- 1 evento sintético benigno;
- 30 entradas de regra no relatório;
- nenhum diagnóstico de input bloqueou o teste.

## Limite da interpretação

O resultado verifica parsing, compilação, avaliação básica e estabilidade do pipeline. Não mede eficácia contra dados proprietários, cobertura MITRE, recall em produção ou taxa de falsos positivos de uma organização.
