//! Integração do adapter RSigma: parse, validação, engine e avaliação.

use std::{collections::HashMap, fs, path::Path};

use ruleforge_core::{
    dataset::{DatasetLimits, load_dataset},
    model::DatasetEvent,
    outcome::{EvaluationOutcome, Outcome},
};
use ruleforge_sigma::{
    ENGINE_VERSION, RsigmaEngine, RuleDiagnosticCode, RuleLimits, load_rules, load_rules_from_paths,
};
use tempfile::tempdir;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const V1: &str = "../../docs/examples/rules/whoami_v1.yml";
const V2: &str = "../../docs/examples/rules/whoami_v2.yml";
const DATASET: &str = "../../docs/examples/datasets/process_creation_demo.jsonl";
const RULE_ID: &str = "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab";

fn canonical_events() -> HashMap<String, DatasetEvent> {
    let path = Path::new(ROOT).join(DATASET);
    let result = match load_dataset(&path, &DatasetLimits::default()) {
        Ok(result) => result,
        Err(error) => panic!("canonical dataset failed to load: {error}"),
    };
    result
        .events
        .into_iter()
        .map(|event| (event.event_id.as_str().to_owned(), event))
        .collect()
}

fn matched_events(engine: &RsigmaEngine, events: &HashMap<String, DatasetEvent>) -> Vec<String> {
    [
        "evt-001", "evt-002", "evt-003", "evt-004", "evt-005", "evt-006", "evt-007", "evt-008",
        "evt-009", "evt-010",
    ]
    .into_iter()
    .filter(|event_id| {
        let outcomes = engine.evaluate(&events[*event_id]);
        assert_eq!(outcomes.len(), engine.rules().len());
        matches!(
            outcomes.as_slice(),
            [EvaluationOutcome {
                outcome: Outcome::Match { .. },
                ..
            }]
        )
    })
    .map(str::to_owned)
    .collect()
}

#[test]
fn canonical_v1_and_v2_match_exactly_the_expected_events() {
    let events = canonical_events();
    let limits = RuleLimits::default();

    let v1 = load_rules(Path::new(ROOT).join(V1).as_path(), &limits).unwrap();
    assert_eq!(v1.diagnostics(), &[]);
    assert_eq!(v1.rules().count(), 1);
    let v1_rule = v1.rules().next().unwrap();
    assert_eq!(v1_rule.rule_ref.as_str(), RULE_ID);
    assert_eq!(v1_rule.title, "Suspicious Whoami Execution");
    assert_eq!(v1_rule.level.as_deref(), Some("medium"));
    let v1_engine = RsigmaEngine::build(&v1).unwrap();
    assert_eq!(v1_engine.engine_version(), ENGINE_VERSION);
    assert_eq!(
        matched_events(&v1_engine, &events),
        [
            "evt-001", "evt-002", "evt-003", "evt-004", "evt-005", "evt-007", "evt-008"
        ]
    );

    let v2 = load_rules(Path::new(ROOT).join(V2).as_path(), &limits).unwrap();
    assert_eq!(v2.diagnostics(), &[]);
    let v2_engine = RsigmaEngine::build(&v2).unwrap();
    assert_eq!(
        matched_events(&v2_engine, &events),
        ["evt-001", "evt-002", "evt-003", "evt-005", "evt-008"]
    );
}

#[test]
fn evidence_preserves_the_matched_field_and_value() {
    let events = canonical_events();
    let v1 = load_rules(Path::new(ROOT).join(V1).as_path(), &RuleLimits::default()).unwrap();
    let engine = RsigmaEngine::build(&v1).unwrap();
    let outcomes = engine.evaluate(&events["evt-001"]);
    let Outcome::Match { evidence } = &outcomes[0].outcome else {
        panic!("expected a match for evt-001");
    };
    assert!(
        evidence.iter().any(|hit| {
            hit.field == "CommandLine" && hit.value.as_str() == Some("cmd /c whoami")
        })
    );
}

#[test]
fn evaluation_is_deterministic_across_runs() {
    let events = canonical_events();
    let v1 = load_rules(Path::new(ROOT).join(V1).as_path(), &RuleLimits::default()).unwrap();
    let engine = RsigmaEngine::build(&v1).unwrap();
    let event = &events["evt-002"];
    assert_eq!(engine.evaluate(event), engine.evaluate(event));
}

#[test]
fn invalid_yaml_is_reported_as_an_engine_diagnostic() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("broken.yml");
    fs::write(&path, "title: [\n").unwrap();
    let load = load_rules(&path, &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 0);
    assert_eq!(load.diagnostics().len(), 1);
    assert_eq!(load.diagnostics()[0].code, RuleDiagnosticCode::Engine);
}

#[test]
fn duplicate_ids_are_reported_with_both_paths() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("a.yml");
    let second = dir.path().join("b.yml");
    fs::write(
        &first,
        format!(
            "title: A\nid: {RULE_ID}\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: s\n"
        ),
    )
    .unwrap();
    fs::write(
        &second,
        format!(
            "title: B\nid: {RULE_ID}\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: s\n"
        ),
    )
    .unwrap();
    let load =
        load_rules_from_paths(&[first.clone(), second.clone()], &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 1);
    let diagnostics = load.diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, RuleDiagnosticCode::DuplicateId);
    assert_eq!(diagnostics[0].related_path.as_ref(), Some(&first));
    assert_eq!(diagnostics[0].path, second);
}

