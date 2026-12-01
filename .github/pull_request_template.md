## O que mudou

<!-- Descreva a mudança e vincule a issue ou ADR, se houver. -->

## Como foi validado

<!-- Liste os comandos executados e os resultados relevantes. -->

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo check --locked --workspace --all-targets`
- [ ] `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
- [ ] `cargo test --locked --workspace`
- [ ] `cargo test --locked --workspace --all-targets`
- [ ] `cargo deny --locked --all-features check`

## Contratos afetados

<!-- Informe versões de schema, baselines, CLI ou relatórios alteradas. -->

- [ ] Nenhum contrato foi alterado.
- [ ] Alteração documentada em `docs/` e coberta por teste/golden.

## Segurança e dados

- [ ] Nenhum segredo, dado real ou payload sensível foi incluído.
- [ ] Nenhum `unsafe` ou dependência nova foi introduzido sem justificativa.
