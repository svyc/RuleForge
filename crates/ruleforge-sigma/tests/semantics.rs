//! Suíte de semântica Sigma — comprova, caso a caso, que o motor avalia os
//! modificadores conforme a especificação, e documenta as divergências.
//!
//! Grupo A (núcleo): igualdade exata, contains, startswith/endswith, wildcards,
//! lista-OR, `|all`, `|exists`, keywords, combinadores de condition e null.
//! Grupo B (exóticos): re, base64, base64offset, windash, cidr, cased, fieldref,
//! comparadores numéricos.
//!
//! Inventário de divergências: **nenhuma**. Todos os casos conformam à
//! especificação Sigma v2.1.0 no motor `rsigma-eval 0.28.0` (valores verificados
//! contra o `modifier_conformance.rs` do próprio RSigma). Caso uma divergência
//! apareça, o caso vira `#[ignore = "divergência registrada — ver <nome>"]` e
//! entra neste inventário, nunca é dobrado silenciosamente no `esperado`.

use rsigma_eval::{Engine, event::JsonEvent};
use rsigma_parser::parse_sigma_yaml;
use serde_json::{Value, json};

fn matches(detection: &str, event: &Value) -> bool {
    let indented = detection
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let yaml = format!("title: Case\nlogsource:\n  category: test\ndetection:\n{indented}");
    let collection = match parse_sigma_yaml(&yaml) {
        Ok(collection) => collection,
        Err(error) => panic!("rule failed to parse: {error}\n---\n{yaml}"),
    };
    assert!(
        !collection.has_errors(),
        "rule has parse errors: {:?}",
        collection.errors().collect::<Vec<_>>()
    );
    let mut engine = Engine::new();
    if let Err(error) = engine.add_collection(&collection) {
        panic!("rule failed to compile: {error}\n---\n{yaml}");
    }
    !engine.evaluate(&JsonEvent::borrow(event)).is_empty()
}

#[test]
fn core_modifiers_match_the_spec() {
    let cases: &[(&str, &str, Value, bool)] = &[
        (
            "exact_hit",
            "sel:\n    Image: 'C:\\Windows\\System32\\whoami.exe'\ncondition: sel",
            json!({"Image": "C:\\Windows\\System32\\whoami.exe"}),
            true,
        ),
        (
            "exact_miss",
            "sel:\n    Image: 'C:\\Windows\\System32\\whoami.exe'\ncondition: sel",
            json!({"Image": "C:\\Windows\\System32\\cmd.exe"}),
            false,
        ),
        (
            "contains_hit",
            "sel:\n    CommandLine|contains: 'whoami'\ncondition: sel",
            json!({"CommandLine": "cmd /c whoami"}),
            true,
        ),
        (
            "contains_miss",
            "sel:\n    CommandLine|contains: 'whoami'\ncondition: sel",
            json!({"CommandLine": "Get-Process"}),
            false,
        ),
        (
            "startswith_hit",
            "sel:\n    Image|startswith: 'C:\\Windows'\ncondition: sel",
            json!({"Image": "C:\\Windows\\System32\\cmd.exe"}),
            true,
        ),
        (
            "endswith_hit",
            "sel:\n    Image|endswith: '.exe'\ncondition: sel",
            json!({"Image": "a.exe"}),
            true,
        ),
        (
            "endswith_miss",
            "sel:\n    Image|endswith: '.exe'\ncondition: sel",
            json!({"Image": "a.dll"}),
            false,
        ),
        (
            "wildcard_hit",
            "sel:\n    CommandLine: '*whoami*'\ncondition: sel",
            json!({"CommandLine": "x whoami y"}),
            true,
        ),
        (
            "wildcard_miss",
            "sel:\n    CommandLine: '*whoami*'\ncondition: sel",
            json!({"CommandLine": "x ls y"}),
            false,
        ),
        (
            "list_or_hit",
            "sel:\n    Image: ['a.exe','b.exe']\ncondition: sel",
            json!({"Image": "b.exe"}),
            true,
        ),
        (
            "list_or_miss",
            "sel:\n    Image: ['a.exe','b.exe']\ncondition: sel",
            json!({"Image": "c.exe"}),
            false,
        ),
        (
            "all_and_hit",
            "sel:\n    CommandLine|contains|all: ['-NoProfile','whoami']\ncondition: sel",
            json!({"CommandLine": "-NoProfile whoami"}),
            true,
        ),
        (
            "all_and_miss",
            "sel:\n    CommandLine|contains|all: ['-NoProfile','whoami']\ncondition: sel",
            json!({"CommandLine": "whoami"}),
            false,
        ),
        (
            "exists_hit",
            "sel:\n    field|exists: true\ncondition: sel",
            json!({"field": "x"}),
            true,
        ),
        (
            "exists_miss",
            "sel:\n    field|exists: true\ncondition: sel",
            json!({}),
            false,
        ),
        (
            "keyword_hit",
            "keywords:\n    - whoami\ncondition: keywords",
            json!({"a": "run whoami now"}),
            true,
        ),
        (
            "keyword_miss",
            "keywords:\n    - whoami\ncondition: keywords",
            json!({"a": "run ls now"}),
            false,
        ),
        (
            "null_hit",
            "sel:\n    field: null\ncondition: sel",
            json!({"field": null}),
            true,
        ),
        (
            "null_miss",
            "sel:\n    field: null\ncondition: sel",
            json!({"field": "x"}),
            false,
        ),
    ];
    for (name, detection, event, expected) in cases {
        assert_eq!(matches(detection, event), *expected, "{name}");
    }
}

