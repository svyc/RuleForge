//! Renderizador Markdown do relatório.

use std::fmt::Write;

use crate::model::{Metric, Report};

/// Texto fixo de limitação de interpretação (presente em todo relatório).
pub const LIMITATION_TEXT: &str = "As métricas refletem o comportamento das regras sobre o dataset declarado, \
     em um motor e versão específicos; não constituem garantia de eficácia em produção.";

/// Renderiza o relatório em Markdown.
pub fn to_markdown(report: &Report) -> String {
    let mut output = String::new();
    let _ = writeln!(output, "# Relatório RuleForge");
    let _ = writeln!(output);
    let _ = writeln!(output, "- Motor: {}", report.engine_version);
    let _ = writeln!(
        output,
        "- Dataset: {} ({} eventos)",
        report.dataset.path, report.dataset.event_count
    );
    let _ = writeln!(output);

    for (heading, diagnostics) in [
        ("Erros do dataset", &report.dataset_errors),
        ("Diagnósticos das regras", &report.rule_diagnostics),
    ] {
        if diagnostics.is_empty() {
            continue;
        }
        let _ = writeln!(output, "## {heading}\n");
        for diagnostic in diagnostics {
            for line in diagnostic.lines() {
                let _ = writeln!(output, "    {line}");
            }
        }
        let _ = writeln!(output);
    }

    for rule in &report.rules {
        let _ = writeln!(output, "## {} ({})", rule.title, rule.rule_ref);
        let _ = writeln!(output);
        let matrix = &rule.matrix;
        let _ = writeln!(output, "| TP | FP | TN | FN | erros | excluídos |");
        let _ = writeln!(output, "|---|---|---|---|---|---|");
        let _ = writeln!(
            output,
            "| {} | {} | {} | {} | {} | {} |",
            matrix.tp, matrix.fp, matrix.tn, matrix.fn_, matrix.errors, matrix.excluded
        );
        let _ = writeln!(output);
        let _ = writeln!(output, "| métrica | valor |");
        let _ = writeln!(output, "|---|---|");
        for (name, metric) in [
            ("precision", &rule.metrics.precision),
            ("recall", &rule.metrics.recall),
            ("f1", &rule.metrics.f1),
            ("fpr", &rule.metrics.fpr),
            ("accuracy", &rule.metrics.accuracy),
        ] {
            let _ = writeln!(output, "| {name} | {} |", metric_text(metric));
        }
        let _ = writeln!(output);

        if let Some(regression) = &rule.regression {
            if !regression.deltas.is_empty() {
                let _ = writeln!(output, "### Deltas vs baseline\n");
                let _ = writeln!(output, "| evento | antes | depois | classificação |");
                let _ = writeln!(output, "|---|---|---|---|");
                for delta in &regression.deltas {
                    let _ = writeln!(
                        output,
                        "| {} | {} | {} | {} |",
                        delta.event_id,
                        delta.before,
                        delta.after,
                        delta.kind.as_str()
                    );
                }
                let _ = writeln!(output);
            }

            let _ = writeln!(output, "### Gates de regressão\n");
            let _ = writeln!(output, "| Gate | Resultado |");
            let _ = writeln!(output, "|---|---|");
            for (name, verdict) in [
                ("fail_on_new_fn", regression.fail_on_new_fn),
                (
                    "fail_on_evaluation_error",
                    regression.fail_on_evaluation_error,
                ),
                ("warn_on_new_fp", regression.warn_on_new_fp),
                ("max_recall_drop_pct", regression.max_recall_drop_pct),
            ] {
                let _ = writeln!(output, "| {name} | {} |", verdict.as_str());
            }
            let _ = writeln!(output);
        }
    }

    let _ = writeln!(output, "## Limitação de interpretação");
    let _ = writeln!(output);
    let _ = writeln!(output, "{LIMITATION_TEXT}");
    output
}

fn metric_text(metric: &Metric) -> String {
    match (metric.value, metric.reason) {
        (Some(value), _) => format!("{value}"),
        (None, Some(reason)) => format!("null ({reason})"),
        (None, None) => "null".to_owned(),
    }
}
