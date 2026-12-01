//! Adaptador do motor Sigma (RSigma 0.28.0).

pub mod discover;
pub mod engine;
pub mod error;
pub mod parse;

pub use engine::{ENGINE_VERSION, RsigmaEngine};
pub use error::{RuleDiagnostic, RuleDiagnosticCode, SigmaAdapterError};
pub use parse::{RuleLimits, RuleLoad, load_rules, load_rules_from_paths};
