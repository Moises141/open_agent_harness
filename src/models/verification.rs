use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub task: String,
    pub result: VerificationResult,
    #[serde(default)]
    pub checks: Vec<VerificationCheck>,
    #[serde(default)]
    pub definition_of_done: Vec<DoneCheckItem>,
    #[serde(default)]
    pub invariant_regressions: Vec<String>,
    #[serde(default)]
    pub flaky: Vec<String>,
    #[serde(default)]
    pub not_verified: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationResult {
    Pass,
    Fail,
    Partial,
}

impl std::fmt::Display for VerificationResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerificationResult::Pass => write!(f, "pass"),
            VerificationResult::Fail => write!(f, "fail"),
            VerificationResult::Partial => write!(f, "partial"),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VerificationCheck {
    pub name: String,
    pub command: String,
    pub exit_code: i32,
    pub result: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DoneCheckItem {
    pub item: String,
    pub met: bool,
}
