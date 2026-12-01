# RuleForge

RuleForge é uma CLI de QA e teste de regressão para regras Sigma. As Fases 1–2 entregaram o domínio/datasets (`ruleforge-core`) e o adapter do motor RSigma (`ruleforge-sigma`); a **Fase 3** adicionou a suíte de semântica dos modificadores Sigma e o comando `ruleforge eval --rules … --dataset …`. Métricas, regressão e `test` ainda são planejados.

## Mapa dos documentos

| Ordem sugerida de leitura | Arquivo | Conteúdo |
|---|---|---|
| 1 | [SCOPE.md](SCOPE.md) | Escopo fechado do MVP; correção central do modelo de métricas (expectativas por regra/evento); critérios de aceite verificáveis |
| 2 | [AGENTS.md](AGENTS.md) | Instruções permanentes para agentes (enxuto): regras de desenvolvimento, fronteiras, validação, honestidade de comandos |
| 3 | [ARCHITECTURE.md](ARCHITECTURE.md) | 4 crates, diagramas (componentes + sequência), contratos (dataset, matriz, baseline, relatórios, CLI), memória, erros, concorrência |
| 4 | [TESTING_STRATEGY.md](TESTING_STRATEGY.md) | Casos de teste, verificação aritmética manual, propriedades, determinismo e limites |
| 5 | [docs/examples/](docs/examples/EXECUTION_EXAMPLE.md) | Cenário didático do MVP: regra v1/v2, dataset sintético, baseline, matriz, regressão e gates |
| 6 | [Contrato de datasets v1](docs/dataset-v1.md) | Envelope, semântica das expectativas, limites e diagnósticos |
| 7 | [Contrato do adapter RSigma](docs/rsigma-contract.md) | API real da versão pinada, adapter, normalização e limitações |

## Desenvolvimento

- Com `rustup`, o arquivo `rust-toolchain.toml` seleciona Rust **1.97.1** (MSRV), com `rustfmt` e Clippy. Rode `cargo build --workspace --locked` e veja as verificações locais em [AGENTS.md](AGENTS.md).
- Abra PRs de `feature/*`, `fix/*` ou `docs/*` para `develop`; promova alterações de `develop` para `main` por PR. Use squash nas branches de trabalho e rebase na promoção quando for necessário preservar os commits de integração.
- O plano de implementação, os ADRs e a estratégia do OpenCode são documentos internos; a configuração pessoal do OpenCode também fica fora do Git.

## Decisões de fundo em uma linha

- Motor Sigma = **RSigma 0.28.0** (Timescale, MIT) **como biblioteca**, isolado em `ruleforge-sigma` — não reimplementamos parser/evaluator (ADR-003). Workspace com 4 crates: `ruleforge-core`, `ruleforge-sigma`, `ruleforge-report`, `ruleforge-cli`.
- O RSigma 0.28.0 **já traz** lint (catálogo da tag: 91 checks emitidas + 1 reservada), `rule backtest` (expectativas de contagem por regra + JSON/JUnit + CI), `rule test`, `rule tune`, `rule scorecard`, `rule coverage` e a action `timescale/rsigma-action@v1` — nada disso é replicado (verificação 2026-11-30 na tag exata; ADR-003/ADR-023).
- Diferencial do produto = QA complementar sobre o motor: **ground truth por par (rule_id, event_id)**, **matriz de confusão por regra** com denominadores explícitos e métricas null-aware, **comparação A/B entre versões com delta por evento**, gates de regressão sobre esses deltas, **rastreabilidade por hashes** (regras/datasets/config/motor) e **evidências reproduzíveis byte a byte**.
- MVP = Fases 0–5; sem banco, sem HTTP, sem Tokio, sem paralelismo, sem tuning automático (ADRs 007–015).
