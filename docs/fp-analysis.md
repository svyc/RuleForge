# Análise de falsos positivos

`ruleforge fp analyze` responde a duas perguntas: **quais campos aparecem nos alertas indevidos?** e **o que muda quando a equipe testa uma candidata?**

## Entradas e saída

```sh
ruleforge fp analyze --rules path/to/reference --dataset path/to/events.jsonl
ruleforge fp analyze --rules path/to/reference --dataset path/to/events.jsonl \
  --candidate path/to/candidate --format json > fp-analysis.json
```

`--rules` e `--candidate` aceitam arquivo ou diretório local. Ambos devem conter regras de detecção avaliáveis, e a candidata deve preservar o conjunto de `rule_ref`. O RuleForge lê o dataset uma vez, agrega os resultados à medida que lê cada evento e usa o mesmo motor nas duas avaliações. Os insumos permanecem intactos. Se a regra exigir correlação, documento Sigma de filtro ou expansão de placeholders, o comando rejeita o conjunto para evitar uma análise parcial apresentada como completa.

O ranking conta o campo uma vez por evento e inclui até 20 itens por regra. A coluna de TPs mostra em quantos alertas esperados a mesma evidência apareceu. Isso ajuda a escolher o que investigar; uma frequência alta não demonstra que excluir aquele campo seja seguro. Um FP sem evidência de campo ainda conta na matriz. Pares sem expectativa conhecida e aplicável não entram no ranking; uma regra sem expectativas úteis aparece com `coverage: "no_expectations"`.

O JSON segue o [contrato v1 do ADR-019](decisions/019-false-positive-analysis.md#contrato-json-para-ci). A saída padrão não contém valores brutos de eventos. `--include-values` revela os valores observados nos matches e destina-se a análise local autorizada. O relatório distingue valores originais verificáveis de representações normalizadas pelo motor; isso não muda o veredito da regra. A memória nessa opção também depende da quantidade de valores distintos. Use referências de regras e IDs de evento sem dados pessoais ao compartilhar artefatos.

## Uso em CI ou scripts

Use `fp analyze` para gerar evidências e `test --baseline` para bloquear uma regressão. O primeiro retorna `0` se produziu o relatório, mesmo que a candidata perca detecções. O segundo retorna `1` quando um gate reprova. Use a mesma versão do RuleForge, o mesmo dataset para as duas regras e uma baseline capturada sobre a referência:

```sh
set -eu
mkdir -p reports
ruleforge baseline create --rules rules/reference --dataset events.jsonl -o reports/baseline.json
ruleforge fp analyze --rules rules/reference --candidate rules/candidate \
  --dataset events.jsonl --format json > reports/fp-analysis.json
ruleforge test --rules rules/candidate --dataset events.jsonl \
  --baseline reports/baseline.json --report-dir reports
```

Se o CI enviar os arquivos como artefatos, configure o envio para executar também quando o gate falhar. Para projetos que exigem cobertura rotulada, verifique `coverage` por regra antes de usar o relatório para decidir um merge. Diagnósticos vão para `stderr`; o JSON vai para `stdout`.

## Regras externas e teste reproduzível

O executável não precisa de rede. Faça checkout da coleção ou baixe as regras previamente, fixe uma revisão e passe os arquivos locais. Use os nomes de campos que a regra espera, por exemplo `Image`, `OriginalFileName` e `CommandLine` em regras de criação de processo. Declare `applicable` e `expected` diretamente para cada regra; o logsource da regra e o rótulo global do evento não são substitutos para essas expectativas.

Na raiz do repositório, com `curl`, `sha256sum` e `jq`:

```sh
cargo build --locked --release -p ruleforge-cli
bash scripts/check-sigmahq.sh
```

O script busca três YAMLs inalterados da revisão [ddf1d4f](https://github.com/SigmaHQ/sigma/tree/ddf1d4f87fd283513ac1dbf7e178c8a4064047df), verifica SHA-256 e compara os resultados por evento e por matriz com expectativas independentes. O [dataset de prova](examples/datasets/sigmahq_smoke.jsonl) tem oito eventos sintéticos:

| Regra | TP | FP | TN | FN |
|---|---:|---:|---:|---:|
| Windows: privilégios via Whoami | 2 | 1 | 2 | 0 |
| Windows: grupos via Whoami | 1 | 0 | 4 | 0 |
| Linux: arquitetura via Grep | 1 | 1 | 1 | 0 |

O workflow **CI** permite repetir essa prova sob demanda com a opção `sigmahq`. Os testes obrigatórios de PR não dependem da coleção externa. Os números acima verificam a semântica e a aritmética dos casos cobertos; não estimam desempenho em produção. Para estimá-lo, use telemetria representativa, revise os rótulos e avalie mudanças também num conjunto que não foi usado para calibrar a regra.

Não foi acrescentado um classificador: alterar o resultado do RSigma quebraria a semântica de comparação e esconderia o comportamento real da regra. Métodos como o [intervalo de Wilson](https://www.itl.nist.gov/div898/handbook/prc/section2/prc241.htm) estimam incerteza para proporções sob condições de amostragem; não corrigem regras, rótulos ou amostras não representativas.
