//! Carregamento e conversão da configuração (`ruleforge.json`).

use std::{fs, path::Path};

use anyhow::{Context, Result};
use ruleforge_core::{
    config::{Config, Limits},
    dataset::DatasetLimits,
};
use ruleforge_sigma::RuleLimits;

/// Carrega a configuração; campos ausentes usam os defaults.
///
pub fn load_config(path: Option<&Path>) -> Result<Config> {
    let Some(path) = path else {
        return Ok(Config::default());
    };
    let contents = fs::read_to_string(path)
        .with_context(|| format!("could not read configuration {}", path.display()))?;
    let config = serde_json::from_str(&contents)
        .with_context(|| format!("invalid configuration {}", path.display()))?;
    Ok(config)
}

/// Converte os limites de config para os limites de dataset.
pub fn dataset_limits(limits: &Limits) -> DatasetLimits {
    DatasetLimits {
        max_line_bytes: limits.max_event_line_bytes,
        max_events: limits.max_events_per_dataset,
        ..DatasetLimits::default()
    }
}

/// Converte os limites de config para os limites de regra.
pub fn rule_limits(limits: &Limits) -> RuleLimits {
    RuleLimits {
        max_file_bytes: limits.max_rule_file_bytes,
        max_rules: limits.max_rules,
    }
}
