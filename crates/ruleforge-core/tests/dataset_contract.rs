//! Comportamento observável do schema v1 e da leitura de arquivos reais.

use std::{fs, io::Write, path::Path};

use proptest::prelude::*;
use ruleforge_core::{
    dataset::{DatasetLimits, DatasetLine, discover_datasets, load_dataset, scan_dataset},
    diagnostic::DiagnosticCode,
    model::{Classification, DatasetEvent, ExclusionReason, PairExpectation, RuleRef},
};
use serde_json::{Value, json};
use tempfile::{NamedTempFile, tempdir};

const CANONICAL_PATH: &str = "../../docs/examples/datasets/process_creation_demo.jsonl";
const DEMO: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/examples/datasets/process_creation_demo.jsonl"
));
const DEMO_BASELINE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/examples/outputs/baseline_v1.json"
));
const RULE_ID: &str = "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab";

fn record(id: &str) -> Value {
    json!({
        "schema_version": 1,
        "event_id": id,
        "event": {"Image": "example.exe"},
        "labels": {"classification": "unknown", "origin": "synthetic"}
    })
}

fn file(contents: impl AsRef<[u8]>) -> std::io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new()?;
    file.write_all(contents.as_ref())?;
    Ok(file)
}

#[test]
fn scan_dataset_can_stop_at_the_first_rejected_record() {
    let mut source = NamedTempFile::new().unwrap();
    writeln!(source, "not-json").unwrap();
    writeln!(source, "{{malformed-not-read}}").unwrap();
    let mut consumed = 0;
    let result = scan_dataset(source.path(), &DatasetLimits::default(), |line| {
        consumed += 1;
        !matches!(line, DatasetLine::Rejected(_))
    });
    assert_eq!(consumed, 1);
    let error = result.unwrap_err();
    assert_eq!(error.diagnostic.code, DiagnosticCode::InvalidSchema);
}

#[test]
fn canonical_fixture_keeps_expectations_independent_of_classification() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(CANONICAL_PATH);
    let result = load_dataset(&path, &DatasetLimits::default()).unwrap();
    let rule = RuleRef::try_from(RULE_ID.to_owned()).unwrap();
    let absent = RuleRef::try_from("other_rule".to_owned()).unwrap();

    assert_eq!(result.lines_read, 10);
    assert_eq!(result.dataset_errors(), 0);
    assert_eq!(result.events.len(), 10);
    assert_eq!(result.events[0].event_id.as_str(), "evt-001");
    assert_eq!(
        result.events[0].expectation_for(&rule),
        PairExpectation::Match
    );
    assert_eq!(result.events[5].event_id.as_str(), "evt-006");
    assert_eq!(
        result.events[5].expectation_for(&rule),
        PairExpectation::Excluded(ExclusionReason::NotApplicable)
    );
    assert_eq!(result.events[9].event_id.as_str(), "evt-010");
    assert_eq!(
        result.events[9].labels.classification,
        Classification::Unknown
    );
    assert_eq!(
        result.events[9].expectation_for(&rule),
        PairExpectation::NoMatch
    );
    assert_eq!(
        result.events[9].expectation_for(&absent),
        PairExpectation::Excluded(ExclusionReason::NoExpectation)
    );

    let baseline: Value = serde_json::from_str(DEMO_BASELINE).unwrap();
    assert_eq!(
        result.dataset_hash.to_string(),
        baseline["dataset"]["dataset_hash"].as_str().unwrap()
    );
}

