//! Motor RSigma: construção e avaliação normalizada em contrato interno.

use std::collections::HashMap;

use rsigma_eval::{
    Engine,
    event::{EventValue, JsonEvent},
};
use ruleforge_core::{
    model::DatasetEvent,
    outcome::{EvaluationOutcome, FieldHit, Outcome},
    rule::SigmaRuleRef,
};
use serde_json::Value;

use crate::{error::SigmaAdapterError, parse::RuleLoad};

/// Versão do motor usada, para rastreabilidade dos resultados.
pub const ENGINE_VERSION: &str = "rsigma 0.28.0";

/// Motor de avaliação de regras de detecção contra eventos.
pub struct RsigmaEngine {
    inner: Engine,
    rules: Vec<SigmaRuleRef>,
}

impl RsigmaEngine {
    /// Compila as regras de detecção de um [`RuleLoad`] em um motor.
    ///
    /// # Errors
    ///
    /// Retorna um erro estruturado se alguma regra não compilar no motor.
    pub fn build(load: &RuleLoad) -> Result<Self, SigmaAdapterError> {
        let mut inner = Engine::new();
        let errors = inner.add_rules(load.entries.iter().map(|entry| &entry.ast));
        if let Some((index, source)) = errors.into_iter().next() {
            let rule = load.entries[index].reference.rule_ref.as_str().to_owned();
            return Err(SigmaAdapterError::Compile {
                rule,
                source: Box::new(source),
            });
        }
        let rules = load
            .entries
            .iter()
            .map(|entry| entry.reference.clone())
            .collect();
        Ok(Self { inner, rules })
    }

    /// Versão do motor, para rastreabilidade.
    pub fn engine_version(&self) -> &'static str {
        ENGINE_VERSION
    }

    /// Regras carregadas, na ordem de compilação do motor.
    pub fn rules(&self) -> &[SigmaRuleRef] {
        &self.rules
    }

    /// Avalia um evento contra todas as regras carregadas.
    ///
    /// Retorna um [`EvaluationOutcome`] por regra, na ordem de compilação:
    /// `Match` com evidência por campo, ou `NoMatch`.
    pub fn evaluate(&self, event: &DatasetEvent) -> Vec<EvaluationOutcome> {
        let payload = Value::Object(event.event.clone());
        let borrowed = JsonEvent::borrow(&payload);
        let results = self.inner.evaluate(&borrowed);

        let mut matched: HashMap<&str, Vec<FieldHit>> = HashMap::new();
        for result in &results {
            // `parse.rs` garante `rule.id = Some(id|slug)` para toda regra
            // aceita, então o motor sempre emite `rule_id`. A ausência indica
            // um bug do adapter, nunca um veredito de no-match.
            let Some(rule_id) = result.header.rule_id.as_deref() else {
                debug_assert!(false, "engine returned a result without a rule_id");
                continue;
            };
            let evidence = result
                .as_detection()
                .map(|body| {
                    body.matched_fields
                        .iter()
                        .map(|field| field_hit(&payload, &field.field, &field.value))
                        .collect()
                })
                .unwrap_or_default();
            matched.entry(rule_id).or_insert(evidence);
        }

        self.rules
            .iter()
            .map(|rule| {
                let outcome = match matched.get(rule.rule_ref.as_str()) {
                    Some(evidence) => Outcome::Match {
                        evidence: evidence.clone(),
                    },
                    None => Outcome::NoMatch,
                };
                EvaluationOutcome {
                    rule_ref: rule.rule_ref.clone(),
                    event_id: event.event_id.clone(),
                    outcome,
                }
            })
            .collect()
    }
}

fn field_hit(payload: &Value, field: &str, reported: &Value) -> FieldHit {
    // O JsonEvent do RSigma procura primeiro uma chave literal. Caminhos com
    // arrays ou escapes podem representar vários valores; não adivinhe a origem.
    let original = payload.get(field).or_else(|| {
        if field.contains(['[', '\\']) {
            return None;
        }
        field
            .split('.')
            .try_fold(payload, |value, key| value.as_object()?.get(key))
    });
    let verified = original
        .filter(|value| *value == reported || EventValue::from(*value).to_json() == *reported);
    FieldHit {
        field: field.to_owned(),
        value: verified.unwrap_or(reported).clone(),
        value_is_normalized: verified.is_none(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rsigma_parser::parse_condition;
    use tempfile::tempdir;

    use super::{RsigmaEngine, field_hit};
    use crate::{RuleLimits, load_rules_from_paths};

    #[test]
    fn ambiguous_array_evidence_is_marked_as_normalized() {
        let payload = serde_json::json!({"rows": [{"Counter": 2}, {"Counter": 3}]});
        let reported = serde_json::json!([2, 3]);
        let hit = field_hit(&payload, "rows.Counter", &reported);
        assert_eq!(hit.value, reported);
        assert!(hit.value_is_normalized);
    }

    #[test]
    fn a_rule_that_parses_but_fails_to_compile_returns_a_structured_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ok.yml");
        fs::write(
            &path,
            "title: Ok\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: s\n",
        )
        .unwrap();
        let mut load = load_rules_from_paths(&[path], &RuleLimits::default()).unwrap();
        // Corrompe o AST após o parse para exercitar o caminho de erro de
        // compilação do motor, que o parser não alcança por já validar.
        load.entries[0].ast.detection.conditions = vec![parse_condition("missing").unwrap()];
        let error = match RsigmaEngine::build(&load) {
            Err(error) => error,
            Ok(_) => panic!("expected build to fail"),
        };
        assert!(error.to_string().contains("failed to compile"));
    }
}
