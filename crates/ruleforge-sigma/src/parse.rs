//! Parsing e validação RuleForge de regras Sigma.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use rsigma_parser::{
    SigmaRule, SigmaValue,
    ast::{Detection, Modifier},
    parse_sigma_yaml,
};

use crate::{
    discover::discover_rules,
    error::{RuleDiagnostic, RuleDiagnosticCode, SigmaAdapterError},
};
use ruleforge_core::{hash::Blake3Hex, model::RuleRef, rule::SigmaRuleRef};

/// Limites aplicados ao carregamento de regras.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleLimits {
    /// Tamanho máximo de um arquivo de regra.
    pub max_file_bytes: u64,
    /// Número máximo de regras de detecção aceitas.
    pub max_rules: usize,
}

impl Default for RuleLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1024 * 1024,
            max_rules: 100_000,
        }
    }
}

/// Regra de detecção parseada, com o AST mantido internamente para o engine.
pub(crate) struct RuleEntry {
    pub(crate) ast: SigmaRule,
    pub(crate) reference: SigmaRuleRef,
}

/// Resultado do carregamento: regras aceitas e diagnósticos recuperáveis.
pub struct RuleLoad {
    pub(crate) entries: Vec<RuleEntry>,
    diagnostics: Vec<RuleDiagnostic>,
    /// Número de regras de correlação encontradas (não avaliadas no MVP).
    pub correlation_count: usize,
}

impl RuleLoad {
    /// Regras de detecção aceitas para avaliação, na ordem de descoberta.
    pub fn rules(&self) -> impl Iterator<Item = &SigmaRuleRef> {
        self.entries.iter().map(|entry| &entry.reference)
    }

    /// Diagnósticos recuperáveis, na ordem em que foram encontrados.
    pub fn diagnostics(&self) -> &[RuleDiagnostic] {
        &self.diagnostics
    }
}

/// Descobre e valida as regras sob `path` (arquivo ou diretório).
///
/// Arquivos que não podem ser lidos ou que contêm erros viram diagnósticos;
/// apenas falhas de descoberta ou I/O do diretório são fatais.
pub fn load_rules(path: &Path, limits: &RuleLimits) -> Result<RuleLoad, SigmaAdapterError> {
    let paths = discover_rules(path)?;
    load_rules_from_paths(&paths, limits)
}

/// Valida uma lista explícita de caminhos de regra.
pub fn load_rules_from_paths(
    paths: &[PathBuf],
    limits: &RuleLimits,
) -> Result<RuleLoad, SigmaAdapterError> {
    let mut entries: Vec<RuleEntry> = Vec::new();
    let mut diagnostics: Vec<RuleDiagnostic> = Vec::new();
    let mut correlation_count = 0;

    for path in paths {
        let metadata = fs::metadata(path)?;
        if metadata.len() > limits.max_file_bytes {
            diagnostics.push(diagnostic(
                RuleDiagnosticCode::RuleTooLarge,
                path,
                format!("rule file exceeds {} bytes", limits.max_file_bytes),
            ));
            continue;
        }

        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(source) => {
                diagnostics.push(diagnostic(
                    RuleDiagnosticCode::Engine,
                    path,
                    format!("could not read rule file: {source}"),
                ));
                continue;
            }
        };
        let rule_hash = Blake3Hex::from_bytes(content.as_bytes());

        let collection = match parse_sigma_yaml(&content) {
            Ok(collection) => collection,
            Err(error) => {
                diagnostics.push(diagnostic(
                    RuleDiagnosticCode::Engine,
                    path,
                    format!("parser rejected the rule file: {error}"),
                ));
                continue;
            }
        };

        for parser_diagnostic in collection.errors() {
            diagnostics.push(diagnostic(
                RuleDiagnosticCode::Engine,
                path,
                format!("{parser_diagnostic}"),
            ));
        }

        correlation_count += collection.correlations.len();
        for correlation in &collection.correlations {
            diagnostics.push(diagnostic(
                RuleDiagnosticCode::CorrelationNotEvaluated,
                path,
                format!(
                    "correlation rule {} is not evaluated in the MVP",
                    correlation.id.as_deref().unwrap_or("<unnamed>")
                ),
            ));
        }

        for filter in &collection.filters {
            diagnostics.push(diagnostic(
                RuleDiagnosticCode::FilterNotEvaluated,
                path,
                format!(
                    "filter rule {} is not applied in the MVP",
                    filter.id.as_deref().unwrap_or("<unnamed>")
                ),
            ));
        }

        for warning in collection.warnings() {
            diagnostics.push(diagnostic(
                RuleDiagnosticCode::ParserWarning,
                path,
                format!("parser warning: {warning}"),
            ));
        }

        for mut rule in collection.rules {
            if ast_has_placeholder(&rule.detection) {
                diagnostics.push(diagnostic(
                    RuleDiagnosticCode::Placeholder,
                    path,
                    "rule uses an unresolved placeholder",
                ));
                continue;
            }
            if rule.title.trim().is_empty() {
                diagnostics.push(diagnostic(
                    RuleDiagnosticCode::MissingTitle,
                    path,
                    "rule has no title",
                ));
                continue;
            }
            let title = rule.title.trim().to_owned();

            let slug = slug_from_path(path);
            let rule_ref = match &rule.id {
                Some(id) => match RuleRef::try_from(id.clone()) {
                    Ok(reference) => reference,
                    Err(_) => {
                        diagnostics.push(diagnostic(
                            RuleDiagnosticCode::Engine,
                            path,
                            "rule id is not a valid reference",
                        ));
                        continue;
                    }
                },
                None => match RuleRef::try_from(slug.clone()) {
                    Ok(reference) => reference,
                    Err(_) => {
                        diagnostics.push(diagnostic(
                            RuleDiagnosticCode::Engine,
                            path,
                            "could not derive a valid rule reference from the file name",
                        ));
                        continue;
                    }
                },
            };
            // Garante que o motor devolve uma referência estável mesmo quando a
            // regra não declara `id`.
            if rule.id.is_none() {
                rule.id = Some(slug);
            }

            let reference = SigmaRuleRef {
                rule_ref,
                title,
                level: rule.level.map(|level| level.as_str().to_owned()),
                source_path: path.clone(),
                rule_hash,
            };
            entries.push(RuleEntry {
                ast: rule,
                reference,
            });
        }
    }

    deduplicate_rule_refs(&mut entries, &mut diagnostics);

    if entries.len() > limits.max_rules {
        diagnostics.push(diagnostic(
            RuleDiagnosticCode::Engine,
            paths
                .first()
                .map(Path::new)
                .unwrap_or_else(|| Path::new("rules")),
            format!("more than {} rules were found", limits.max_rules),
        ));
        entries.truncate(limits.max_rules);
    }

    Ok(RuleLoad {
        entries,
        diagnostics,
        correlation_count,
    })
}