#[test]
fn rejects_schema_errors_and_keeps_following_records() {
    let mut envelope = record("extra-envelope");
    envelope["foo"] = json!(1);
    let mut label = record("extra-label");
    label["labels"]["foo"] = json!(1);
    let mut known_version_invalid_rule = record("bad-rule");
    known_version_invalid_rule["expectations"] =
        json!([{"rule_ref": "", "applicable": true, "expected": "match"}]);
    let mut duplicate_rule = record("duplicate-rule");
    duplicate_rule["expectations"] = json!([
        {"rule_ref": "same", "applicable": true, "expected": "match"},
        {"rule_ref": "same", "applicable": true, "expected": "no_match"}
    ]);
    let mut unknown_expectation_field = record("extra-expectation");
    unknown_expectation_field["expectations"] =
        json!([{"rule_ref": "valid", "applicable": true, "expected": "match", "foo": 1}]);
    let mut unsupported_version = record("schema-v2");
    unsupported_version["schema_version"] = json!(2);
    let mut invalid_event = record("invalid-event");
    invalid_event["event"] = json!(5);

    let input = file(format!(
        "{envelope}\n{label}\n{known_version_invalid_rule}\n{duplicate_rule}\n{unknown_expectation_field}\n{unsupported_version}\n{invalid_event}\n{}\n{}",
        record(" "),
        record("retained")
    ))
    .unwrap();
    let result = load_dataset(input.path(), &DatasetLimits::default()).unwrap();

    let expected = [
        DiagnosticCode::InvalidSchema,
        DiagnosticCode::InvalidSchema,
        DiagnosticCode::InvalidRuleReference,
        DiagnosticCode::InvalidSchema,
        DiagnosticCode::InvalidSchema,
        DiagnosticCode::UnsupportedVersion,
        DiagnosticCode::EventNotObject,
        DiagnosticCode::InvalidSchema,
    ];
    assert_eq!(result.dataset_errors(), expected.len());
    for (index, (diag, code)) in result.diagnostics.iter().zip(expected).enumerate() {
        assert_eq!(diag.code, code);
        assert_eq!(diag.line, Some(index + 1));
        assert_eq!(diag.path, input.path());
    }
    assert!(
        result.diagnostics[5]
            .message
            .contains("supported version is 1")
    );
    assert_eq!(result.events[0].event_id.as_str(), "retained");
    assert!(result.events[0].expectations().is_empty());
}

#[test]
fn duplicate_and_bad_json_report_exact_lines_without_dropping_valid_records() {
    let mut lines: Vec<_> = DEMO.lines().collect();
    lines[4] = lines[2];
    lines[6] = "{\"bad\":";
    let input = file(lines.join("\n")).unwrap();
    let result = load_dataset(input.path(), &DatasetLimits::default()).unwrap();

    assert_eq!(result.lines_read, 10);
    assert_eq!(result.events.len(), 8);
    let duplicate = &result.diagnostics[0];
    assert_eq!(duplicate.code, DiagnosticCode::DuplicateEventId);
    assert_eq!(duplicate.line, Some(5));
    assert_eq!(duplicate.related_line, Some(3));
    let malformed = &result.diagnostics[1];
    assert_eq!(malformed.code, DiagnosticCode::InvalidJson);
    assert_eq!(malformed.line, Some(7));
    assert_eq!(malformed.path, input.path());
    assert!(malformed.raw_excerpt.as_deref().unwrap().contains("bad"));
    assert!(!format!("{malformed:?}").contains("raw_excerpt"));
    assert_eq!(result.events.last().unwrap().event_id.as_str(), "evt-010");
}

#[test]
fn limits_bound_physical_lines_and_reject_whole_files() {
    let valid = record("after-large-line").to_string();
    let text = format!("{}\n{valid}\r\n", "x".repeat(30_000));
    let input = file(&text).unwrap();
    let mut limits = DatasetLimits {
        max_line_bytes: valid.len(),
        ..DatasetLimits::default()
    };
    let result = load_dataset(input.path(), &limits).unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(result.lines_read, 2);
    assert_eq!(result.diagnostics[0].code, DiagnosticCode::LineTooLarge);
    assert_eq!(result.diagnostics[0].line, Some(1));
    assert_eq!(
        result.dataset_hash.to_string(),
        blake3::hash(text.as_bytes()).to_hex().as_str()
    );

    limits.max_events = 1;
    let error = load_dataset(input.path(), &limits).unwrap_err();
    assert_eq!(error.diagnostic.code, DiagnosticCode::TooManyEvents);
    assert_eq!(error.diagnostic.line, Some(2));

    limits.max_file_bytes = 1;
    let error = load_dataset(input.path(), &limits).unwrap_err();
    assert_eq!(error.diagnostic.code, DiagnosticCode::DatasetTooLarge);
    assert_eq!(error.diagnostic.line, None);
}

