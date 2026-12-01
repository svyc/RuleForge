//! Análise de falsos positivos e re-execução de uma regra candidata.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::{self, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use ruleforge_core::{
    config::Config,
    dataset::{DatasetLine, scan_dataset},
    diagnostic::Diagnostic,
    fp_analysis::{CandidateAccumulator, FalsePositiveAccumulator},
    model::DatasetEvent,
    rule::SigmaRuleRef,
};
use ruleforge_report::fp::{FpReport, FpRuleReport};
use ruleforge_sigma::{ENGINE_VERSION, RsigmaEngine, RuleDiagnosticCode, load_rules};

use crate::{
    commands::InvalidInputs,
    config::{dataset_limits, rule_limits},
};

/// Subcomandos de análise de falsos positivos.
#[derive(Debug, Subcommand)]
pub enum FpCommand {
    /// Rank evidence and optionally re-run a candidate on the same dataset.
    Analyze(FpArgs),
}

/// Argumentos de `fp analyze`.
#[derive(Debug, Args)]
pub struct FpArgs {
    /// Reference Sigma rule file or directory.
    #[arg(long)]
    rules: PathBuf,
    /// Labeled JSONL dataset used for both versions.
    #[arg(long)]
    dataset: PathBuf,
    /// Candidate file or directory with the same rule references.
    #[arg(long)]
    candidate: Option<PathBuf>,
    /// Output format written to stdout.
    #[arg(long, value_enum, default_value = "markdown")]
    format: Format,
    /// Include raw values from match evidence in the output.
    #[arg(long)]
    include_values: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Markdown,
    Json,
}

#[derive(Debug)]
struct ReportWriteError(io::Error);

impl fmt::Display for ReportWriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("could not write false-positive report")
    }
}

impl std::error::Error for ReportWriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// Analisa um par de conjuntos sobre os mesmos eventos, sem alterar nenhum insumo.
pub fn run_fp_analyze(args: FpArgs, config: &Config) -> Result<()> {
    let reference = load_engine(&args.rules, config)?;
    let candidate = args
        .candidate
        .as_deref()
        .map(|path| load_engine(path, config))
        .transpose()?;
    let candidate_rules: BTreeMap<_, _> = candidate
        .iter()
        .flat_map(|engine| engine.rules())
        .enumerate()
        .map(|(index, entry)| (&entry.rule_ref, (index, entry)))
        .collect();
    if candidate.is_some() {
        let references: BTreeSet<_> = reference
            .rules()
            .iter()
            .map(|entry| &entry.rule_ref)
            .collect();
        if references.into_iter().ne(candidate_rules.keys().copied()) {
            return Err(InvalidInputs)
                .context("reference and candidate must have the same rule references");
        }
    }

    let mut states: Vec<_> = reference
        .rules()
        .iter()
        .map(|rule| RuleAnalysis {
            rule,
            reference: FalsePositiveAccumulator::new(args.include_values),
            candidate: candidate_rules.get(&rule.rule_ref).map(|&(index, rule)| {
                CandidateAnalysis {
                    index,
                    rule,
                    impact: CandidateAccumulator::default(),
                }
            }),
        })
        .collect();

    let mut invalid = false;
    let mut evaluation_error = None;
    let summary = scan_dataset(
        &args.dataset,
        &dataset_limits(&config.limits),
        |line| match line {
            DatasetLine::Event { event, .. } if !invalid && evaluation_error.is_none() => {
                evaluation_error =
                    analyze_event(&reference, candidate.as_ref(), &mut states, &event).err();
                evaluation_error.is_none()
            }
            DatasetLine::Rejected(diagnostic) => {
                print_dataset_diagnostic(&diagnostic);
                invalid = true;
                false
            }
            DatasetLine::Event { .. } => false,
        },
    )
    .map_err(|error| {
        print_dataset_diagnostic(&error.diagnostic);
        InvalidInputs
    })?;
    if invalid {
        return Err(InvalidInputs.into());
    }
    if let Some(error) = evaluation_error {
        return Err(error);
    }

    let rules = states.into_iter().map(RuleAnalysis::finish).collect();
    let report = FpReport::new(
        env!("CARGO_PKG_VERSION"),
        ENGINE_VERSION,
        summary.dataset_hash.to_string(),
        summary.lines_read,
        rules,
    );
    let mut stdout = io::stdout().lock();
    match args.format {
        Format::Markdown => stdout.write_all(report.to_markdown().as_bytes()),
        Format::Json => writeln!(stdout, "{}", report.to_json()?),
    }
    .and_then(|()| stdout.flush())
    .map_err(ReportWriteError)?;
    Ok(())
}

