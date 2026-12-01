# Contribuindo com o RuleForge

Contribuições são bem-vindas. Este projeto é distribuído sob MIT e pretende aceitar correções, testes, documentação e melhorias compatíveis com o escopo fechado do MVP.

## Antes de começar

1. Leia `SCOPE.md`, `ARCHITECTURE.md`, `TESTING_STRATEGY.md` e `DECISIONS.md`.
2. Procure issues abertas antes de criar uma duplicata.
3. Para mudança de arquitetura ou fase pós-MVP, abra uma issue e proponha ADR antes de implementar.
4. Não envie regras, eventos ou relatórios contendo dados reais de produção.

## Configuração local

```sh
rustup show active-toolchain
cargo build --locked --release -p ruleforge-cli
```

O workspace exige Rust 1.97.1 e usa Edition 2024.

## Fluxo esperado

1. Fork o repositório público e crie uma branch a partir da branch atual de desenvolvimento. No clone local use `develop` se ela estiver presente no seu fork; caso não exista, use `main` e baseie o PR nele.
2. Escreva o teste que reproduz o comportamento antes da correção/feature.
3. Faça a menor mudança possível.
4. Rode todas as verificações da raiz:

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --all-targets
cargo deny --locked --all-features check
```

Use dados sintéticos, IDs estáveis e goldens commitados. Mudanças de schema exigem bump de versão, documentação e atualização de snapshots.

## Pull requests

- preencha o template de PR;
- vincule issue ou ADR;
- descreva o comportamento antes/depois;
- liste os comandos que passaram;
- não inclua `Co-Authored-By`, assinaturas de IA ou alterações fora do escopo;
- mantenha commits convencionais e sem palavras de fase como “Fase” na mensagem.

## Estilo

- regras de biblioteca usam `thiserror`; aplicação usa `anyhow`;
- não use `unwrap()`/`expect()` em produção sem justificativa de invariante;
- não adicione `unsafe` sem ADR, revisão e teste;
- não imprima segredos, tokens ou payloads de dataset;
- docs em português do Brasil; nomes e diagnósticos em inglês.

## Reportar vulnerabilidades

Use o formulário privado em **Security** do GitHub. Veja `SECURITY.md`; não abra issue pública para detalhes exploráveis.

## Código de conduta

Contribuições devem seguir `CODE_OF_CONDUCT.md`.
