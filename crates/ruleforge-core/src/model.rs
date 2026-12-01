//! Contrato v1 de eventos e expectativas por regra.

use std::{collections::HashSet, fmt, marker::PhantomData};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, MapAccess, Visitor, value::MapAccessDeserializer},
};
use serde_json::{Map, Value};
use thiserror::Error;

/// Versão do envelope de dataset reconhecida pelo RuleForge.
pub const DATASET_SCHEMA_VERSION: u64 = 1;

/// Erro de validação de um identificador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum IdentifierError {
    /// O identificador do evento deve ser um token não vazio.
    #[error("event_id must be nonempty and contain no whitespace or control characters")]
    InvalidEventId,
    /// A referência da regra deve ser um identificador, não um caminho.
    #[error(
        "rule_ref must be a nonempty rule ID or slug without whitespace, controls, or path syntax"
    )]
    InvalidRuleRef,
}

/// Identificador estável e sensível a maiúsculas de um evento.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct EventId(String);

impl EventId {
    /// Retorna o identificador com a grafia original.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for EventId {
    type Error = IdentifierError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_token(&value) {
            Ok(Self(value))
        } else {
            Err(IdentifierError::InvalidEventId)
        }
    }
}

/// UUID Sigma ou slug estável da regra.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct RuleRef(String);

impl RuleRef {
    /// Retorna a referência com a grafia original.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for RuleRef {
    type Error = IdentifierError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_token(&value)
            && !value.contains(['/', '\\', ':'])
            && !matches!(value.as_str(), "." | "..")
        {
            Ok(Self(value))
        } else {
            Err(IdentifierError::InvalidRuleRef)
        }
    }
}

fn is_token(value: &str) -> bool {
    !value.is_empty()
        && !value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
}

/// Classificação global informativa, independente das expectativas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Classification {
    /// Evento benigno.
    Benign,
    /// Evento malicioso.
    Malicious,
    /// Classificação global desconhecida.
    Unknown,
}

impl<'de> Deserialize<'de> for Classification {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "benign" => Ok(Self::Benign),
            "malicious" => Ok(Self::Malicious),
            "unknown" => Ok(Self::Unknown),
            _ => Err(de::Error::custom("invalid classification value")),
        }
    }
}

/// Metadados informativos de um evento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Labels {
    /// Classificação global declarada pelo dataset.
    pub classification: Classification,
    /// Técnica associada, se declarada.
    pub technique: Option<String>,
    /// Cenário associado, se declarado.
    pub scenario: Option<String>,
    /// Origem declarada, por exemplo `synthetic`.
    pub origin: Option<String>,
}

/// Resultado declarado no envelope JSONL para uma expectativa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Expected {
    /// A regra deve detectar o evento.
    Match,
    /// A regra não deve detectar o evento.
    NoMatch,
    /// O dataset não declara um resultado conhecido.
    Unknown,
}

impl<'de> Deserialize<'de> for Expected {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "match" => Ok(Self::Match),
            "no_match" => Ok(Self::NoMatch),
            "unknown" => Ok(Self::Unknown),
            _ => Err(de::Error::custom("invalid expected value")),
        }
    }
}

/// Expectativa de uma regra para o evento que contém este registro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Expectation {
    /// Regra à qual a expectativa se aplica.
    pub rule_ref: RuleRef,
    /// Se o evento pertence ao escopo dessa regra.
    pub applicable: bool,
    /// Resultado esperado, separado da aplicabilidade.
    pub expected: Expected,
}

/// Motivo pelo qual um par não tem expectativa utilizável em métricas futuras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExclusionReason {
    /// Não há entrada para a regra no evento.
    NoExpectation,
    /// A entrada declara `applicable: false`.
    NotApplicable,
    /// A entrada aplicável declara `expected: unknown`.
    ExpectedUnknown,
}

impl ExclusionReason {
    /// Nome estável do motivo (snake_case).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoExpectation => "no_expectation",
            Self::NotApplicable => "not_applicable",
            Self::ExpectedUnknown => "expected_unknown",
        }
    }
}

/// Expectativa efetiva para um par `(rule_ref, event_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairExpectation {
    /// Expectativa aplicável de detecção.
    Match,
    /// Expectativa aplicável de não detecção.
    NoMatch,
    /// Excluído por falta de expectativa conhecida e aplicável.
    Excluded(ExclusionReason),
}

