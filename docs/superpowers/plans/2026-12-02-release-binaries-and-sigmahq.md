# Binários de release e teste SigmaHQ

> **Para agentic workers:** planeja e implementa em um branch protegido. Substitua placeholders por valores exatos já verificados; não publique dados externos privados.

**Goal:** publicar Linux/Windows a cada tag e executar um teste controlado em algumas dezenas de regras SigmaHQ reais.

**Architecture:** GitHub Actions compila os targets no mesmo código do PR, gera checksums e creates uma Release. Os testes SigmaHQ ficam em fixtures sintéticas versionadas e em um script que baixa uma revisão pinada para smoke.

**Tech Stack:** Cargo/Rust 1.97.1, GitHub Actions, tar.gz/zip, SHA-256, RSigma 0.28.0.

## Task 1: ADR e contrato

- [x] **Step 1:** adicionar ADR-027 com targets, revisão, checksum e limites do teste.
- [x] **Step 2:** adicionar seção de release ao README: download, unzip, SHA-256 e Windows SmartScreen.

**Expected:** ADR linkado e README com um bloco de download por versão.

## Task 2: Workflow de releases

Files: `.github/workflows/release.yml`, `scripts/package-release.sh`.

- [x] **Step 1:** adicionar `scripts/check-release-workflow.sh` para verificar targets, checksum e GitHub Release no contrato local.
- [x] **Step 2:** implementar workflow em `push: tags: v*.*.*`.
- [x] **Step 3:** definir targets `x86_64-unknown-linux-gnu` e `x86_64-pc-windows-msvc` com `--locked`.
- [x] **Step 4:** anexar archives, `SHA256SUMS.txt`, `README.md` e `LICENSE`.
- [x] **Step 5:** validar a CLI Linux local e gerar SHA-256 pelo packager.

**Expected:** artefatos e checksums presentes em uma tag sintética de pré-teste.

## Task 3: Teste de fogo SigmaHQ

Files: `scripts/check-sigmahq.sh`, `docs/examples/datasets/sigmahq_fire.jsonl`, docs do resultado.

- [x] **Step 1:** pin da revisão `ddf1d4f87fd283513ac1dbf7e178c8a4064047df` e arquivos públicos selecionados.
- [x] **Step 2:** dataset sintético/derivado com Image/OriginalFileName/CommandLine e 30 regras reais selecionadas; nenhuma métrica global de produção é inferida.
- [x] **Step 3:** validar todas as regras e registrar carregamento/diagnósticos.
- [x] **Step 4:** executar `test` sobre o evento benigno e preservar o relatório por regra sem claims de precisão.
- [x] **Step 5:** publicar o relatório em `docs/sigmahq-fire-test.md` e linkar no README.

**Expected:** resultado reproduzível: regras carregadas, diagnósticos, matrizes e IDs; bugs encontrados registrados com severidade.
