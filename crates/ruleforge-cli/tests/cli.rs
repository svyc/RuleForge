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