/// Envelope validado de um evento do dataset v1.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct DatasetEvent {
    schema_version: u64,
    /// Identificador único dentro do arquivo de dataset.
    pub event_id: EventId,
    /// Payload JSON arbitrário em forma de objeto.
    pub event: Map<String, Value>,
    /// Classificação e metadados informativos.
    pub labels: Labels,
    expectations: Vec<Expectation>,
}

impl DatasetEvent {
    /// Retorna a versão do envelope.
    pub fn schema_version(&self) -> u64 {
        self.schema_version
    }

    /// Retorna as expectativas na ordem declarada no dataset.
    pub fn expectations(&self) -> &[Expectation] {
        &self.expectations
    }

    /// Consulta a expectativa de uma regra sem usar a classificação do evento.
    pub fn expectation_for(&self, rule_ref: &RuleRef) -> PairExpectation {
        let Some(expectation) = self
            .expectations
            .iter()
            .find(|expectation| &expectation.rule_ref == rule_ref)
        else {
            return PairExpectation::Excluded(ExclusionReason::NoExpectation);
        };
        if !expectation.applicable {
            return PairExpectation::Excluded(ExclusionReason::NotApplicable);
        }
        match expectation.expected {
            Expected::Match => PairExpectation::Match,
            Expected::NoMatch => PairExpectation::NoMatch,
            Expected::Unknown => PairExpectation::Excluded(ExclusionReason::ExpectedUnknown),
        }
    }
}

impl fmt::Debug for DatasetEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DatasetEvent")
            .field("schema_version", &self.schema_version)
            .field("event_id", &self.event_id)
            .field("expectation_count", &self.expectations.len())
            .finish_non_exhaustive()
    }
}

impl<'de> Deserialize<'de> for DatasetEvent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Object::<WireEvent>::deserialize(deserializer)?
            .0
            .validate()
            .map_err(de::Error::custom)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WireEvent {
    schema_version: u64,
    event_id: String,
    event: Value,
    labels: Object<Labels>,
    #[serde(default)]
    expectations: Vec<Object<WireExpectation>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireExpectation {
    rule_ref: String,
    applicable: bool,
    expected: Expected,
}

#[derive(Debug, Error)]
pub(crate) enum RecordError {
    #[error("unsupported schema_version {0}; supported version is {DATASET_SCHEMA_VERSION}")]
    UnsupportedVersion(u64),
    #[error(transparent)]
    InvalidEventId(IdentifierError),
    #[error("event must be a JSON object")]
    EventNotObject,
    #[error("expectations[{0}].rule_ref is invalid")]
    InvalidRuleRef(usize),
    #[error("expectations[{0}].rule_ref duplicates an earlier expectation in the event")]
    DuplicateRuleRef(usize),
}

impl WireEvent {
    pub(crate) fn validate(self) -> Result<DatasetEvent, RecordError> {
        if self.schema_version != DATASET_SCHEMA_VERSION {
            return Err(RecordError::UnsupportedVersion(self.schema_version));
        }
        let event_id = EventId::try_from(self.event_id).map_err(RecordError::InvalidEventId)?;
        let Value::Object(event) = self.event else {
            return Err(RecordError::EventNotObject);
        };

        let expectations = self
            .expectations
            .into_iter()
            .enumerate()
            .map(|(index, Object(expectation))| {
                let rule_ref = RuleRef::try_from(expectation.rule_ref)
                    .map_err(|_| RecordError::InvalidRuleRef(index))?;
                Ok(Expectation {
                    rule_ref,
                    applicable: expectation.applicable,
                    expected: expectation.expected,
                })
            })
            .collect::<Result<Vec<_>, RecordError>>()?;
        let mut seen_rules = HashSet::new();
        for (index, expectation) in expectations.iter().enumerate() {
            if !seen_rules.insert(&expectation.rule_ref) {
                return Err(RecordError::DuplicateRuleRef(index));
            }
        }
        Ok(DatasetEvent {
            schema_version: self.schema_version,
            event_id,
            event,
            labels: self.labels.0,
            expectations,
        })
    }
}

// Derived serde structs also accept positional arrays from JSON. The v1 envelope,
// labels and expectation entries require objects and still reject duplicate keys.
pub(crate) struct Object<T>(pub(crate) T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = Object<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }

        deserializer.deserialize_map(ObjectVisitor(PhantomData))
    }
}