struct RuleAnalysis<'a> {
    rule: &'a SigmaRuleRef,
    reference: FalsePositiveAccumulator,
    candidate: Option<CandidateAnalysis<'a>>,
}

impl RuleAnalysis<'_> {
    fn finish(self) -> FpRuleReport {
        let reference = self.reference.finish();
        let impact = self
            .candidate
            .filter(|_| reference.has_expectations())
            .map(|candidate| {
                (
                    candidate.rule.rule_hash.to_string(),
                    candidate.impact.finish(&reference.matrix),
                )
            });
        FpRuleReport::new(
            self.rule.rule_ref.as_str().to_owned(),
            self.rule.rule_hash.to_string(),
            reference,
            impact,
        )
    }
}

struct CandidateAnalysis<'a> {
    index: usize,
    rule: &'a SigmaRuleRef,
    impact: CandidateAccumulator,
}

fn analyze_event(
    reference: &RsigmaEngine,
    candidate: Option<&RsigmaEngine>,
    states: &mut [RuleAnalysis<'_>],
    event: &DatasetEvent,
) -> Result<()> {
    let before = reference.evaluate(event);
    let after = candidate.map(|engine| engine.evaluate(event));
    // Os resultados seguem a ordem de `engine.rules()`. As posições da
    // candidata foram pareadas por referência antes da leitura do dataset.
    for (state, before) in states.iter_mut().zip(before) {
        let expectation = event.expectation_for(&state.rule.rule_ref);
        state.reference.observe(expectation, &before.outcome);
        if let Some(candidate) = &mut state.candidate {
            let after = after
                .as_ref()
                .and_then(|outcomes| outcomes.get(candidate.index))
                .context("missing outcome for candidate rule")?;
            candidate.impact.observe(
                &event.event_id,
                expectation,
                &before.outcome,
                &after.outcome,
            );
        }
    }
    Ok(())
}

fn load_engine(path: &Path, config: &Config) -> Result<RsigmaEngine> {
    let load = load_rules(path, &rule_limits(&config.limits)).map_err(|_| {
        eprintln!("{path:?}: could not load rule input; check the path and configured limits");
        InvalidInputs
    })?;
    let mut invalid = false;
    for diagnostic in load.diagnostics() {
        let code = diagnostic.code;
        let summary = match code {
            RuleDiagnosticCode::DuplicateId => "duplicate rule reference",
            RuleDiagnosticCode::Engine => "rule could not be parsed or validated",
            RuleDiagnosticCode::Placeholder => "unresolved placeholder",
            RuleDiagnosticCode::RuleTooLarge => "rule file exceeds the configured size",
            RuleDiagnosticCode::MissingTitle => "rule title is missing",
            RuleDiagnosticCode::ParserWarning => "rule parser warning",
            RuleDiagnosticCode::CorrelationNotEvaluated => "correlation rules are not evaluated",
            RuleDiagnosticCode::FilterNotEvaluated => "Sigma filter documents are not applied",
        };
        eprintln!("{} {:?}: {summary}", code.as_str(), diagnostic.path);
        invalid |= code.is_error()
            || matches!(
                code,
                RuleDiagnosticCode::CorrelationNotEvaluated
                    | RuleDiagnosticCode::FilterNotEvaluated
            );
    }
    if invalid {
        return Err(InvalidInputs.into());
    }
    if load.rules().count() == 0 {
        return Err(InvalidInputs).with_context(|| format!("{path:?}: no detection rules"));
    }
    RsigmaEngine::build(&load).map_err(|_| {
        eprintln!("RF-RU-002 {path:?}: rule set could not be compiled");
        InvalidInputs.into()
    })
}

fn print_dataset_diagnostic(diagnostic: &Diagnostic) {
    let code = diagnostic.code.as_str();
    let path = &diagnostic.path;
    if let Some(line) = diagnostic.line {
        eprintln!("{code} {path:?}:{line}: invalid dataset record");
    } else {
        eprintln!("{code} {path:?}: dataset rejected");
    }
}
