//! Renderização de relatórios e resumos do RuleForge.

pub mod json;
pub mod model;
pub mod terminal;

pub use json::{ReportError, to_json};
pub use model::{
    CreatedAt, DatasetInfo, MatrixReport, Metric, MetricsReport, REPORT_SCHEMA_VERSION, Report,
    RuleReport, format_rfc3339,
};
pub use terminal::to_terminal;