#[test]
fn environment_variable_percent_syntax_is_not_a_sigma_placeholder() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("environment.yml");
    fs::write(
        &path,
        "title: Windows variables\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: process_creation\n  product: windows\ndetection:\n  s:\n    Image: '%SystemRoot%\\System32\\whoami.exe'\n  condition: s\n",
    )
    .unwrap();
    let load = load_rules(&path, &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 1);
    assert!(
        !load
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code == RuleDiagnosticCode::Placeholder)
    );
}

#[test]
fn sigma_expand_placeholder_is_excluded_with_a_diagnostic() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("placeholder.yml");
    fs::write(
        &path,
        "title: P\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    DestinationHostname|expand: '%dns_server%'\n  condition: s\n",
    )
    .unwrap();
    let load = load_rules(&path, &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 0);
    assert_eq!(load.diagnostics().len(), 1);
    assert_eq!(load.diagnostics()[0].code, RuleDiagnosticCode::Placeholder);
}

#[test]
fn correlation_rules_are_parsed_but_not_evaluated() {
    let dir = tempdir().unwrap();
    let base = dir.path().join("base.yml");
    fs::write(
        &base,
        "title: Base\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: s\n",
    )
    .unwrap();
    let correlation = dir.path().join("corr.yml");
    fs::write(
        &correlation,
        "title: Corr\nid: 22222222-2222-4222-8222-222222222222\ncorrelation:\n  type: event_count\n  rules:\n    - 11111111-1111-4111-8111-111111111111\n  group-by:\n    - f\n  timespan: 5m\n  condition:\n    gte: 3\n",
    )
    .unwrap();
    let load = load_rules_from_paths(&[base, correlation], &RuleLimits::default()).unwrap();
    assert_eq!(load.correlation_count, 1);
    assert_eq!(load.rules().count(), 1);
    assert!(
        load.diagnostics()
            .iter()
            .any(|d| d.code == RuleDiagnosticCode::CorrelationNotEvaluated)
    );
    let engine = RsigmaEngine::build(&load).unwrap();
    assert_eq!(engine.rules().len(), 1);
}

#[test]
fn a_rule_that_fails_validation_is_reported_as_a_structured_diagnostic() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad_condition.yml");
    fs::write(
        &path,
        "title: Bad\nid: 33333333-3333-4333-8333-333333333333\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: missing_selection\n",
    )
    .unwrap();
    let load = load_rules(&path, &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 0);
    let diagnostics = load.diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, RuleDiagnosticCode::Engine);
    assert!(
        diagnostics[0]
            .message
            .contains("unknown detection identifier")
    );
}

#[test]
fn multiple_distinct_rules_are_all_evaluated() {
    let events = canonical_events();
    let dir = tempdir().unwrap();
    let first = dir.path().join("a.yml");
    let second = dir.path().join("b.yml");
    fs::write(
        &first,
        "title: A\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    CommandLine|contains: whoami\n  condition: s\n",
    )
    .unwrap();
    fs::write(
        &second,
        "title: B\nid: 22222222-2222-4222-8222-222222222222\nlogsource:\n  category: test\ndetection:\n  s:\n    Image|endswith: cmd.exe\n  condition: s\n",
    )
    .unwrap();
    let load = load_rules_from_paths(&[first, second], &RuleLimits::default()).unwrap();
    let engine = RsigmaEngine::build(&load).unwrap();
    assert_eq!(engine.rules().len(), 2);

    // evt-001 casa com as duas regras (whoami + imagem cmd.exe).
    let outcomes = engine.evaluate(&events["evt-001"]);
    assert_eq!(outcomes.len(), 2);
    assert!(
        outcomes
            .iter()
            .all(|outcome| { matches!(outcome.outcome, Outcome::Match { .. }) })
    );

    // evt-009 (notepad.exe) não casa com nenhuma regra.
    let outcomes = engine.evaluate(&events["evt-009"]);
    assert_eq!(outcomes.len(), 2);
    assert!(
        outcomes
            .iter()
            .all(|outcome| matches!(outcome.outcome, Outcome::NoMatch))
    );
}

#[test]
fn filter_rules_are_parsed_but_not_applied() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("with_filter.yml");
    fs::write(
        &path,
        "title: Base\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: s\n---\ntitle: My Filter\nlogsource:\n  category: test\nfilter:\n  rules:\n    - 11111111-1111-4111-8111-111111111111\n  sel:\n    User: svc_account\n  condition: not sel\n",
    )
    .unwrap();
    let load = load_rules(&path, &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 1);
    assert!(
        load.diagnostics()
            .iter()
            .any(|d| d.code == RuleDiagnosticCode::FilterNotEvaluated)
    );
    // O filtro não é aplicado; a regra base continua avaliável.
    let engine = RsigmaEngine::build(&load).unwrap();
    assert_eq!(engine.rules().len(), 1);
}

#[test]
fn parser_warnings_are_surfaced_as_non_fatal_diagnostics() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("warn.yml");
    fs::write(
        &path,
        "title: W\nid: 44444444-4444-4444-8444-444444444444\nstatus: unknown\nlogsource:\n  category: test\ndetection:\n  s:\n    f: v\n  condition: s\n",
    )
    .unwrap();
    let load = load_rules(&path, &RuleLimits::default()).unwrap();
    assert_eq!(load.rules().count(), 1);
    assert!(
        load.diagnostics()
            .iter()
            .any(|d| d.code == RuleDiagnosticCode::ParserWarning)
    );
}
