//! Integração da CLI `ruleforge eval`: saída e exit codes.

use std::{fs, path::Path, process::Command};

use tempfile::tempdir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruleforge")
}

fn run(args: &[&str]) -> (String, String, i32) {
    let output = match Command::new(bin()).args(args).output() {
        Ok(output) => output,
        Err(error) => panic!("failed to run ruleforge: {error}"),
    };
    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.code().unwrap_or(-1),
    )
}

fn examples() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

const RULE_ID: &str = "49e1f2c3-8a9b-4c1d-9e2f-0123456789ab";

const DEMO_RULE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/examples/rules/whoami_v1.yml"
);
const DEMO_DATASET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/examples/datasets/process_creation_demo.jsonl"
);

fn create_demo_baseline(path: &Path) {
    let (_, stderr, code) = run(&[
        "baseline",
        "create",
        "--rules",
        DEMO_RULE,
        "--dataset",
        DEMO_DATASET,
        "-o",
        &path.to_string_lossy(),
    ]);
    assert_eq!(code, 0, "{stderr}");
}

#[test]
fn eval_prints_canonical_matches() {
    let rules = examples()
        .join("../../docs/examples/rules/whoami_v1.yml")
        .to_string_lossy()
        .to_string();
    let dataset = examples()
        .join("../../docs/examples/datasets/process_creation_demo.jsonl")
        .to_string_lossy()
        .to_string();
    let (stdout, stderr, code) = run(&["eval", "--rules", &rules, "--dataset", &dataset]);

    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains(RULE_ID), "stdout: {stdout}");
    for id in [
        "evt-001", "evt-002", "evt-003", "evt-004", "evt-005", "evt-007", "evt-008",
    ] {
        assert!(
            stdout.contains(&format!("{id} match")),
            "missing {id} match: {stdout}"
        );
    }
    for id in ["evt-006", "evt-009", "evt-010"] {
        assert!(
            stdout.contains(&format!("{id} no_match")),
            "missing {id} no_match: {stdout}"
        );
    }
}

