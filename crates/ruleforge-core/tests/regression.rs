//! Regressão: classificação de deltas e gates do cenário canônico.

use std::{collections::BTreeMap, path::Path};

use ruleforge_core::{
    baseline::{BaselineMetrics, BaselineRule},
    config::Gates,
    dataset::{DatasetLimits, load_dataset},
    metrics::{ConfusionMatrix, accuracy, compute_confusion_matrix, f1, fpr, precision, recall},
    model::{DatasetEvent, EventId, RuleRef},
    outcome::Outcome,
    regression::{DeltaKind, GateVerdict, compare_baseline},
};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const DATASET: &str = "../../docs/examples/datasets/process_creation_demo.jsonl";
const RULE_ID: &str = "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab";

const V1_MATCHED: &[&str] = &[
    "evt-001", "evt-002", "evt-003", "evt-004", "evt-005", "evt-007", "evt-008",
];
const V2_MATCHED: &[&str] = &["evt-001", "evt-002", "evt-003", "evt-005", "evt-008"];

fn rule() -> RuleRef {
    match RuleRef::try_from(RULE_ID.to_owned()) {
        Ok(rule) => rule,
        Err(error) => panic!("invalid rule ref: {error}"),
    }
}

fn events() -> Vec<DatasetEvent> {
    let path = Path::new(ROOT).join(DATASET);
    match load_dataset(&path, &DatasetLimits::default()) {
        Ok(result) => result.events,
        Err(error) => panic!("canonical dataset failed: {error}"),
    }
}

fn outcomes(events: &[DatasetEvent], matched: &[&str]) -> BTreeMap<EventId, Outcome> {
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

fn baseline_metrics(matrix: &ConfusionMatrix) -> BaselineMetrics {
    BaselineMetrics {
        precision: precision(matrix).into(),
        recall: recall(matrix).into(),
        f1: f1(matrix).into(),
        fpr: fpr(matrix).into(),
        accuracy: accuracy(matrix).into(),
    }
}

#[test]
fn regression_classifies_the_canonical_deltas() {
    let events = events();
    let v1_outcomes = outcomes(&events, V1_MATCHED);
    let v2_outcomes = outcomes(&events, V2_MATCHED);

    let v1_matrix = compute_confusion_matrix(&rule(), &events, &v1_outcomes);
    let v2_matrix = compute_confusion_matrix(&rule(), &events, &v2_outcomes);

    let baseline = BaselineRule {
        rule_ref: RULE_ID.to_owned(),
        title: "Suspicious Whoami Execution".to_owned(),
        rule_hash: "df3cab26370f1c96b8591becb4a6eccdbc7a9208661db843ebf8df75a2366ba5".to_owned(),
        source_path: "docs/examples/rules/whoami_v1.yml".to_owned(),
        outcomes: v1_outcomes
            .iter()
            .map(|(id, outcome)| (id.as_str().to_owned(), outcome.as_str().to_owned()))
            .collect(),
        matrix: (&v1_matrix).into(),
        metrics: baseline_metrics(&v1_matrix),
    };

    let result = compare_baseline(
        &rule(),
        &baseline,
        &events,
        &v2_outcomes,
        &Gates::default(),
        &v2_matrix,
    );

    let kinds: Vec<(String, DeltaKind)> = result
        .deltas
        .iter()
        .map(|delta| (delta.event_id.clone(), delta.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("evt-004".to_owned(), DeltaKind::DetectionLost),
            ("evt-007".to_owned(), DeltaKind::NoiseRemoved),
        ]
    );

    assert_eq!(result.fail_on_new_fn, GateVerdict::Fail);
    assert_eq!(result.fail_on_evaluation_error, GateVerdict::Pass);
    assert_eq!(result.warn_on_new_fp, GateVerdict::Pass);
    assert!(result.has_failure());

    let recall_delta = result
        .metric_deltas
        .iter()
        .find(|d| d.name == "recall")
        .unwrap();
    assert_eq!(recall_delta.before, 1.0);
    assert_eq!(recall_delta.after, 0.8);
}

#[test]
fn a_better_rule_passes_without_declaring_it_better() {
    let events = events();
    // v2 melhora FP sem perder detecção: remove o match de evt-007 (FP) apenas.
    let improved_matched: &[&str] = &[
        "evt-001", "evt-002", "evt-003", "evt-004", "evt-005", "evt-008",
    ];
    let v1_outcomes = outcomes(&events, V1_MATCHED);
    let v2_outcomes = outcomes(&events, improved_matched);

    let v1_matrix = compute_confusion_matrix(&rule(), &events, &v1_outcomes);
    let v2_matrix = compute_confusion_matrix(&rule(), &events, &v2_outcomes);

    let baseline = BaselineRule {
        rule_ref: RULE_ID.to_owned(),
        title: "Suspicious Whoami Execution".to_owned(),
        rule_hash: "x".to_owned(),
        source_path: "v1.yml".to_owned(),
        outcomes: v1_outcomes
            .iter()
            .map(|(id, outcome)| (id.as_str().to_owned(), outcome.as_str().to_owned()))
            .collect(),
        matrix: (&v1_matrix).into(),
        metrics: baseline_metrics(&v1_matrix),
    };

    let result = compare_baseline(
        &rule(),
        &baseline,
        &events,
        &v2_outcomes,
        &Gates::default(),
        &v2_matrix,
    );
    assert_eq!(result.fail_on_new_fn, GateVerdict::Pass);
    assert!(!result.has_failure());
    assert!(
        result
            .deltas
            .iter()
            .any(|d| d.kind == DeltaKind::NoiseRemoved)
    );
}
