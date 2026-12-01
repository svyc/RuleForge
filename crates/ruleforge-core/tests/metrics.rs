//! Métricas e matriz de confusão: cenário canônico, invariantes e casos null.

use std::{collections::BTreeMap, path::Path};

use ruleforge_core::{
    dataset::{DatasetLimits, load_dataset},
    metrics::{
        ConfusionMatrix, MetricValue, accuracy, compute_confusion_matrix, f1, fpr, precision,
        recall,
    },
    model::{DatasetEvent, EventId, ExclusionReason, RuleRef},
    outcome::Outcome,
};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const DATASET: &str = "../../docs/examples/datasets/process_creation_demo.jsonl";
const RULE_ID: &str = "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab";

fn rule() -> RuleRef {
    match RuleRef::try_from(RULE_ID.to_owned()) {
        Ok(rule) => rule,
        Err(error) => panic!("invalid canonical rule ref: {error}"),
    }
}

fn canonical_events() -> Vec<DatasetEvent> {
    let path = Path::new(ROOT).join(DATASET);
    match load_dataset(&path, &DatasetLimits::default()) {
        Ok(result) => result.events,
        Err(error) => panic!("canonical dataset failed to load: {error}"),
    }
}

fn outcome_map(events: &[DatasetEvent], matched: &[&str]) -> BTreeMap<EventId, Outcome> {
    events
        .iter()
        .map(|event| {
            let outcome = if matched.contains(&event.event_id.as_str()) {
                Outcome::Match { evidence: vec![] }
            } else {
                Outcome::NoMatch
            };
            (event.event_id.clone(), outcome)
        })
        .collect()
}

const V1_MATCHED: &[&str] = &[
    "evt-001", "evt-002", "evt-003", "evt-004", "evt-005", "evt-007", "evt-008",
];
const V2_MATCHED: &[&str] = &["evt-001", "evt-002", "evt-003", "evt-005", "evt-008"];

#[test]
fn matrix_matches_the_canonical_scenario() {
    let events = canonical_events();
    let outcomes = outcome_map(&events, V1_MATCHED);
    let matrix = compute_confusion_matrix(&rule(), &events, &outcomes);

    assert_eq!(matrix.tp, 5);
    assert_eq!(matrix.fp, 2);
    assert_eq!(matrix.tn, 2);
    assert_eq!(matrix.fn_, 0);
    assert_eq!(matrix.errors, 0);
    assert_eq!(matrix.excluded[&ExclusionReason::NotApplicable], 1);
    assert_eq!(matrix.excluded_total(), 1);
    assert_eq!(matrix.total(), 10);
}

#[test]
fn matrix_total_is_the_event_count() {
    let events = canonical_events();
    assert_eq!(
        compute_confusion_matrix(&rule(), &events, &outcome_map(&events, V1_MATCHED)).total(),
        events.len() as u64
    );
    // Dataset vazio ⇒ matriz toda zerada.
    assert_eq!(
        compute_confusion_matrix(&rule(), &[], &BTreeMap::new()).total(),
        0
    );
}

#[test]
fn classification_is_never_a_cell() {
    // Dois eventos: um com expectativa match (TP) e um malicioso sem expectativa
    // para a regra (excluído, nunca FN).
    let jsonl = [
        r#"{"schema_version":1,"event_id":"a","event":{"Image":"cmd.exe"},"labels":{"classification":"malicious"},"expectations":[{"rule_ref":"49e1f2c3-8a9b-4c1d-9e2f-0123456789ab","applicable":true,"expected":"match"}]}"#,
        r#"{"schema_version":1,"event_id":"b","event":{"Image":"evil.exe"},"labels":{"classification":"malicious"}}"#,
    ];
    let events: Vec<DatasetEvent> = jsonl
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let outcomes = outcome_map(&events, &["a"]);
    let matrix = compute_confusion_matrix(&rule(), &events, &outcomes);

    assert_eq!(matrix.tp, 1);
    assert_eq!(matrix.fp + matrix.tn + matrix.fn_ + matrix.errors, 0);
    assert_eq!(matrix.excluded[&ExclusionReason::NoExpectation], 1);
    assert_eq!(matrix.total(), 2);
}

#[test]
fn matrix_is_order_independent() {
    let mut events = canonical_events();
    let forward = compute_confusion_matrix(&rule(), &events, &outcome_map(&events, V1_MATCHED));
    events.reverse();
    let backward = compute_confusion_matrix(&rule(), &events, &outcome_map(&events, V1_MATCHED));
    assert_eq!(forward, backward);
}

#[test]
fn metrics_match_the_manual_arithmetic() {
    let events = canonical_events();
    let v1 = compute_confusion_matrix(&rule(), &events, &outcome_map(&events, V1_MATCHED));
    assert_eq!(precision(&v1), MetricValue::Value(5.0 / 7.0));
    assert_eq!(recall(&v1), MetricValue::Value(1.0));
    assert_eq!(f1(&v1), MetricValue::Value(10.0 / 12.0));
    assert_eq!(fpr(&v1), MetricValue::Value(2.0 / 4.0));
    assert_eq!(accuracy(&v1), MetricValue::Value(7.0 / 9.0));

    let v2 = compute_confusion_matrix(&rule(), &events, &outcome_map(&events, V2_MATCHED));
    assert_eq!(precision(&v2), MetricValue::Value(4.0 / 5.0));
    assert_eq!(recall(&v2), MetricValue::Value(4.0 / 5.0));
    assert_eq!(f1(&v2), MetricValue::Value(8.0 / 10.0));
    assert_eq!(fpr(&v2), MetricValue::Value(1.0 / 4.0));
    assert_eq!(accuracy(&v2), MetricValue::Value(7.0 / 9.0));
}

fn matrix(tp: u64, fp: u64, tn: u64, fn_: u64) -> ConfusionMatrix {
    ConfusionMatrix {
        tp,
        fp,
        tn,
        fn_,
        errors: 0,
        excluded: BTreeMap::new(),
    }
}

#[test]
fn null_metrics_have_reasons() {
    let no_predictions = matrix(0, 0, 5, 3);
    assert_eq!(
        precision(&no_predictions),
        MetricValue::Null {
            reason: "no_predictions"
        }
    );

    let no_positives = matrix(0, 2, 3, 0);
    assert_eq!(
        recall(&no_positives),
        MetricValue::Null {
            reason: "no_positive_expectations"
        }
    );

    let no_negatives = matrix(3, 0, 0, 1);
    assert_eq!(
        fpr(&no_negatives),
        MetricValue::Null {
            reason: "no_negative_expectations"
        }
    );

    let empty = matrix(0, 0, 0, 0);
    assert_eq!(
        accuracy(&empty),
        MetricValue::Null {
            reason: "no_labeled_pairs"
        }
    );
    assert_eq!(
        f1(&empty),
        MetricValue::Null {
            reason: "no_labeled_pairs"
        }
    );
}