#[test]
fn a_rule_with_no_matches_still_exits_zero() {
    let dir = tempdir().unwrap();
    let rule = dir.path().join("never.yml");
    fs::write(
        &rule,
        "title: Never\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'nonexistent.exe'\n  condition: s\n",
    )
    .unwrap();
    let dataset = dir.path().join("d.jsonl");
    fs::write(
        &dataset,
        "{\"schema_version\":1,\"event_id\":\"evt-001\",\"event\":{\"Image\":\"cmd.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n",
    )
    .unwrap();
    let (stdout, _stderr, code) = run(&[
        "eval",
        "--rules",
        rule.to_str().unwrap(),
        "--dataset",
        dataset.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(stdout.contains("evt-001 no_match"), "stdout: {stdout}");
}

#[test]
fn a_rule_without_id_uses_the_file_slug() {
    let dir = tempdir().unwrap();
    let rule = dir.path().join("my_rule.yml");
    fs::write(
        &rule,
        "title: No Id\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'cmd.exe'\n  condition: s\n",
    )
    .unwrap();
    let dataset = dir.path().join("d.jsonl");
    fs::write(
        &dataset,
        "{\"schema_version\":1,\"event_id\":\"evt-001\",\"event\":{\"Image\":\"cmd.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n",
    )
    .unwrap();
    let (stdout, _stderr, code) = run(&[
        "eval",
        "--rules",
        rule.to_str().unwrap(),
        "--dataset",
        dataset.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(stdout.contains("(my_rule)"), "stdout: {stdout}");
}

#[test]
fn a_rules_directory_is_evaluated_recursively() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("a.yml"),
        "title: A\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'a.exe'\n  condition: s\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("b.yml"),
        "title: B\nid: 22222222-2222-4222-8222-222222222222\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'b.exe'\n  condition: s\n",
    )
    .unwrap();
    let dataset = dir.path().join("d.jsonl");
    fs::write(
        &dataset,
        "{\"schema_version\":1,\"event_id\":\"evt-001\",\"event\":{\"Image\":\"a.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n",
    )
    .unwrap();
    let (stdout, _stderr, code) = run(&[
        "eval",
        "--rules",
        dir.path().to_str().unwrap(),
        "--dataset",
        dataset.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("(11111111-1111-4111-8111-111111111111)"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("(22222222-2222-4222-8222-222222222222)"),
        "stdout: {stdout}"
    );
}

#[test]
fn a_non_matching_event_reports_no_match_per_rule() {
    let dir = tempdir().unwrap();
    let rule = dir.path().join("a.yml");
    fs::write(
        &rule,
        "title: A\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'a.exe'\n  condition: s\n",
    )
    .unwrap();
    let dataset = dir.path().join("d.jsonl");
    fs::write(
        &dataset,
        "{\"schema_version\":1,\"event_id\":\"evt-001\",\"event\":{\"Image\":\"a.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n{\"schema_version\":1,\"event_id\":\"evt-002\",\"event\":{\"Image\":\"b.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n",
    )
    .unwrap();
    let (stdout, _stderr, code) = run(&[
        "eval",
        "--rules",
        rule.to_str().unwrap(),
        "--dataset",
        dataset.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(stdout.contains("evt-001 match"), "stdout: {stdout}");
    assert!(stdout.contains("evt-002 no_match"), "stdout: {stdout}");
}

#[test]
fn duplicate_ids_are_reported_and_exit_two() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("a.yml"),
        format!("title: A\nid: {RULE_ID}\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'a.exe'\n  condition: s\n"),
    )
    .unwrap();
    fs::write(
        dir.path().join("b.yml"),
        format!("title: B\nid: {RULE_ID}\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'b.exe'\n  condition: s\n"),
    )
    .unwrap();
    let dataset = dir.path().join("d.jsonl");
    fs::write(
        &dataset,
        "{\"schema_version\":1,\"event_id\":\"evt-001\",\"event\":{\"Image\":\"a.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n",
    )
    .unwrap();
    let (_stdout, stderr, code) = run(&[
        "eval",
        "--rules",
        dir.path().to_str().unwrap(),
        "--dataset",
        dataset.to_str().unwrap(),
    ]);
    assert_eq!(code, 2);
    assert!(stderr.contains("RF-RU-001"), "stderr: {stderr}");
}

#[test]
fn a_parser_warning_does_not_fail_eval() {
    let dir = tempdir().unwrap();
    let rule = dir.path().join("warn.yml");
    fs::write(
        &rule,
        "title: Warn\nid: 11111111-1111-4111-8111-111111111111\nstatus: unknown\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'cmd.exe'\n  condition: s\n",
    )
    .unwrap();
    let dataset = dir.path().join("d.jsonl");
    fs::write(
        &dataset,
        "{\"schema_version\":1,\"event_id\":\"evt-001\",\"event\":{\"Image\":\"cmd.exe\"},\"labels\":{\"classification\":\"unknown\"}}\n",
    )
    .unwrap();
    let (stdout, _stderr, code) = run(&[
        "eval",
        "--rules",
        rule.to_str().unwrap(),
        "--dataset",
        dataset.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "stdout: {stdout}");
    assert!(stdout.contains("evt-001 match"), "stdout: {stdout}");
}

#[test]
fn a_missing_dataset_exits_two() {
    let dir = tempdir().unwrap();
    let rule = dir.path().join("a.yml");
    fs::write(
        &rule,
        "title: A\nid: 11111111-1111-4111-8111-111111111111\nlogsource:\n  category: test\ndetection:\n  s:\n    Image: 'a.exe'\n  condition: s\n",
    )
    .unwrap();
    let (_stdout, _stderr, code) = run(&[
        "eval",
        "--rules",
        rule.to_str().unwrap(),
        "--dataset",
        dir.path().join("missing.jsonl").to_str().unwrap(),
    ]);
    assert_eq!(code, 2);
}

#[test]
fn test_writes_canonical_report() {
    let dir = tempdir().unwrap();
    let rules = examples()
        .join("../../docs/examples/rules/whoami_v1.yml")
        .to_string_lossy()
        .to_string();
    let dataset = examples()
        .join("../../docs/examples/datasets/process_creation_demo.jsonl")
        .to_string_lossy()
        .to_string();
    let (stdout, stderr, code) = run(&[
        "test",
        "--rules",
        &rules,
        "--dataset",
        &dataset,
        "--report-dir",
        dir.path().to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains(RULE_ID), "stdout: {stdout}");

    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("report.json")).unwrap()).unwrap();
    assert_eq!(report["schema_version"].as_u64(), Some(1));
    let rule = &report["rules"][0];
    assert_eq!(rule["rule_ref"].as_str(), Some(RULE_ID));
    assert_eq!(rule["matrix"]["tp"].as_u64(), Some(5));
    assert_eq!(rule["matrix"]["fp"].as_u64(), Some(2));
    assert_eq!(rule["matrix"]["tn"].as_u64(), Some(2));
    assert_eq!(rule["matrix"]["fn"].as_u64(), Some(0));
    assert_eq!(
        rule["metrics"]["precision"]["value"].as_f64(),
        Some(0.7142857142857143)
    );
}

#[test]
fn test_reports_invalid_inputs() {
    let dir = tempdir().unwrap();
    let dataset = examples()
        .join("../../docs/examples/datasets/process_creation_demo.jsonl")
        .to_string_lossy()
        .to_string();
    let (_stdout, _stderr, code) = run(&[
        "test",
        "--rules",
        dir.path().join("missing.yml").to_str().unwrap(),
        "--dataset",
        &dataset,
    ]);
    assert_eq!(code, 2);
}

#[test]
fn test_with_baseline_reports_regression_and_exits_one() {
    let dir = tempdir().unwrap();
    let v1 = examples()
        .join("../../docs/examples/rules/whoami_v1.yml")
        .to_string_lossy()
        .to_string();
    let v2 = examples()
        .join("../../docs/examples/rules/whoami_v2.yml")
        .to_string_lossy()
        .to_string();
    let dataset = examples()
        .join("../../docs/examples/datasets/process_creation_demo.jsonl")
        .to_string_lossy()
        .to_string();
    let baseline = dir.path().join("baseline.json");

    let (_stdout, _stderr, code) = run(&[
        "baseline",
        "create",
        "--rules",
        &v1,
        "--dataset",
        &dataset,
        "-o",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);

    let (stdout, stderr, code) = run(&[
        "test",
        "--rules",
        &v2,
        "--dataset",
        &dataset,
        "--baseline",
        baseline.to_str().unwrap(),
        "--report-dir",
        dir.path().to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "stderr: {stderr} stdout: {stdout}");
    assert!(stdout.contains("detection_lost"), "stdout: {stdout}");
    assert!(stdout.contains("evt-004"), "stdout: {stdout}");
    assert!(stdout.contains("noise_removed"), "stdout: {stdout}");

    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("report.json")).unwrap()).unwrap();
    let deltas = report["rules"][0]["regression"]["deltas"]
        .as_array()
        .unwrap();
    assert_eq!(deltas.len(), 2);
    assert_eq!(deltas[0]["event_id"], "evt-004");
    assert_eq!(deltas[0]["kind"], "detection_lost");
    assert_eq!(deltas[1]["event_id"], "evt-007");
    assert_eq!(deltas[1]["kind"], "noise_removed");
    assert_eq!(report["rules"][0]["regression"]["fail_on_new_fn"], "fail");
    let markdown = fs::read_to_string(dir.path().join("report.md")).unwrap();
    assert!(markdown.contains("| fail_on_new_fn | FAIL |"), "{markdown}");
}

#[test]
fn baseline_comparison_rejects_unsupported_schema_as_invalid_input() {
    let dir = tempdir().unwrap();
    let baseline = dir.path().join("baseline.json");
    create_demo_baseline(&baseline);
    let mut snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(&baseline).unwrap()).unwrap();
    snapshot["schema_version"] = 99.into();
    fs::write(&baseline, snapshot.to_string()).unwrap();

    let (_, stderr, code) = run(&[
        "baseline",
        "check",
        "--rules",
        DEMO_RULE,
        "--dataset",
        DEMO_DATASET,
        "--baseline",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("schema_version 99"), "{stderr}");
}

#[test]
fn the_documented_baseline_can_be_read_by_the_cli() {
    let baseline = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/examples/outputs/baseline_v1.json"
    );
    let (_, stderr, code) = run(&[
        "baseline",
        "check",
        "--rules",
        DEMO_RULE,
        "--dataset",
        DEMO_DATASET,
        "--baseline",
        baseline,
    ]);
    assert_eq!(code, 0, "{stderr}");
}

#[test]
fn baseline_comparison_rejects_rules_without_a_common_reference() {
    let dir = tempdir().unwrap();
    let baseline = dir.path().join("baseline.json");
    create_demo_baseline(&baseline);
    let other = dir.path().join("other.yml");
    let rule = fs::read_to_string(DEMO_RULE).unwrap();
    fs::write(
        &other,
        rule.replace(RULE_ID, "11111111-1111-4111-8111-111111111111"),
    )
    .unwrap();

    let (_, stderr, code) = run(&[
        "baseline",
        "check",
        "--rules",
        other.to_str().unwrap(),
        "--dataset",
        DEMO_DATASET,
        "--baseline",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("no rules in common"), "{stderr}");
}

#[test]
fn test_with_baseline_writes_partial_report_for_recoverable_input_errors() {
    let dir = tempdir().unwrap();
    let baseline = dir.path().join("baseline.json");
    create_demo_baseline(&baseline);
    let dataset = dir.path().join("partial.jsonl");
    let mut data = fs::read_to_string(DEMO_DATASET).unwrap();
    data.push_str("not-json\n");
    fs::write(&dataset, data).unwrap();

    let (_, stderr, code) = run(&[
        "test",
        "--rules",
        DEMO_RULE,
        "--dataset",
        dataset.to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
        "--report-dir",
        dir.path().to_str().unwrap(),
    ]);
    assert_eq!(code, 2, "{stderr}");
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("report.json")).unwrap()).unwrap();
    assert!(report.get("baseline").is_none());
    assert_eq!(report["dataset"]["event_count"], 10);
    assert_eq!(report["dataset_errors"].as_array().unwrap().len(), 1);
    let markdown = fs::read_to_string(dir.path().join("report.md")).unwrap();
    assert!(markdown.contains("RF-DS-001"), "{markdown}");
    assert!(markdown.contains("partial.jsonl:11"), "{markdown}");
}

#[test]
fn config_rejects_recall_thresholds_outside_percentage_range() {
    let dir = tempdir().unwrap();
    let config = dir.path().join("ruleforge.json");
    for threshold in [-1, 101] {
        fs::write(
            &config,
            format!(r#"{{"gates":{{"max_recall_drop_pct":{threshold}}}}}"#),
        )
        .unwrap();
        let (_, stderr, code) = run(&[
            "dataset",
            "check",
            "--dataset",
            DEMO_DATASET,
            "--config",
            config.to_str().unwrap(),
        ]);
        assert_eq!(code, 2, "threshold {threshold}: {stderr}");
        assert!(stderr.contains("max_recall_drop_pct"), "{stderr}");
    }
}

#[test]
fn baseline_check_rejects_a_changed_dataset() {
    let dir = tempdir().unwrap();
    let v1 = examples()
        .join("../../docs/examples/rules/whoami_v1.yml")
        .to_string_lossy()
        .to_string();
    let dataset = examples()
        .join("../../docs/examples/datasets/process_creation_demo.jsonl")
        .to_string_lossy()
        .to_string();
    let baseline = dir.path().join("baseline.json");

    run(&[
        "baseline",
        "create",
        "--rules",
        &v1,
        "--dataset",
        &dataset,
        "-o",
        baseline.to_str().unwrap(),
    ]);

    // Altera o dataset (remove a última linha).
    let mut lines: Vec<String> = fs::read_to_string(&dataset)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    lines.pop();
    let changed = dir.path().join("changed.jsonl");
    fs::write(&changed, lines.join("\n") + "\n").unwrap();

    let (_stdout, stderr, code) = run(&[
        "baseline",
        "check",
        "--rules",
        &v1,
        "--dataset",
        changed.to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(code, 2);
    assert!(stderr.contains("re-create"), "stderr: {stderr}");
}

#[test]
fn validate_and_dataset_check_report_diagnostics() {
    let dir = tempdir().unwrap();
    let v1 = examples()
        .join("../../docs/examples/rules/whoami_v1.yml")
        .to_string_lossy()
        .to_string();

    let (_stdout, _stderr, code) = run(&["validate", "--rules", &v1]);
    assert_eq!(code, 0);

    // Dataset com referência a regra inexistente → aviso RF-DS-010.
    let orphan = dir.path().join("orphan.jsonl");
    fs::write(
        &orphan,
        "{\"schema_version\":1,\"event_id\":\"e\",\"event\":{\"a\":1},\"labels\":{\"classification\":\"unknown\"},\"expectations\":[{\"rule_ref\":\"ghost_rule\",\"applicable\":true,\"expected\":\"match\"}]}\n",
    )
    .unwrap();
    let (stdout, stderr, code) = run(&[
        "test",
        "--rules",
        &v1,
        "--dataset",
        orphan.to_str().unwrap(),
        "--report-dir",
        dir.path().to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(stdout.contains("excluded=1"), "stdout: {stdout}");
    assert!(stderr.contains("RF-DS-010"), "stderr: {stderr}");
    assert!(stderr.contains("ghost_rule"), "stderr: {stderr}");
}
