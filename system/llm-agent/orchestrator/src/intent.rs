use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A single intent produced by the LLM.
/// Rust validates this before any Nix change is made.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Intent {
    pub skill: String,
    pub version: String,
    pub params: HashMap<String, serde_json::Value>,
}

/// The result of validating an intent.
#[derive(Debug, Clone, Serialize)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<String>,
    pub suggestion: Option<String>,
}

impl Intent {
    /// Try to parse a JSON string into an Intent.
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

impl ValidationResult {
    pub fn ok() -> Self {
        Self {
            valid: true,
            errors: vec![],
            suggestion: None,
        }
    }

    pub fn fail(errors: Vec<String>) -> Self {
        Self {
            valid: false,
            errors,
            suggestion: None,
        }
    }
}