fn deduplicate_rule_refs(entries: &mut Vec<RuleEntry>, diagnostics: &mut Vec<RuleDiagnostic>) {
    let mut first_seen: HashMap<RuleRef, PathBuf> = HashMap::new();
    let mut keep = Vec::with_capacity(entries.len());
    for entry in entries.drain(..) {
        match first_seen.entry(entry.reference.rule_ref.clone()) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(entry.reference.source_path.clone());
                keep.push(entry);
            }
            std::collections::hash_map::Entry::Occupied(slot) => {
                let mut duplicate = diagnostic(
                    RuleDiagnosticCode::DuplicateId,
                    &entry.reference.source_path,
                    format!("duplicate rule id {}", entry.reference.rule_ref.as_str()),
                );
                duplicate.related_path = Some(slot.get().clone());
                diagnostics.push(duplicate);
            }
        }
    }
    *entries = keep;
}

fn slug_from_path(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("rule");
    let mut slug = String::with_capacity(stem.len());
    for character in stem.chars() {
        if character.is_whitespace()
            || character.is_control()
            || matches!(character, '/' | '\\' | ':')
        {
            slug.push('_');
        } else {
            slug.push(character);
        }
    }
    if slug.is_empty() {
        slug.push_str("rule");
    }
    slug
}

fn ast_has_placeholder(detection: &rsigma_parser::ast::Detections) -> bool {
    detection.named.values().any(detection_has_placeholder)
}

fn detection_has_placeholder(detection: &Detection) -> bool {
    match detection {
        Detection::AllOf(items) => items.iter().any(|item| {
            item.field.modifiers.contains(&Modifier::Expand)
                && item.values.iter().any(|value| match value {
                    SigmaValue::String(value) => sigma_string_has_placeholder(&value.original),
                    _ => false,
                })
        }),
        Detection::AnyOf(items) => items.iter().any(detection_has_placeholder),
        Detection::Keywords(_) => false,
        Detection::ArrayMatch { body, .. } => detection_has_placeholder(body),
        Detection::And(items) => items.iter().any(detection_has_placeholder),
        Detection::Conditional { named, .. } => named.values().any(detection_has_placeholder),
    }
}

fn sigma_string_has_placeholder(value: &str) -> bool {
    for (start, character) in value.char_indices() {
        if character != '%' {
            continue;
        }
        let rest = &value[start + character.len_utf8()..];
        if let Some(end) = rest.find('%') {
            let name = &rest[..end];
            if !name.is_empty()
                && name.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-')
                })
            {
                return true;
            }
        }
    }
    false
}

fn diagnostic(code: RuleDiagnosticCode, path: &Path, message: impl Into<String>) -> RuleDiagnostic {
    RuleDiagnostic {
        code,
        path: path.to_path_buf(),
        message: message.into(),
        related_path: None,
    }
}

#[cfg(test)]
mod tests {
    use super::sigma_string_has_placeholder;

    #[test]
    fn placeholder_detection_handles_valid_sigma_names_only() {
        assert!(sigma_string_has_placeholder("%dns_server%"));
        assert!(sigma_string_has_placeholder("%some.value-1%"));
        assert!(!sigma_string_has_placeholder("percent % literal"));
        assert!(!sigma_string_has_placeholder("100% sure"));
        assert!(!sigma_string_has_placeholder("%%"));
    }
}
