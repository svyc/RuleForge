//! Configuração de limites e gates (ADR-014/015).

use serde::{Deserialize, Deserializer, Serialize, de};

/// Gates de regressão. Defaults são opinião do projeto (ADR-015).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Gates {
    /// Reprova quando uma detecção conhecida é perdida (novo FN).
    pub fail_on_new_fn: bool,
    /// Reprova quando surge um erro de avaliação.
    pub fail_on_evaluation_error: bool,
    /// Avisa quando surge um novo falso positivo.
    pub warn_on_new_fp: bool,
    /// Reprova quando a queda de recall excede o limite em pontos percentuais.
    #[serde(deserialize_with = "deserialize_recall_threshold")]
    pub max_recall_drop_pct: Option<f64>,
}

fn deserialize_recall_threshold<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let threshold = Option::<f64>::deserialize(deserializer)?;
    if threshold.is_some_and(|value| !(0.0..=100.0).contains(&value)) {
        return Err(de::Error::custom(
            "max_recall_drop_pct must be between 0 and 100 percentage points",
        ));
    }
    Ok(threshold)
}

impl Default for Gates {
    fn default() -> Self {
        Self {
            fail_on_new_fn: true,
            fail_on_evaluation_error: true,
            warn_on_new_fp: true,
            max_recall_drop_pct: None,
        }
    }
}

/// Limites de recurso aplicados antes do parsing (ADR-014).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    /// Tamanho máximo de um arquivo de regra.
    pub max_rule_file_bytes: u64,
    /// Tamanho máximo de uma linha de evento.
    pub max_event_line_bytes: usize,
    /// Número máximo de eventos por dataset.
    pub max_events_per_dataset: usize,
    /// Número máximo de regras.
    pub max_rules: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_rule_file_bytes: 1024 * 1024,
            max_event_line_bytes: 1024 * 1024,
            max_events_per_dataset: 1_000_000,
            max_rules: 100_000,
        }
    }
}

/// Configuração efetiva de um run.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Limites de recurso.
    pub limits: Limits,
    /// Gates de regressão.
    pub gates: Gates,
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn config_rejects_unknown_fields() {
        assert!(serde_json::from_str::<Config>(r#"{"foo": 1}"#).is_err());
        assert!(serde_json::from_str::<Config>(r#"{"gates": {"foo": true}}"#).is_err());
    }

    #[test]
    fn config_fills_missing_fields_with_defaults() {
        let config: Config =
            serde_json::from_str(r#"{"gates": {"fail_on_new_fn": false}}"#).unwrap();
        assert!(!config.gates.fail_on_new_fn);
        assert!(config.gates.fail_on_evaluation_error);
        assert_eq!(config.limits.max_rules, 100_000);
    }
}
