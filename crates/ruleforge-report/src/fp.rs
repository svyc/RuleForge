//! Relatório versionado de análise de falsos positivos.

use std::fmt::Write as _;

use ruleforge_core::{
    fp_analysis::{CandidateImpact, EvidenceFrequency, FalsePositiveAnalysis, MatrixDelta},
    metrics::ConfusionMatrix,
    model::EventId,
};
use serde::Serialize;

use crate::{LIMITATION_TEXT, MatrixReport, ReportError};

/// Evidências e impacto por regra no dataset informado.
#[derive(Debug, Serialize)]
pub struct FpReport {
    schema_version: u64,
    tool_version: &'static str,
    engine_version: &'static str,
    dataset_hash: String,
    event_count: usize,
    rules: Vec<FpRuleReport>,
}

impl FpReport {
    /// Monta o envelope JSON independente do relatório de regressão.
    pub fn new(
        tool_version: &'static str,
        engine_version: &'static str,
        dataset_hash: String,
        event_count: usize,
        mut rules: Vec<FpRuleReport>,
    ) -> Self {
        rules.sort_by(|a, b| a.rule_ref.cmp(&b.rule_ref));
        Self {
            schema_version: 1,
            tool_version,
            engine_version,
            dataset_hash,
            event_count,
            rules,
        }
    }

    /// Serializa a análise para consumo em automações.
    pub fn to_json(&self) -> Result<String, ReportError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Renderiza evidências e impacto para revisão humana.
    pub fn to_markdown(&self) -> String {
        let mut output = String::new();
        let _ = writeln!(output, "# Análise de falsos positivos\n");
        let _ = writeln!(
            output,
            "- RuleForge {} · {}\n- Dataset: `{}` ({} eventos)",
            self.tool_version, self.engine_version, self.dataset_hash, self.event_count
        );

        for rule in &self.rules {
            let _ = writeln!(
                output,
                "\n## {}\n\nHash da referência: `{}`\n",
                literal(&rule.rule_ref),
                rule.rule_hash
            );
            if rule.coverage == Coverage::NoExpectations {
                let _ = writeln!(
                    output,
                    "Sem expectativas conhecidas e aplicáveis para esta regra.\n"
                );
            }
            let _ = writeln!(
                output,
                "FPs sem evidência de campo: {}.\n",
                rule.fp_without_field_hits
            );
            let _ = writeln!(output, "| Versão | TP | FP | TN | FN | Erros | Excluídos |");
            let _ = writeln!(output, "|---|---:|---:|---:|---:|---:|---:|");
            matrix_row(&mut output, "Referência", &rule.matrix);
            if let Some(candidate) = &rule.candidate {
                matrix_row(&mut output, "Candidata", &candidate.matrix);
                let delta = &candidate.delta;
                let _ = writeln!(output, "\nHash da candidata: `{}`.", candidate.rule_hash);
                let _ = writeln!(
                    output,
                    "Deltas: TP {:+}, FP {:+}, TN {:+}, FN {:+}.",
                    delta.tp, delta.fp, delta.tn, delta.fn_
                );
                event_list(
                    &mut output,
                    "Detecções perdidas",
                    &candidate.lost_detections,
                );
                event_list(
                    &mut output,
                    "Falsos positivos removidos",
                    &candidate.removed_false_positives,
                );
            }
            if !rule.fields.is_empty() {
                let _ = writeln!(output, "\n| Campo | FPs | TPs |\n|---|---:|---:|");
                for hit in &rule.fields {
                    let _ = writeln!(
                        output,
                        "| {} | {} | {} |",
                        literal(&hit.field),
                        hit.fp_events,
                        hit.tp_events
                    );
                }
            }
            if let Some(values) = &rule.values
                && !values.is_empty()
            {
                let _ = writeln!(
                    output,
                    "\n| Campo | Valor JSON | Origem | FPs | TPs |\n|---|---|---|---:|---:|"
                );
                for hit in values {
                    if let Some(value) = &hit.value {
                        let _ = writeln!(
                            output,
                            "| {} | {} | {} | {} | {} |",
                            literal(&hit.field),
                            literal(&value.to_string()),
                            if hit.normalized == Some(true) {
                                "normalizado pelo motor"
                            } else {
                                "evento"
                            },
                            hit.fp_events,
                            hit.tp_events
                        );
                    }
                }
            }
        }

        let _ = writeln!(
            output,
            "\n{LIMITATION_TEXT} A decisão sobre a regra candidata exige revisão humana."
        );
        output
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    Measured,
    NoExpectations,
}

/// Matriz e evidências de uma regra de referência.
#[derive(Debug, Serialize)]
pub struct FpRuleReport {
    rule_ref: String,
    rule_hash: String,
    coverage: Coverage,
    matrix: MatrixReport,
    fp_without_field_hits: u64,
    fields: Vec<EvidenceFrequency>,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<Vec<EvidenceFrequency>>,
    candidate: Option<FpCandidateReport>,
}

impl FpRuleReport {
    /// Transforma o resultado do domínio numa linha do relatório.
    pub fn new(
        rule_ref: String,
        rule_hash: String,
        analysis: FalsePositiveAnalysis,
        candidate: Option<(String, CandidateImpact)>,
    ) -> Self {
        Self {
            rule_ref,
            rule_hash,
            coverage: if analysis.has_expectations() {
                Coverage::Measured
            } else {
                Coverage::NoExpectations
            },
            matrix: matrix_report(&analysis.matrix),
            fp_without_field_hits: analysis.fp_without_field_hits,
            fields: analysis.fields,
            values: analysis.values,
            candidate: candidate.map(|(rule_hash, impact)| FpCandidateReport {
                rule_hash,
                matrix: matrix_report(&impact.after),
                delta: impact.delta,
                lost_detections: impact.lost_detections,
                removed_false_positives: impact.removed_false_positives,
            }),
        }
    }
}

#[derive(Debug, Serialize)]
struct FpCandidateReport {
    rule_hash: String,
    matrix: MatrixReport,
    delta: MatrixDelta,
    lost_detections: Vec<EventId>,
    removed_false_positives: Vec<EventId>,
}

fn matrix_report(matrix: &ConfusionMatrix) -> MatrixReport {
    MatrixReport {
        tp: matrix.tp,
        fp: matrix.fp,
        tn: matrix.tn,
        fn_: matrix.fn_,
        errors: matrix.errors,
        excluded: matrix.excluded_total(),
    }
}

fn matrix_row(output: &mut String, label: &str, matrix: &MatrixReport) {
    let _ = writeln!(
        output,
        "| {label} | {} | {} | {} | {} | {} | {} |",
        matrix.tp, matrix.fp, matrix.tn, matrix.fn_, matrix.errors, matrix.excluded
    );
}

fn event_list(output: &mut String, label: &str, ids: &[EventId]) {
    let _ = writeln!(output, "\n{label} ({}):", ids.len());
    for id in ids {
        let _ = writeln!(output, "- {}", literal(id.as_str()));
    }
}

// Mantém texto vindo de regras/eventos fora da sintaxe Markdown e HTML.
fn literal(text: &str) -> String {
    let mut output = String::from("<code>");
    for ch in text.chars() {
        if ch.is_control() {
            let _ = write!(output, "&#92;u{:04x}", u32::from(ch));
        } else if ch.is_ascii_punctuation() {
            let _ = write!(output, "&#{};", u32::from(ch));
        } else {
            output.push(ch);
        }
    }
    output.push_str("</code>");
    output
}
