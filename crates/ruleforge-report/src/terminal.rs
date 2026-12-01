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
        if let Some(regression) = &rule.regression {
            let _ = writeln!(output, "  regression vs baseline:");
            for delta in &regression.deltas {
                let _ = writeln!(
                    output,
                    "    {:<18} {} (expected {})",
                    delta.kind.as_str(),
                    delta.event_id,
                    delta.expected
                );
            }
            if !regression.metric_deltas.is_empty() {
                let _ = write!(output, "    metrics_delta    ");
                for delta in &regression.metric_deltas {
                    let _ = write!(
                        output,
                        "{} {:+.4}  ",
                        delta.name,
                        delta.after - delta.before
                    );
                }
                let _ = writeln!(output);
            }
            let _ = writeln!(output, "  gates:");
            for (name, verdict) in [
                ("fail_on_new_fn", regression.fail_on_new_fn),
                (
                    "fail_on_evaluation_error",
                    regression.fail_on_evaluation_error,
                ),
                ("warn_on_new_fp", regression.warn_on_new_fp),
                ("max_recall_drop_pct", regression.max_recall_drop_pct),
            ] {
                let _ = writeln!(output, "    {:<24} {:<5}", name, verdict.as_str());
            }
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
