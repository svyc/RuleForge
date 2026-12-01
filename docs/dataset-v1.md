# Contrato de datasets v1

Cada arquivo `.jsonl` ou `.ndjson` contém um objeto JSON por linha. O [dataset sintético de referência](examples/datasets/process_creation_demo.jsonl) demonstra o formato completo.

| Campo | Contrato |
|---|---|
| `schema_version` | Inteiro `1`, obrigatório em cada linha. |
| `event_id` | String não vazia, sem espaços em branco ou caracteres de controle. Único no arquivo entre os registros aceitos. |
| `event` | Objeto JSON obrigatório. Suas chaves e valores são dados do evento e não fazem parte do envelope estrito. |
| `labels` | Objeto obrigatório. `classification` é `benign`, `malicious` ou `unknown`; `technique`, `scenario` e `origin` são strings opcionais ou `null`. |
| `expectations` | Lista opcional; quando omitida equivale a `[]`. Cada entrada exige `rule_ref` (UUID Sigma ou slug, sem espaços em branco, controles, `/`, `\` ou `:`; `.` e `..` são inválidos), `applicable` (booleano) e `expected` (string `match`, `no_match` ou `unknown`). Uma regra só pode aparecer uma vez por evento. |

O envelope, `labels` e cada objeto de expectativa rejeitam chaves desconhecidas ou duplicadas. Identificadores mantêm a grafia original e são sensíveis a maiúsculas. `dataset check` verifica a forma das referências. Os comandos que avaliam regras também avisam se uma expectativa aponta para uma regra que não foi carregada (`RF-DS-010`).

## Expectativa por par

`DatasetEvent::expectation_for` resolve a expectativa para a regra no evento. Sem entrada, o motivo é `no_expectation`; se `applicable: false`, é `not_applicable`; se aplicável mas `expected: unknown`, é `expected_unknown`. Esses pares não entram em uma matriz de confusão. Uma expectativa conhecida e aplicável é válida mesmo quando `labels.classification` é `unknown`, como em `evt-010` no exemplo canônico.

## Leitura e determinismo

- `discover_datasets` encontra arquivos regulares em ordem de caminho, sem seguir links encontrados dentro do diretório. `scan_dataset` valida **um arquivo** e entrega cada linha aceita ou rejeitada ao consumidor em ordem. Mantém os IDs aceitos para detectar duplicatas, sem acumular payloads ou diagnósticos. `load_dataset` é a variante que coleta ambos em memória.
- A leitura aceita LF, CRLF e última linha sem separador. Linhas em branco são inválidas. Os limites padrão por arquivo são **1 GiB** de bytes originais, **1 MiB** por linha sem separador e **1.000.000** de linhas físicas, inclusive linhas rejeitadas. Os limites podem ser ajustados em `DatasetLimits`.
- O hash BLAKE3 usa todos os bytes lidos, inclusive separadores e linhas rejeitadas. A serialização do modelo normaliza a representação JSON, mas não altera identificadores, ordem dos eventos ou o hash do insumo original.
- Uma falha de linha é registrada e a leitura continua. Em duplicatas de `event_id`, vale a primeira ocorrência válida. Arquivo vazio, falha de acesso e excesso de tamanho ou contagem do arquivo retornam erro fatal, sem resumo ou hash final. O consumidor de `scan_dataset` pode ter recebido linhas antes de uma falha fatal e só deve considerar o arquivo completo após sucesso.

## Diagnósticos

Os diagnósticos carregam caminho, código estável, mensagem e linha a partir de 1, quando aplicável. `RF-DS-002` contém também a linha da primeira ocorrência. `RF-DS-001` disponibiliza um trecho escapado e limitado do insumo para inspeção explícita; a formatação padrão não imprime esse trecho.

| Código | Causa |
|---|---|
| `RF-DS-001` | JSON inválido ou linha vazia. |
| `RF-DS-002` | `event_id` duplicado. |
| `RF-DS-003` | Envelope v1 inválido, incluindo expectativa repetida para a mesma regra. |
| `RF-DS-004` | Versão numérica não suportada em envelope legível. |
| `RF-DS-005` | `rule_ref` inválido. |
| `RF-DS-006` | Linha acima do limite de bytes. |
| `RF-DS-007` | Arquivo vazio. |
| `RF-DS-008` | Profundidade JSON acima do limite do parser. |
| `RF-DS-009` | `event` não é um objeto. |
| `RF-DS-010` | Uma expectativa aponta para uma regra não carregada (aviso da CLI durante a avaliação). |
| `RF-DS-012` | Arquivo acima do limite de bytes. |
| `RF-DS-013` | Arquivo acima do limite de linhas. |
| `RF-DS-014` | Falha de I/O. |
| `RF-DS-015` | Caminho incompatível com a operação de descoberta ou leitura. |