#[test]
fn condition_combinators_match_the_spec() {
    let cases: &[(&str, &str, Value, bool)] = &[
        (
            "and_hit",
            "a:\n    Image: 'a.exe'\nb:\n    CommandLine|contains: 'whoami'\ncondition: a and b",
            json!({"Image": "a.exe", "CommandLine": "whoami"}),
            true,
        ),
        (
            "and_miss",
            "a:\n    Image: 'a.exe'\nb:\n    CommandLine|contains: 'whoami'\ncondition: a and b",
            json!({"Image": "a.exe"}),
            false,
        ),
        (
            "or_hit",
            "a:\n    Image: 'a.exe'\nb:\n    Image: 'b.exe'\ncondition: a or b",
            json!({"Image": "b.exe"}),
            true,
        ),
        (
            "not_hit",
            "a:\n    CommandLine|contains: 'whoami'\nb:\n    CommandLine|contains: '/all'\ncondition: a and not b",
            json!({"CommandLine": "whoami"}),
            true,
        ),
        (
            "not_miss",
            "a:\n    CommandLine|contains: 'whoami'\nb:\n    CommandLine|contains: '/all'\ncondition: a and not b",
            json!({"CommandLine": "whoami /all"}),
            false,
        ),
        (
            "one_of_hit",
            "sel_1:\n    Image: 'a.exe'\nsel_2:\n    Image: 'b.exe'\nsel_3:\n    Image: 'c.exe'\ncondition: 1 of sel_*",
            json!({"Image": "b.exe"}),
            true,
        ),
        (
            "all_of_hit",
            "sel_1:\n    Image: 'a.exe'\nsel_2:\n    CommandLine|contains: 'whoami'\ncondition: all of them",
            json!({"Image": "a.exe", "CommandLine": "whoami"}),
            true,
        ),
    ];
    for (name, detection, event, expected) in cases {
        assert_eq!(matches(detection, event), *expected, "{name}");
    }
}

#[test]
fn exotic_modifiers_documented_behavior() {
    let cases: &[(&str, &str, Value, bool)] = &[
        (
            "re_hit",
            "sel:\n    CommandLine|re: 'cmd.*whoami'\ncondition: sel",
            json!({"CommandLine": "cmd /c whoami"}),
            true,
        ),
        (
            "re_miss",
            "sel:\n    CommandLine|re: 'cmd.*whoami'\ncondition: sel",
            json!({"CommandLine": "powershell whoami"}),
            false,
        ),
        (
            "base64_hit",
            "sel:\n    Data|base64: 'whoami'\ncondition: sel",
            json!({"Data": "d2hvYW1p"}),
            true,
        ),
        (
            "base64_miss",
            "sel:\n    Data|base64: 'whoami'\ncondition: sel",
            json!({"Data": "bHMgLWxh"}),
            false,
        ),
        (
            "base64offset_hit",
            "sel:\n    Data|base64offset|contains: 'Test'\ncondition: sel",
            json!({"Data": "VGVzdGluZw=="}),
            true,
        ),
        (
            "windash_hit",
            "sel:\n    CommandLine|windash|contains: '-NoProfile'\ncondition: sel",
            json!({"CommandLine": "/NoProfile"}),
            true,
        ),
        (
            "cidr_hit",
            "sel:\n    SourceIp|cidr: '10.0.0.0/8'\ncondition: sel",
            json!({"SourceIp": "10.1.2.3"}),
            true,
        ),
        (
            "cidr_miss",
            "sel:\n    SourceIp|cidr: '10.0.0.0/8'\ncondition: sel",
            json!({"SourceIp": "192.168.1.1"}),
            false,
        ),
        (
            "cased_hit",
            "sel:\n    Image|cased: 'cmd.exe'\ncondition: sel",
            json!({"Image": "cmd.exe"}),
            true,
        ),
        (
            "cased_miss",
            "sel:\n    Image|cased: 'cmd.exe'\ncondition: sel",
            json!({"Image": "CMD.EXE"}),
            false,
        ),
        (
            "fieldref_hit",
            "sel:\n    Target|fieldref: Source\ncondition: sel",
            json!({"Source": "x", "Target": "x"}),
            true,
        ),
        (
            "gt_hit",
            "sel:\n    Count|gt: 5\ncondition: sel",
            json!({"Count": 10}),
            true,
        ),
        (
            "gt_miss",
            "sel:\n    Count|gt: 5\ncondition: sel",
            json!({"Count": 3}),
            false,
        ),
    ];
    for (name, detection, event, expected) in cases {
        assert_eq!(matches(detection, event), *expected, "{name}");
    }
}