#[test]
fn streaming_consumer_receives_lines_before_the_file_is_complete() {
    let text = format!("{}\n{{\"bad\":\n{}\n", record("first"), record("third"));
    let input = file(&text).unwrap();
    let mut deliveries = Vec::new();
    let mut consume = |entry| {
        match entry {
            DatasetLine::Event { line, event } => {
                deliveries.push((line, event.event_id.as_str().to_owned()))
            }
            DatasetLine::Rejected(diagnostic) => {
                deliveries.push((
                    diagnostic.line.unwrap_or_default(),
                    diagnostic.code.as_str().to_owned(),
                ));
            }
        }
        true
    };

    let limits = DatasetLimits {
        max_events: 2,
        ..DatasetLimits::default()
    };
    let error = scan_dataset(input.path(), &limits, &mut consume).unwrap_err();
    assert_eq!(error.diagnostic.code, DiagnosticCode::TooManyEvents);
    assert_eq!(
        deliveries,
        [(1, "first".to_owned()), (2, "RF-DS-001".to_owned())]
    );

    let summary = scan_dataset(input.path(), &DatasetLimits::default(), |_| true).unwrap();
    assert_eq!(summary.lines_read, 3);
    assert_eq!(summary.dataset_errors, 1);
    assert_eq!(
        summary.dataset_hash.to_string(),
        blake3::hash(text.as_bytes()).to_hex().as_str()
    );
}

#[test]
fn empty_dataset_and_serde_recursion_limit_are_distinguished() {
    let empty = file("").unwrap();
    let error = load_dataset(empty.path(), &DatasetLimits::default()).unwrap_err();
    assert_eq!(error.diagnostic.code, DiagnosticCode::EmptyDataset);
    assert_eq!(error.diagnostic.code.as_str(), "RF-DS-007");

    let input = file(format!(
        "{{\"schema_version\":1,\"event_id\":\"deep\",\"event\":{{\"data\":{}0{}}},\"labels\":{{\"classification\":\"unknown\"}}}}\n{}",
        "[".repeat(140),
        "]".repeat(140),
        record("retained"),
    ))
    .unwrap();
    let result = load_dataset(input.path(), &DatasetLimits::default()).unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(result.diagnostics[0].code, DiagnosticCode::NestingLimit);
    assert_eq!(result.diagnostics[0].line, Some(1));
}

