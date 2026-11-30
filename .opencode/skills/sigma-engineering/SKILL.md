---
name: sigma-engineering
description: Use when editing Sigma fixtures or working on rule parsing, validation, or evaluation in RuleForge.
---

# Sigma e RSigma no RuleForge

- Para a sintaxe de regras, consulte a especificação Sigma v2.1.0. Para tipos, campos e métodos, consulte a documentação e o código da tag RSigma `v0.28.0`, a versão aprovada para `rsigma-parser` e `rsigma-eval`. `main` upstream e snippets do plano não comprovam a API pinada.
- No início da Fase 2, compile o contrato de parse → registro → avaliação com a versão pinada e os acessos a ID, título e nível que o adapter realmente usará. Registre o resultado no ADR-018; até esse teste, a API no RuleForge permanece não verificada.
- Mantenha tipos RSigma dentro de `ruleforge-sigma`. O suporte avaliado no MVP é stateless; correlação e placeholders exigem diagnóstico estruturado. A [estratégia de testes](../../../TESTING_STRATEGY.md) §4 distingue o núcleo, casos exóticos e recursos fora do MVP.
- Para mudanças em fixtures, use [o cenário canônico](../../../docs/examples/EXECUTION_EXAMPLE.md) com eventos sintéticos. A expectativa por regra é independente da classificação global do evento.
