//! Renderização de relatórios e resumos do RuleForge.

pub mod json;
pub mod model;
pub mod terminal;

pub use json::{ReportError, to_json};
pub use model::{
    CreatedAt, DatasetInfo, MatrixReport, Metric, MetricsReport, Report, RuleReport,
    REPORT_SCHEMA_VERSION,
};
pub use terminal::to_terminal;
