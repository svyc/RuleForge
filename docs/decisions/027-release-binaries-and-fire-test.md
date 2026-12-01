# ADR-027 — Binários publicados e teste de fogo SigmaHQ

**Status:** aceita para implementação da release.

## Decisão solicitada

Produzir artefatos executáveis de Linux e Windows em GitHub Releases para cada tag, sem exigir Rust no usuário final. Publicar checksum BLAKE3/SHA-256 e adicionar instruções de download e verificação.

Executar um teste de fogo controlado com algumas dezenas de regras SigmaHQ reais e eventos públicos/sintéticos representativos. O teste mede apenas compatibilidade de parsing/avaliação e evidências por evento; não declara precisão em produção.

## Fontes e limites

- Binários: targets mínimos `x86_64-unknown-linux-gnu` e `x86_64-pc-windows-msvc`.
- Releases apenas em tags que seguem semver e no workflow protegido `release.yml`.
- Não publicar regras externas em código-fonte sem registrar revisão da licença e SHA da revisão pinada.
- Não anexar arquivos de telemetria reais ou dados privados.
- Não alegar cobertura completa da SigmaHQ ou eficácia em ambientes não testados.

## Integração

O workflow cria os artefatos por `cargo build --locked --release --target`, compacta com nomes estáveis, calcula SHA-256, valida `--help` e o teste didático no binário Linux e executa `cargo test` no Windows. O release usa `softprops/action-gh-release` com versões semver, checksum e `GITHUB_TOKEN` próprio.

## Teste de fogo

Para demonstrar compatibilidade real:

1. Pin da revisão `ddf1d4f87fd283513ac1dbf7e178c8a4064047df` e SHA-256 dos arquivos YAML selecionados.
2. Seleção de uma classe curta de regras em processo criação Windows/Linux, com dados sintéticos independentes que cobrem os campos usados pelas regras.
3. `validate --rules <diretório>`: todas as regras selecionadas devem parsear sem placeholder expandido; variáveis literais como `%SystemRoot%` não podem reprovar a regra.
4. `test --dataset <dataset>`: a comparação precisa reportar TP/FP/TN/FN e IDs esperados por evento. Nenhum valor de acurácia em produção é inferido.
5. A suíte registra quantas regras foram carregadas, quantas foram diagnosticadas e quais erros materiais impediram avaliação.

## Publicação

Uma tag `vX.Y.Z` gera uma release. A `main` continua protegida e as mudanças passam por PR/CI. O release não é substituto de um canal de distribuição de pacotes; o primeiro alvo é Windows/Linux direto.
