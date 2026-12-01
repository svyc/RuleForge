# Contrato do adapter RSigma

O RuleForge usa o RSigma como biblioteca, pinado em `rsigma-parser = "=0.28.0"` e `rsigma-eval = "=0.28.0"`. Toda interação com esses crates fica em `ruleforge-sigma`. Os fatos abaixo foram confirmados por compilação contra a versão pinada em `crates/ruleforge-sigma/tests/rsigma_contract.rs` (ver ADR-018).

## Parsing

- `rsigma_parser::parse_sigma_yaml(&str) -> Result<SigmaCollection, SigmaParserError>`.
- `SigmaCollection` tem `rules`, `correlations`, `filters` e `diagnostics`, com `has_errors()`, `errors()` e `warnings()`.
- `parse_sigma_yaml` **retorna `Ok` mesmo com documentos inválidos**: o documento é descartado e vira um `CollectionDiagnostic` de erro; o stream para no primeiro erro de sintaxe YAML. O adapter trata `Ok` com `has_errors()` como parse parcial.
- `SigmaRule` expõe `title: String`, `id: Option<String>`, `level: Option<Level>` e `detection`. `Level` usa `as_str()` (`informational`…`critical`).
- O parser valida semanticamente as `condition` (referência desconhecida ⇒ erro e regra descartada), então a maioria das regras inválidas é rejeitada já no parse.

## Avaliação

- `rsigma_eval::Engine<L = LogSourceExtractor>`: `new()`, `add_rule`, `add_rules` (recompila o índice uma vez) e `add_collection`.
- `engine.evaluate<E: Event>(&self, &E) -> Vec<EvaluationResult>` retorna resultados **owned**, sem emprestar o evento.
- `EvaluationResult.header: RuleHeader` com `rule_title: String`, `rule_id: Option<String>` e `level: Option<Level>`. `as_detection()` expõe `DetectionBody.matched_fields: Vec<FieldMatch>`, com `FieldMatch { field, value }`.
- `JsonEvent::borrow(&Value)` cria um evento zero-copy; o engine padrão é `Send + Sync + 'static`.

## Adapter RuleForge

- `load_rules`/`load_rules_from_paths` descobrem e validam as regras, devolvendo um `RuleLoad` com `SigmaRuleRef` (por regra de detecção), `diagnostics` e `correlation_count`.
- Diagnósticos estáveis: `RF-RU-001` (`id` duplicado), `RF-RU-002` (erro de parse/validação), `RF-RU-003` (placeholder `%…%`), `RF-RU-005` (arquivo acima do limite), `RF-RU-011` (aviso do parser) e `correlation_not_evaluated`/`filter_not_evaluated`. Regras sem `id` ganham o slug do arquivo como `rule_ref` e o motor devolve essa referência em `rule_id`.
- `RsigmaEngine::build` compila as regras e `evaluate` normaliza para `EvaluationOutcome { rule_ref, event_id, outcome }`, com `Outcome::{Match { evidence }, NoMatch, EvaluationError}`. O `EvaluationError` fica reservado para as fases seguintes.
- `rule_hash` é o BLAKE3 dos bytes originais do arquivo da regra; `ENGINE_VERSION` é `"rsigma 0.28.0"`.
- A suíte de semântica (`crates/ruleforge-sigma/tests/semantics.rs`) comprova os modificadores núcleo e exóticos contra a especificação; nenhuma divergência do motor foi encontrada.

## Limitações

- Regras de correlação são parseadas mas **não avaliadas** no MVP (diagnóstico `correlation_not_evaluated`).
- Regras de filtro são parseadas mas **não aplicadas** no MVP (diagnóstico `filter_not_evaluated`); o engine de detecção não injeta exclusões de filtro.
- Placeholders `%…%` são rejeitados com `RF-RU-003` (sem pipelines no MVP). A detecção de placeholder é textual sobre o arquivo, não por AST.
- `chrono` (transitivo do `rsigma-eval`) está marcado como sem manutenção — ver ADR-026.
