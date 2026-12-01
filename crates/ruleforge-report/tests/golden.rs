//! Golden do relatório: JSON estável byte a byte e resumo de terminal.

use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

use ruleforge_core::{metrics::ConfusionMatrix, model::ExclusionReason};
use ruleforge_report::{
    CreatedAt, DatasetInfo, MatrixReport, MetricsReport, REPORT_SCHEMA_VERSION, Report, RuleReport,
    to_json, to_markdown, to_terminal,
};

fn build_report() -> Report {
    let matrix = ConfusionMatrix {
        tp: 5,
        fp: 2,
        tn: 2,
        fn_: 0,
        errors: 0,
        excluded: BTreeMap::from([(ExclusionReason::NotApplicable, 1)]),
    };
    let metrics = MetricsReport::from_matrix(&matrix);
    Report {
        schema_version: REPORT_SCHEMA_VERSION,
        tool_version: "1.0.0".to_owned(),
        engine_version: "rsigma 0.28.0".to_owned(),
        created_at: CreatedAt::from_system_time(UNIX_EPOCH + Duration::from_secs(1_796_032_800)),
        dataset: DatasetInfo {
            path: "docs/examples/datasets/process_creation_demo.jsonl".to_owned(),
            dataset_hash: "e54842820357afb9d3e0eb43064ea36596b4df14b9fc2f51d30cdebb93e5505a"
                .to_owned(),
            event_count: 10,
        },
        rules: vec![RuleReport {
            rule_ref: "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab".to_owned(),
            title: "Suspicious Whoami Execution".to_owned(),
            level: Some("medium".to_owned()),
            degraded: false,
            matrix: MatrixReport {
                tp: 5,
                fp: 2,
                tn: 2,
                fn_: 0,
                errors: 0,
                excluded: 1,
            },
            metrics,
            excluded_by_reason: BTreeMap::from([("not_applicable".to_owned(), 1)]),
            regression: None,
        }],
        baseline: None,
        dataset_errors: vec![],
        rule_diagnostics: vec![],
    }
}

#[test]
fn report_json_is_stable() {
    let report = build_report();
    let json = to_json(&report).unwrap();
    assert_eq!(
        json,
        include_str!("fixtures/report_v1.json").trim_end(),
        "report JSON drifted from the golden"
    );
}

#[test]
fn terminal_summary_lists_each_rule() {
    let text = to_terminal(&build_report());
    assert!(
        text.contains("49e1f2c3-8a9b-4c1d-9e2f-0123456789ab"),
        "text: {text}"
    );
    assert!(text.contains("TP=5 FP=2 TN=2 FN=0"), "text: {text}");
    assert!(
        text.contains("precision=0.7142857142857143"),
        "text: {text}"
    );
}

#[test]
fn markdown_contains_limitation_text() {
    let text = to_markdown(&build_report());
    assert!(
        text.contains("## Limitação de interpretação"),
        "text: {text}"
    );
    assert!(text.contains("não constituem garantia"), "text: {text}");
    assert!(
        text.contains("49e1f2c3-8a9b-4c1d-9e2f-0123456789ab"),
        "text: {text}"
    );
}

// Gera o golden `report_v1.json` quando executado manualmente com
// `cargo test -p ruleforge-report --test golden bless_report_json -- --ignored`.
#[test]
#[ignore]
fn bless_report_json() {
    let report = build_report();
    let json = to_json(&report).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/report_v1.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, format!("{json}\n")).unwrap();
    eprintln!("wrote golden to {}", path.display());
}
