---
name: rust-quality
description: Use when editing Rust or Cargo files in RuleForge or checking the Rust gate before a commit.
---

# Validação Rust no RuleForge

Rode na raiz do workspace. `rust-toolchain.toml` seleciona o MSRV; confira com `rustc --version` em vez de assumir que o `stable` da máquina é o mesmo.

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --all-targets
cargo deny --locked --all-features check
```

Se `--locked` falhar, confira se a tarefa exige uma mudança de dependências antes de regenerar `Cargo.lock`. Compare a falha com os critérios da fase e reporte o resultado de cada verificação executada.

Consulte [AGENTS.md](../../../AGENTS.md) para os limites entre crates, as convenções de erros e os testes focados.
