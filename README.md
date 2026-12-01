# RuleForge

**Validação e regressão de regras Sigma com evidência por evento.**

RuleForge é uma CLI Rust local para equipes de detecção que precisam avaliar uma regra contra dados rotulados, preservar uma baseline e impedir que alterações reintroduzam falsos negativos ou ruído não verificado.

A ferramenta combina:

- matriz de confusão por regra;
- expectativas por `(rule_ref, event_id)`;
- comparação entre versões com deltas por evento;
- baselines com hashes BLAKE3 dos insumos;
- gates configuráveis para CI/CD;
- análises de falso positivo sem editar as regras;
- relatórios em terminal, Markdown e JSON.

O motor de parsing e avaliação é o **RSigma 0.28.0**. RuleForge não substitui esse motor: ele fornece os contratos de dados, a matriz de confusão, a comparação A/B e os artefatos destinados à automação.

## Por que usar

Uma alteração de uma regra pode melhorar a precisão e ainda assim perder uma detecção conhecida. A contagem de recall pode ficar abaixo do limiar ou não revelar qual evento mudou.

```text
v1: TP=5 FP=2 TN=2 FN=0 recall=1.0
v2: TP=4 FP=1 TN=3 FN=1 recall=0.8

changed:
  evt-004: detection_lost
  evt-007: noise_removed

gate fail_on_new_fn: FAIL
exit code: 1
```

Esse resultado permite uma decisão revisada por humano. A ferramenta não declara uma versão como universalmente melhor nem transforma o dataset em prova de eficácia em produção.

## Instalação

### Binários prontos

Cada tag `vX.Y.Z` publica:

- `ruleforge-{version}-x86_64-linux.tar.gz`;
- `ruleforge-{version}-x86_64-windows.zip`;
- `SHA256SUMS.txt` com os hashes dos arquivos.