#[test]
fn rejects_positional_arrays_duplicate_keys_and_path_like_rule_refs() {
    let mut labels_array = record("labels-array");
    labels_array["labels"] = json!(["unknown", null, null, "synthetic"]);
    let mut expectation_array = record("expectation-array");
    expectation_array["expectations"] = json!([["rule", true, "match"]]);
    let mut rule_path = record("rule-path");
    rule_path["expectations"] =
        json!([{"rule_ref": "src/rule.yml", "applicable": true, "expected": "match"}]);
    let mut drive_relative = record("rule-drive");
    drive_relative["expectations"] =
        json!([{"rule_ref": "C:rule.yml", "applicable": true, "expected": "match"}]);
    let invalid = [
        (
            "[1,\"array\",{}, {\"classification\":\"unknown\"}]".to_owned(),
            DiagnosticCode::InvalidSchema,
        ),
        (labels_array.to_string(), DiagnosticCode::InvalidSchema),
        (expectation_array.to_string(), DiagnosticCode::InvalidSchema),
        (
            r#"{"schema_version":1,"event_id":"first","event_id":"second","event":{},"labels":{"classification":"unknown"}}"#.to_owned(),
            DiagnosticCode::InvalidSchema,
        ),
        (rule_path.to_string(), DiagnosticCode::InvalidRuleReference),
        (
            drive_relative.to_string(),
            DiagnosticCode::InvalidRuleReference,
        ),
    ];
    let input = file(
        invalid
            .iter()
            .map(|(line, _)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let result = load_dataset(input.path(), &DatasetLimits::default()).unwrap();
    assert!(result.events.is_empty());
    assert_eq!(
        result
            .diagnostics
            .iter()
            .map(|diag| diag.code)
            .collect::<Vec<_>>(),
        invalid.map(|(_, code)| code)
    );
}

#[test]
fn classification_and_expected_must_be_json_strings() {
    let mut lines = Vec::new();
    for wrong_type in [json!({"unknown": null}), json!(true), json!(42)] {
        let mut classification = record("classification");
        classification["labels"]["classification"] = wrong_type.clone();
        lines.push(classification.to_string());

        let mut expected = record("expected");
        expected["expectations"] =
            json!([{"rule_ref": "rule", "applicable": true, "expected": wrong_type}]);
        lines.push(expected.to_string());
    }
    lines.push(r#"{"labels":{"classification":true},"schema_version":"#.to_owned());
    let input = file(lines.join("\n")).unwrap();
    let result = load_dataset(input.path(), &DatasetLimits::default()).unwrap();

    assert!(result.events.is_empty());
    assert_eq!(result.dataset_errors(), 7);
    for diag in &result.diagnostics[..6] {
        assert_eq!(diag.code, DiagnosticCode::InvalidSchema);
        assert!(diag.message.contains("wrong field type"));
    }
    assert_eq!(result.diagnostics[6].code, DiagnosticCode::InvalidJson);
}

#[test]
fn normalizes_json_without_rewriting_ids_or_changing_raw_file_hashes() {
    let first = r#"{"schema_version":1,"event_id":"Evt-001","event":{"z":0,"a":1},"labels":{"classification":"unknown"}}"#;
    let second = r#"{ "labels": { "classification": "unknown" }, "event": { "a": 1, "z": 0 }, "event_id": "Evt-001", "schema_version": 1 }"#;
    let left = file(first).unwrap();
    let right = file(second).unwrap();
    let left = load_dataset(left.path(), &DatasetLimits::default()).unwrap();
    let right = load_dataset(right.path(), &DatasetLimits::default()).unwrap();
    let normalized = serde_json::to_string(&left.events[0]).unwrap();

    assert_eq!(left.events, right.events);
    assert_eq!(normalized, serde_json::to_string(&right.events[0]).unwrap());
    assert!(normalized.contains(r#""event":{"a":1,"z":0}"#));
    assert_eq!(left.events[0].event_id.as_str(), "Evt-001");
    assert_ne!(left.dataset_hash, right.dataset_hash);
}

#[test]
fn discovers_nested_dataset_files_in_stable_order() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("b")).unwrap();
    fs::write(root.join("b/test.ndjson"), DEMO).unwrap();
    fs::write(root.join("a.jsonl"), DEMO).unwrap();
    fs::write(root.join("ignore.txt"), DEMO).unwrap();
    assert_eq!(
        discover_datasets(root).unwrap(),
        [root.join("a.jsonl"), root.join("b/test.ndjson")]
    );
    assert_eq!(
        discover_datasets(&root.join("b/test.ndjson")).unwrap(),
        [root.join("b/test.ndjson")]
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn versioned_records_roundtrip(id in "[A-Z0-9_-]{1,24}", payload in any::<String>(), applicable in any::<bool>()) {
        let mut value = record(&id);
        value["event"] = json!({"payload": payload});
        value["expectations"] = json!([{"rule_ref": "a_rule", "applicable": applicable, "expected": "unknown"}]);
        let event: DatasetEvent = serde_json::from_value(value)?;
        let normalized = serde_json::to_string(&event)?;
        let parsed: DatasetEvent = serde_json::from_str(&normalized)?;
        let rule = RuleRef::try_from("a_rule".to_owned())?;
        let reason = if applicable { ExclusionReason::ExpectedUnknown } else { ExclusionReason::NotApplicable };
        prop_assert_eq!(event.expectation_for(&rule), PairExpectation::Excluded(reason));
        prop_assert_eq!(event, parsed);
    }

    #[test]
    fn invalid_lines_have_structured_positions(trailing_spaces in 0..30usize) {
        let text = format!("{}{}\n", "{\"event_id\":", " ".repeat(trailing_spaces));
        let input = file(text)?;
        let result = load_dataset(input.path(), &DatasetLimits::default())?;
        prop_assert_eq!(result.dataset_errors(), 1);
        prop_assert_eq!(result.diagnostics[0].line, Some(1));
        prop_assert_eq!(result.diagnostics[0].code, DiagnosticCode::InvalidJson);
    }

    #[test]
    fn unique_ordered_ids_do_not_produce_duplicates(ids in prop::collection::btree_set("[a-z0-9]{1,16}", 1..12)) {
        let text = ids.iter().map(|id| record(id).to_string()).collect::<Vec<_>>().join("\n");
        let input = file(text)?;
        let result = load_dataset(input.path(), &DatasetLimits::default())?;
        let loaded = result.events.iter().map(|event| event.event_id.as_str()).collect::<Vec<_>>();
        prop_assert_eq!(result.dataset_errors(), 0);
        prop_assert_eq!(loaded, ids.iter().map(String::as_str).collect::<Vec<_>>());
    }
}
