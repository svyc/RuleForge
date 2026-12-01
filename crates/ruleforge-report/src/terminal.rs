//! Resumo de terminal do relatório.

use std::fmt::Write;

use crate::model::{Metric, Report};

/// Renderiza um resumo em texto plano (sem cores) do relatório.
pub fn to_terminal(report: &Report) -> String {
    let mut output = String::new();
    for rule in &report.rules {
        let matrix = &rule.matrix;
        let _ = writeln!(output, "{} ({})", rule.title, rule.rule_ref);
        let _ = writeln!(
            output,
            "  TP={} FP={} TN={} FN={} errors={} excluded={}",
            matrix.tp, matrix.fp, matrix.tn, matrix.fn_, matrix.errors, matrix.excluded
        );
        let _ = writeln!(
            output,
            "  precision={} recall={} f1={} fpr={} accuracy={}",
            metric_text(&rule.metrics.precision),
            metric_text(&rule.metrics.recall),
            metric_text(&rule.metrics.f1),
            metric_text(&rule.metrics.fpr),
            metric_text(&rule.metrics.accuracy),
        );
        if rule.degraded {
            let _ = writeln!(output, "  (degraded: evaluation errors present)");
        }
    }
    output
}

fn metric_text(metric: &Metric) -> String {
    match (metric.value, metric.reason) {
        (Some(value), _) => format!("{value}"),
        (None, Some(reason)) => format!("null ({reason})"),
        (None, None) => "null".to_owned(),
    }
}
