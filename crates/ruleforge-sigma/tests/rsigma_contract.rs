//! Gate ADR-018: contrato compilado contra os crates RSigma 0.28.0.

use rsigma_eval::{Engine, EvalError, EvaluationResult, RuleHeader, event::JsonEvent};
use rsigma_parser::{
    DiagnosticKind, Level, SigmaCollection, SigmaParserError, parse_condition, parse_sigma_yaml,
};
use ruleforge_core::model::DatasetEvent;
use serde_json::Value;

const V1: &str = include_str!("../../../docs/examples/rules/whoami_v1.yml");
const V2: &str = include_str!("../../../docs/examples/rules/whoami_v2.yml");
const DATASET: &str = include_str!("../../../docs/examples/datasets/process_creation_demo.jsonl");
const RULE_ID: &str = "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab";

#[test]
fn canonical_versions_use_owned_result_headers_and_only_the_event_payload() {
    let parse: fn(&str) -> Result<SigmaCollection, SigmaParserError> = parse_sigma_yaml;
    let new_engine: fn() -> Engine = Engine::new;
    let add: fn(&mut Engine, &SigmaCollection) -> Result<(), EvalError> = Engine::add_collection;
    let mut records = DATASET.lines();
    let changed: DatasetEvent = serde_json::from_str(records.nth(3).unwrap()).unwrap();
    let unrelated: DatasetEvent = serde_json::from_str(records.nth(4).unwrap()).unwrap();
    assert_eq!(changed.event_id.as_str(), "evt-004");
    assert_eq!(unrelated.event_id.as_str(), "evt-009");

    for (yaml, expected_matches) in [(V1, 1), (V2, 0)] {
        let results: Vec<EvaluationResult> = {
            let mut engine = new_engine();
            {
                let collection = parse(yaml).unwrap();
                assert!(!collection.has_errors());
                assert_eq!(collection.rules.len(), 1);
                let rule = &collection.rules[0];
                let _: &Option<String> = &rule.id;
                let _: &String = &rule.title;
                let _: &Option<Level> = &rule.level;
                assert_eq!(rule.id.as_deref(), Some(RULE_ID));
                assert_eq!(rule.level, Some(Level::Medium));
                add(&mut engine, &collection).unwrap();
            }
            let other_payload = Value::Object(unrelated.event.clone());
            let other_event: JsonEvent<'_> = JsonEvent::borrow(&other_payload);
            assert!(engine.evaluate(&other_event).is_empty());
            let payload = Value::Object(changed.event.clone());
            let event: JsonEvent<'_> = JsonEvent::borrow(&payload);
            engine.evaluate(&event)
        };
        // Neither the collection, engine nor JSON payload is alive here.
        assert_eq!(results.len(), expected_matches);
        if let Some(result) = results.first() {
            let RuleHeader {
                rule_id,
                rule_title,
                level,
                ..
            } = &result.header;
            let _: &Option<String> = rule_id;
            let _: &String = rule_title;
            let _: &Option<Level> = level;
            assert_eq!(rule_id.as_deref(), Some(RULE_ID));
            assert_eq!(rule_title, "Suspicious Whoami Execution");
            assert_eq!(*level, Some(Level::Medium));
            assert!(result.is_detection());
        }
    }
}

#[test]
fn parse_ok_can_contain_yaml_errors_and_valid_rules() {
    let yaml = format!("{V1}\n---\ntitle: [");
    let collection = parse_sigma_yaml(&yaml).unwrap();

    assert_eq!(collection.rules.len(), 1);
    assert!(collection.has_errors());
    let diagnostic = collection.errors().next().unwrap();
    assert_eq!(diagnostic.kind, DiagnosticKind::YamlSyntax);
    assert!(diagnostic.location.is_some());
}

#[test]
fn invalid_rule_compilation_is_reported_before_event_evaluation() {
    let mut collection = parse_sigma_yaml(V1).unwrap();
    collection.rules[0].detection.conditions = vec![parse_condition("missing_selection").unwrap()];
    let mut engine = Engine::new();

    assert!(
        matches!(engine.add_collection(&collection), Err(EvalError::UnknownDetection(name)) if name == "missing_selection")
    );
}

#[test]
fn default_engine_is_send_sync_and_static() {
    fn assert_traits<T: Send + Sync + 'static>() {}
    assert_traits::<Engine>();
    // O adapter e seus tipos de domínio também devem preservar a garantia.
    assert_traits::<ruleforge_sigma::RsigmaEngine>();
    assert_traits::<ruleforge_core::rule::SigmaRuleRef>();
    assert_traits::<ruleforge_core::outcome::EvaluationOutcome>();
}
