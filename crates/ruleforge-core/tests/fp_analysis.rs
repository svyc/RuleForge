//! Evidência de falsos positivos e impacto de candidatas.

use std::{collections::BTreeMap, path::Path};

use ruleforge_core::{
    dataset::{DatasetLimits, load_dataset},
    fp_analysis::{CandidateAccumulator, FalsePositiveAccumulator},
    model::{DatasetEvent, EventId, RuleRef},
    outcome::{FieldHit, Outcome},
};
use serde_json::json;

fn events() -> Vec<DatasetEvent> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/examples/datasets/process_creation_demo.jsonl");
    match load_dataset(&path, &DatasetLimits::default()) {
        Ok(dataset) => dataset.events,
        Err(error) => panic!("canonical dataset failed: {error}"),
    }
}

fn rule() -> RuleRef {
    match RuleRef::try_from("49e1f2c3-8a9b-4c1d-9e2f-0123456789ab".to_owned()) {
        Ok(rule) => rule,
        Err(error) => panic!("canonical rule reference failed: {error}"),
    }
}

fn matched(event: &DatasetEvent, fields: &[&str]) -> (EventId, Outcome) {
    (
        event.event_id.clone(),
        Outcome::Match {
            evidence: fields
                .iter()
                .map(|field| FieldHit {
                    field: (*field).to_owned(),
                    value: json!("sample"),
                    value_is_normalized: false,
                })
                .collect(),
        },
    )
}

fn analyze(
    rule: &RuleRef,
    events: &[DatasetEvent],
    outcomes: &BTreeMap<EventId, Outcome>,
    include_values: bool,
) -> ruleforge_core::fp_analysis::FalsePositiveAnalysis {
    let mut analysis = FalsePositiveAccumulator::new(include_values);
    for event in events {
        analysis.observe(
            event.expectation_for(rule),
            outcomes.get(&event.event_id).unwrap_or(&Outcome::NoMatch),
        );
    }
    analysis.finish()
}

#[test]
fn ranks_once_per_event_and_uses_expectations_instead_of_labels() {
    let events = events();
    let hits = BTreeMap::from([
        matched(&events[0], &["Zulu", "Alpha"]),
        matched(&events[1], &["Alpha"]),
        matched(&events[5], &["Excluded"]),
        matched(&events[7], &[]),
        matched(&events[9], &["Zulu", "Alpha", "Alpha"]),
    ]);
    let analysis = analyze(&rule(), &events, &hits, true);

    assert_eq!(analysis.matrix.fp, 2);
    assert_eq!(analysis.matrix.tp, 2);
    assert_eq!(analysis.fp_without_field_hits, 1);
    assert_eq!(analysis.fields.len(), 2);
    assert_eq!(analysis.fields[0].field, "Alpha");
    assert_eq!(analysis.fields[0].fp_events, 1);
    assert_eq!(analysis.fields[0].tp_events, 2);
    assert_eq!(analysis.fields[1].field, "Zulu");
    let values = analysis.values.unwrap();
    assert_eq!(values[0].value, Some(json!("sample")));
    assert_eq!(values[0].fp_events, 1);
    let absent = RuleRef::try_from("uncovered".to_owned()).unwrap();
    let uncovered = self::analyze(&absent, &events, &hits, false);
    assert!(!uncovered.has_expectations());
    assert!(uncovered.fields.is_empty());
    assert!(uncovered.values.is_none());
}

#[test]
fn does_not_hide_a_lost_detection_when_the_net_tp_delta_is_zero() {
    let events = events();
    let before = BTreeMap::from([matched(&events[0], &[]), matched(&events[6], &[])]);
    let after = BTreeMap::from([
        (events[0].event_id.clone(), Outcome::NoMatch),
        (events[6].event_id.clone(), Outcome::NoMatch),
        matched(&events[1], &[]),
    ]);
    let rule = rule();
    let reference = analyze(&rule, &events, &before, false);
    let mut candidate = CandidateAccumulator::default();
    for event in &events {
        candidate.observe(
            &event.event_id,
            event.expectation_for(&rule),
            before.get(&event.event_id).unwrap_or(&Outcome::NoMatch),
            after.get(&event.event_id).unwrap_or(&Outcome::NoMatch),
        );
    }
    let impact = candidate.finish(&reference.matrix);
    assert_eq!(reference.matrix.tp, 1);
    assert_eq!(impact.after.tp, 1);
    assert_eq!(impact.delta.tp, 0);
    assert_eq!(impact.delta.fp, -1);
    assert_eq!(impact.lost_detections[0].as_str(), "evt-001");
    assert_eq!(impact.removed_false_positives[0].as_str(), "evt-007");
}
