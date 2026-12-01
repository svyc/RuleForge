//! Análise de falsos positivos e re-execução de uma regra candidata.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use ruleforge_core::{
    config::Config,
    dataset::load_dataset,
    diagnostic::Diagnostic,
    fp_analysis::{analyze_false_positives, compare_candidate},
};
use ruleforge_report::fp::{FpReport, FpRuleReport};
use ruleforge_sigma::{ENGINE_VERSION, RsigmaEngine, RuleDiagnosticCode, load_rules};

use crate::{
    commands::{InvalidInputs, pipeline::evaluate_events},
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
        .map(|entry| (&entry.rule_ref, entry))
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

    let dataset =
        load_dataset(&args.dataset, &dataset_limits(&config.limits)).map_err(|error| {
            print_dataset_diagnostic(&error.diagnostic);
            InvalidInputs
        })?;
    if !dataset.diagnostics.is_empty() {
        for diagnostic in &dataset.diagnostics {
            print_dataset_diagnostic(diagnostic);
        }
        return Err(InvalidInputs.into());
    }

    let reference_outcomes = evaluate_events(&reference, &dataset.events);
    let candidate_outcomes = candidate
        .as_ref()
        .map(|engine| evaluate_events(engine, &dataset.events));
    let mut rules = Vec::with_capacity(reference.rules().len());
    for rule in reference.rules() {
        let outcomes = reference_outcomes
            .get(&rule.rule_ref)
            .context("missing outcomes for reference rule")?;
        let analysis = analyze_false_positives(
            &rule.rule_ref,
            &dataset.events,
            outcomes,
            args.include_values,
        );
        let impact = match (&candidate_outcomes, analysis.has_expectations()) {
            (Some(candidate_outcomes), true) => {
                let candidate_rule = candidate_rules
                    .get(&rule.rule_ref)
                    .context("missing candidate rule")?;
                let after = candidate_outcomes
                    .get(&rule.rule_ref)
                    .context("missing outcomes for candidate rule")?;
                Some((
                    candidate_rule.rule_hash.to_string(),
                    compare_candidate(&rule.rule_ref, &dataset.events, outcomes, after),
                ))
            }
            _ => None,
        };
        rules.push(FpRuleReport::new(
            rule.rule_ref.as_str().to_owned(),
            rule.rule_hash.to_string(),
            analysis,
            impact,
        ));
    }

    let report = FpReport::new(
        env!("CARGO_PKG_VERSION"),
        ENGINE_VERSION,
        dataset.dataset_hash.to_string(),
        dataset.events.len(),
        rules,
    );
    let mut stdout = io::stdout().lock();
    match args.format {
        Format::Markdown => stdout.write_all(report.to_markdown().as_bytes())?,
        Format::Json => writeln!(stdout, "{}", report.to_json()?)?,
    }
    stdout.flush()?;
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
