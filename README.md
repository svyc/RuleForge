# RuleForge

O RuleForge é uma ferramenta de linha de comando para **testar regras Sigma antes de colocá-las em produção**. Ele executa as regras sobre eventos JSONL com expectativas declaradas, mede acertos e erros por regra e mostra quais eventos mudaram de resultado entre duas versões.

Por exemplo, uma mudança pode remover um falso positivo e, ao mesmo tempo, perder uma detecção conhecida. O RuleForge identifica os dois eventos e pode reprovar a mudança com um código de saída que seu pipeline de CI consegue interpretar.

## Compilar

Com [Rustup](https://rustup.rs/) instalado, execute na raiz do repositório:

```sh
cargo build --release --locked -p ruleforge-cli
./target/release/ruleforge --version
```

O projeto fixa o Rust **1.97.1** em [`rust-toolchain.toml`](rust-toolchain.toml). Os exemplos usam um shell compatível com POSIX; no Windows, o binário compilado é `target\release\ruleforge.exe`.

## Testar uma mudança de regra

O repositório inclui duas versões da mesma regra Sigma e [dez eventos sintéticos](docs/examples/datasets/process_creation_demo.jsonl). Rode os comandos abaixo na raiz do repositório:

```sh
rf=./target/release/ruleforge
v1=docs/examples/rules/whoami_v1.yml
v2=docs/examples/rules/whoami_v2.yml
dataset=docs/examples/datasets/process_creation_demo.jsonl
out=reports/demo
mkdir -p "$out"

# 1. Valide a regra candidata e o dataset.
"$rf" validate --rules "$v2"
"$rf" dataset check --dataset "$dataset"

# 2. Registre o resultado da regra de referência.
"$rf" baseline create --rules "$v1" --dataset "$dataset" -o "$out/baseline.json"

# 3. Compare a regra candidata e gere os relatórios.
"$rf" test --rules "$v2" --dataset "$dataset" \
  --baseline "$out/baseline.json" --report-dir "$out"
```

**O último comando termina com código `1` de propósito.** A versão nova deixou de alertar em `evt-007`, onde o alerta era indevido (`noise_removed`), mas também deixou de alertar em `evt-004`, onde era esperado (`detection_lost`). O gate padrão `fail_on_new_fn` reprova essa perda de detecção.

| Resultado | Regra original | Regra candidata |
|---|---:|---:|
| Verdadeiros positivos (TP) | 5 | 4 |
| Falsos positivos (FP) | 2 | 1 |
| Verdadeiros negativos (TN) | 2 | 3 |
| Falsos negativos (FN) | 0 | 1 |
| Recall: proporção de alertas esperados que ocorreram | 100% | 80% |

Abra `reports/demo/report.md` para ler a matriz, os eventos que mudaram e os resultados dos gates. Para automação, use `reports/demo/report.json`. Veja também o [cenário comentado](docs/examples/EXECUTION_EXAMPLE.md) e o [relatório de exemplo](docs/examples/outputs/test_v2_report.md).

### Investigar falsos positivos

Use os mesmos caminhos do exemplo anterior para comparar a referência e uma candidata preparada pelo time:

```sh
"$rf" fp analyze --rules "$v1" --dataset "$dataset" --candidate "$v2" \
  --format json > "$out/fp-analysis.json"
```

O relatório mostra a frequência dos campos em falsos e verdadeiros positivos, as duas matrizes e os IDs afetados. Sem `--format json`, a saída é Markdown. Em CI, mantenha os valores brutos fora do relatório; `--include-values` os inclui explicitamente para análise local. Consulte o [guia de análise e integração](docs/fp-analysis.md) para ver o contrato JSON e como reproduzir o teste com regras oficiais da SigmaHQ.

## Usar suas regras e eventos

`--rules` aceita um arquivo `.yml`/`.yaml` ou um diretório de regras, percorrido recursivamente. `--dataset` recebe um único arquivo `.jsonl` ou `.ndjson`, com um objeto por linha. Exemplo de linha:

```json
{"schema_version":1,"event_id":"evt-001","event":{"CommandLine":"whoami"},"labels":{"classification":"unknown"},"expectations":[{"rule_ref":"49e1f2c3-8a9b-4c1d-9e2f-0123456789ab","applicable":true,"expected":"match"}]}
```

- `event` contém os campos que a regra Sigma consulta. Use um `event_id` único por linha.
- Em `expectations`, `rule_ref` é o `id` da regra Sigma ou, para regras sem `id`, o slug derivado do nome do arquivo. `match` indica que se espera um alerta; `no_match`, que se espera silêncio.
- Sem expectativa para a regra, com `applicable: false` ou com `expected: "unknown"`, o par regra–evento fica fora da matriz. `labels.classification` descreve o evento e não substitui a expectativa por regra. Quando uma métrica não pode ser calculada, o JSON informa o motivo em `reason` sem atribuir um valor numérico.

Para comparar versões, preserve o `rule_ref` e passe cada versão separadamente em `--rules`. Use o mesmo dataset para capturar e comparar a baseline: a CLI verifica o hash BLAKE3 dos bytes do arquivo, inclusive das expectativas. Se o dataset mudar, crie outra baseline **com a regra de referência** antes de comparar a candidata. A comparação exige ao menos uma regra em comum e calcula regressão apenas para as regras presentes nos dois conjuntos.

## Referência da CLI

| Comando | Quando usar |
|---|---|
| `validate --rules <caminho>` | Verificar se os arquivos contêm regras Sigma válidas e ver os diagnósticos de ingestão. |
| `dataset check --dataset <arquivo>` | Conferir o formato JSONL e a unicidade de `event_id`. |
| `eval --rules <caminho> --dataset <arquivo>` | Inspecionar o resultado de cada par regra–evento no terminal. |
| `test --rules <caminho> --dataset <arquivo> [--baseline <arquivo>] [--report-dir <diretório>]` | Gerar matriz e métricas por regra. Com `--baseline`, acrescenta deltas e gates. A saída padrão é `reports/`. |
| `baseline create --rules <caminho> --dataset <arquivo> -o <arquivo>` | Salvar os resultados de referência, as métricas e os hashes dos insumos. |
| `baseline check --rules <caminho> --dataset <arquivo> --baseline <arquivo>` | Ver a comparação e os gates no terminal, sem gravar relatórios. |
| `fp analyze --rules <caminho> --dataset <arquivo> [--candidate <caminho>] [--format markdown\|json]` | Investigar falsos positivos e medir o impacto de uma candidata. Retorna `0` se a análise for produzida; o gate continua em `test --baseline` ou `baseline check`. |

Use `./target/release/ruleforge <comando> --help` para ver os argumentos. Para controlar um job de CI, trate os códigos de saída da CLI:

| Código | Significado |
|---:|---|
| `0` | Comando concluído; pode haver avisos. |
| `1` | Um ou mais gates de regressão reprovaram. `test` ainda grava os relatórios. |
| `2` | Erro de uso, nos arquivos de entrada ou de acesso a arquivos. Com erros recuperáveis de regra ou dataset, `test` grava um relatório parcial, sem comparar a baseline. |
| `3` | Erro interno. |

Durante a avaliação, `RF-DS-010` avisa no terminal que uma expectativa aponta para uma regra que não foi carregada. `dataset check` valida apenas o arquivo JSONL; não carrega regras.

### Configuração de gates

Passe o arquivo explicitamente com `--config ruleforge.json`. Os campos omitidos herdam os padrões; sem a opção, a CLI usa apenas os padrões internos. Este exemplo ajusta a queda máxima de recall para 5 pontos percentuais:

```json
{
  "gates": {
    "max_recall_drop_pct": 5
  }
}
```

| Gate | Padrão | Efeito na comparação |
|---|---|---|
| `fail_on_new_fn` | `true` | Reprova se um alerta esperado que ocorria na baseline deixar de ocorrer. |
| `warn_on_new_fp` | `true` | Avisa se surgir um falso positivo. O aviso, sozinho, não reprova. |
| `max_recall_drop_pct` | `null` | Desativado por padrão. Um número de `0` a `100` reprova quedas **acima** do limite, em pontos percentuais, quando há recall calculável nas duas versões. |
| `fail_on_evaluation_error` | `true` | Reservado para novos erros por par regra–evento. O adapter atual do RSigma não emite esse tipo de erro. |

O bloco opcional `limits` aceita `max_rule_file_bytes`, `max_event_line_bytes`, `max_events_per_dataset` e `max_rules`. Os padrões são 1 MiB por arquivo de regra, 1 MiB por linha, 1.000.000 de linhas e 100.000 regras. O tamanho total do dataset é limitado a 1 GiB na CLI.

## Escopo e limitações

A avaliação é local e usa o [RSigma 0.28.0](https://github.com/timescale/rsigma) para interpretar regras Sigma de detecção. Regras de correlação são diagnosticadas e não avaliadas; documentos Sigma de filtro não são aplicados; placeholders são rejeitados. Uma regra removida de um conjunto que ainda tem outras regras em comum não é contada como regressão.

Regras externas compatíveis podem ser lidas do disco sem conversão do YAML. Normalize os campos da telemetria para os nomes usados pelas regras e rotule as expectativas por regra. O RuleForge não replica pipelines de conversão ou mapeamentos específicos de um SIEM.

Os resultados descrevem o comportamento das regras **sobre os eventos fornecidos**, no motor indicado. A qualidade das expectativas e a representatividade do dataset determinam o que se pode concluir sobre a mudança.

## Documentação e suporte

- [Contrato do dataset JSONL v1](docs/dataset-v1.md) — campos, limites e códigos de diagnóstico.
- [Cenário de regressão completo](docs/examples/EXECUTION_EXAMPLE.md) — insumos, resultados por evento e cálculo das métricas.
- [Arquitetura](ARCHITECTURE.md) e [contrato do RSigma](docs/rsigma-contract.md) — organização do workspace e semântica de avaliação.
- [Estratégia de testes](TESTING_STRATEGY.md) — testes de contrato e casos de referência. Para rodar a suíte localmente: `cargo test --locked --workspace`.

Para relatar um problema, use as [issues do repositório](https://github.com/svyc/RuleForge/issues) mantido por [@svyc](https://github.com/svyc). Inclua a versão da CLI, o comando executado e os diagnósticos relevantes.

## Licença

A licença do projeto está pendente de definição. Consulte [`LICENSE`](LICENSE).