Baixe os arquivos na página da [release correspondente](https://github.com/svyc/RuleForge/releases). Linux:

```sh
VERSION=1.1.2
BASE="https://github.com/svyc/RuleForge/releases/download/v${VERSION}"
curl -LO "${BASE}/ruleforge-${VERSION}-x86_64-linux.tar.gz"
curl -LO "${BASE}/SHA256SUMS.txt"
sha256sum --ignore-missing -c SHA256SUMS.txt
tar -xzf "ruleforge-${VERSION}-x86_64-linux.tar.gz"
mkdir -p ~/.local/bin
cp "ruleforge-${VERSION}-x86_64-linux/ruleforge" ~/.local/bin/ruleforge
chmod +x ~/.local/bin/ruleforge
~/.local/bin/ruleforge --version
```

Windows PowerShell:

```powershell
$Version = "1.1.2"
$Base = "https://github.com/svyc/RuleForge/releases/download/v$Version"
Invoke-WebRequest "$Base/ruleforge-$Version-x86_64-windows.zip" -OutFile "ruleforge-$Version-x86_64-windows.zip"
Invoke-WebRequest "$Base/SHA256SUMS.txt" -OutFile SHA256SUMS.txt
Get-FileHash ".\ruleforge-$Version-x86_64-windows.zip" -Algorithm SHA256
Expand-Archive -Path ".\ruleforge-$Version-x86_64-windows.zip" -DestinationPath .\ruleforge
.\ruleforge\ruleforge.exe --version
```

Compare o hash exibido com a linha do arquivo em `SHA256SUMS.txt`. Se o SmartScreen bloquear o arquivo, não execute uma variante alterada sem verificar o checksum publicado. Os binários não exigem Rust instalado.

### Compilar do código-fonte

Requer Rust 1.97.1, selecionado pelo repositório:

```sh
rustup show active-toolchain
cargo build --release --locked -p ruleforge-cli
./target/release/ruleforge --help
```

O binário local fica em `target/release/ruleforge`. No Windows PowerShell, use `target\release\ruleforge.exe`.

## Começar em três minutos

Todos os arquivos abaixo vêm no repositório. Execute a partir da raiz do clone.

### 1. Validar uma referência

```sh
./target/release/ruleforge validate \
  --rules docs/examples/rules/whoami_v1.yml

./target/release/ruleforge dataset check \
  --dataset docs/examples/datasets/process_creation_demo.jsonl
```

### 2. Avaliar sem baseline

```sh
mkdir -p reports/reference

./target/release/ruleforge test \
  --rules docs/examples/rules/whoami_v1.yml \
  --dataset docs/examples/datasets/process_creation_demo.jsonl \
  --report-dir reports/reference
```

Saída esperada:

```text
Suspicious Whoami Execution (49e1f2c3-8a9b-4c1d-9e2f-0123456789ab)
  TP=5 FP=2 TN=2 FN=0 errors=0 excluded=1
  precision=0.7142857142857143 recall=1 f1=0.8333333333333334 fpr=0.5 accuracy=0.7777777777777778
exit code: 0
```

### 3. Capturar uma baseline

```sh
mkdir -p reports/regression

./target/release/ruleforge baseline create \
  --rules docs/examples/rules/whoami_v1.yml \
  --dataset docs/examples/datasets/process_creation_demo.jsonl \
  -o reports/regression/baseline.json
```

### 4. Testar uma candidata

Use uma regra diferente no mesmo dataset. O código `1` é o resultado esperado do exemplo.

```sh
./target/release/ruleforge test \
  --rules docs/examples/rules/whoami_v2.yml \
  --dataset docs/examples/datasets/process_creation_demo.jsonl \
  --baseline reports/regression/baseline.json \
  --report-dir reports/regression/candidate
```

Para este fixture:

- `evt-004`: `detection_lost`;
- `evt-007`: `noise_removed`;
- recall: `1.0 → 0.8`;
- gate `fail_on_new_fn`: falha;
- código: `1`.

A comparação pode usar a baseline já presente no repositório:

```sh
./target/release/ruleforge test \
  --rules docs/examples/rules/whoami_v2.yml \
  --dataset docs/examples/datasets/process_creation_demo.jsonl \
  --baseline docs/examples/outputs/baseline_v1.json \
  --report-dir reports/regression/checkin
```

## Análise de falsos positivos

`fp analyze` mostra quais campos contribuem para matches esperados e indevidos e reexecuta uma candidata sobre o mesmo dataset.

```sh
./target/release/ruleforge fp analyze \
  --rules docs/examples/rules/whoami_v1.yml \
  --candidate docs/examples/rules/whoami_v2.yml \
  --dataset docs/examples/datasets/process_creation_demo.jsonl \
  --format json > reports/fp-analysis.json

./target/release/ruleforge fp analyze \
  --rules docs/examples/rules/whoami_v1.yml \
  --dataset docs/examples/datasets/process_creation_demo.jsonl
```

O primeiro comando cria JSON para automação. O segundo imprime Markdown no terminal. `--include-values` inclui valores observados em matches e deve ser usado apenas em ambientes autorizados.

O resultado padrão não é uma recomendação automática de excluir um campo. O analista revisa a evidência, prepara uma candidata ou usa o `rule tune` do RSigma por conta própria e valida tudo novamente com `test --baseline`.

## Dataset

Cada linha usa o esquema JSONL v1:

```json
{
  "schema_version": 1,
  "event_id": "evt-001",
  "event": { "CommandLine": "whoami" },
  "labels": { "classification": "unknown" },
  "expectations": [
    {
      "rule_ref": "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab",
      "applicable": true,
      "expected": "match"
    }
  ]
}
```

`labels.classification` é contexto global. Ela não substitui `expectations`; os pares são classificados separadamente por `rule_ref`.

- `expected: match`: uma detecção é esperada;
- `expected: no_match`: silêncio é esperado;
- `expected: unknown`: o par não entra na matriz;
- `applicable: false`: o par não entra na matriz;
- sem entrada: o par fica excluído.

Consulte [docs/dataset-v1.md](docs/dataset-v1.md) para limites, códigos `RF-DS-*` e regras de leitura determinística.

## Comandos

| Comando | Função |
|---|---|
| `validate --rules <entrada>` | valida regras Sigma e diagnostica duplicatas, placeholders e construções não avaliadas; |
| `dataset check --dataset <arquivo>` | valida o envelope JSONL v1 e os IDs; |
| `test --rules <entrada> --dataset <arquivo>` | avalia pares e gera matriz, métricas e relatórios; |
| `test --baseline <arquivo>` | acrescenta regressão por evento e gates; |
| `baseline create --rules <entrada> --dataset <arquivo> -o <arquivo>` | registra os outcomes e hashes dos insumos; |
| `baseline check --rules <entrada> --dataset <arquivo> --baseline <arquivo>` | compara a execução atual com a baseline no terminal; |
| `fp analyze --rules <entrada> --dataset <arquivo> [--candidate <entrada>]` | agrega evidências e reexecuta uma candidata sem alterar regras. |

Opções comuns:

- `--config ruleforge.json` usa uma configuração explícita;
- `--report-dir reports` define a saída de `test`;
- `--format json|markdown` muda a saída de `fp analyze`;
- `--include-values` revela valores observados em `fp analyze`.

Use `./target/release/ruleforge <comando> --help` para a referência completa.

## Códigos de saída

| Código | Significado |
|---:|---|
| `0` | sucesso ou análise produzida sem gate reprovado; |
| `1` | gate de qualidade reprovado em `test --baseline` ou `baseline check`; |
| `2` | argumento ou entrada inválida, regra/dataset não utilizável ou baseline incompatível; |
| `3` | erro interno ou falha de I/O, inclusive falha ao publicar stdout/relatórios. |

A falha parcial recuperável é visível nos artefatos: `test` grava um relatório parcial e retorna `2`; `fp analyze` não publica JSON de comparação quando o conjunto não é integralmente avaliável.

## Configuração

Exemplo mínimo em `ruleforge.json`:

```json
{
  "gates": {
    "fail_on_new_fn": true,
    "fail_on_evaluation_error": true,
    "warn_on_new_fp": true,
    "max_recall_drop_pct": 5
  }
}
```

Os gates padrão são uma política explícita do projeto:

- `fail_on_new_fn: true`: reprova detecções esperadas que desapareceram;
- `fail_on_evaluation_error: true`: reservado para futuros erros por evento;
- `warn_on_new_fp: true`: informa novos falsos positivos sem reprovar sozinho;
- `max_recall_drop_pct: null` ou um número: reprova uma queda de recall acima do limite, em pontos percentuais.

Limites opcionais:

```json
{
  "limits": {
    "max_rule_file_bytes": 1048576,
    "max_event_line_bytes": 1048576,
    "max_events_per_dataset": 1000000,
    "max_rules": 100000
  }
}
```

Os campos omitidos usam os padrões internos.

## Integração em CI/CD

O modelo de integração recomendado é:

1. baixar ou resolver a versão das regras;
2. validar o dataset e as expectativas;
3. executar `test --baseline` no mesmo ambiente e com o mesmo dataset;
4. publicar `report.json` e `report.md` como artefatos;
5. tratar código `1` como merge bloqueado;
6. tratar código `2` como falha de entrada;
7. manter a aprovação humana para qualquer mudança de tuning.

O projeto já inclui um smoke test em `.github/workflows/ci.yml`. Para repetir a validação curta com três regras públicas fixadas da SigmaHQ:

```sh
bash scripts/check-sigmahq.sh ./target/release/ruleforge
```

Esse teste usa uma revisão fixa e hashes dos arquivos. Ele prova a semântica sobre dados sintéticos; não mede eficácia em produção.

O teste de fogo ampliado baixa até 30 regras públicas de processo do SigmaHQ e avalia um evento sintético benigno:

```sh
bash scripts/check-sigmahq-fire.sh ./target/release/ruleforge
```

Ele registra regras carregadas e diagnósticos. Não declara recall, precisão ou cobertura global.

## Regras de terceiros

A CLI lê arquivos Sigma locais compatíveis com o RSigma e não exige conversão antes da execução. Para usar uma coleção comunitária:

```sh
./target/release/ruleforge validate --rules ./sigma-rules

./target/release/ruleforge fp analyze \
  --rules ./sigma-rules \
  --dataset ./events.jsonl \
  --format json > reports/fp-analysis.json
```

Normalize os campos do seu SIEM para os nomes usados pela regra. O formato de eventos não é convertido automaticamente. Correlações, filtros Sigma separados e placeholders não são aplicados no MVP e produzem diagnósticos explícitos.

## Arquitetura

```text
ruleforge-cli
  orquestra entradas, artefatos e códigos de saída

ruleforge-sigma
  contém os tipos e chamadas ao RSigma 0.28.0

ruleforge-core
  valida dados, calcula matrizes, métricas e regressão

ruleforge-report
  renderiza terminal, Markdown e JSON
```

Detalhes:

- [Arquitetura](ARCHITECTURE.md);
- [Contrato JSONL](docs/dataset-v1.md);
- [Contrato do adapter RSigma](docs/rsigma-contract.md);
- [Análise de falsos positivos](docs/fp-analysis.md);
- [Cenário didático](docs/examples/EXECUTION_EXAMPLE.md);
- [Estratégia de testes](TESTING_STRATEGY.md);
- [Teste de fogo com regras SigmaHQ públicas](docs/sigmahq-fire-test.md);
- [ADR-019](docs/decisions/019-false-positive-analysis.md).

## Desenvolvimento

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --all-targets
cargo deny --locked --all-features check
```

O projeto usa Edition 2024, MSRV 1.97.1 e `Cargo.lock` versionado.

## Licença

Distribuído sob a licença **MIT**. Consulte [`LICENSE`](LICENSE). Isso permite usar, modificar, distribuir e integrar o software comercialmente, mantendo o aviso de copyright e a licença.

## Contribuir e segurança

Contribuições seguem [`CONTRIBUTING.md`](CONTRIBUTING.md) e o [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md). Vulnerabilidades devem ser reportadas pelo canal privado de Security Advisories descrito em [`SECURITY.md`](SECURITY.md), não por issue pública.
