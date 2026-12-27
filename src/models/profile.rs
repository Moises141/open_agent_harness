use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub schema_version: u32,
    #[serde(default = "default_incomplete")]
    pub status: String,
    #[serde(default)]
    pub confirmed_by_human: bool,
    #[serde(default)]
    pub hardware: Option<Value>,
    #[serde(default)]
    pub operating_system: Option<Value>,
    #[serde(default)]
    pub file_structure: Option<Value>,
    #[serde(default)]
    pub permissions: Option<Permissions>,
    #[serde(default)]
    pub scope: Option<Scope>,
    #[serde(default)]
    pub audiences: Vec<Value>,
    #[serde(default)]
    pub env_vars: Option<Value>,
    #[serde(default)]
    pub language: Option<Value>,
    #[serde(default)]
    pub testing: Option<Testing>,
    #[serde(default)]
    pub dependencies: Option<Dependencies>,
    #[serde(default)]
    pub database: Option<Value>,
    #[serde(default)]
    pub assumptions: Vec<Assumption>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
}

fn default_incomplete() -> String {
    "incomplete".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub install_dependencies: Option<String>,
    #[serde(default)]
    pub package_managers: Vec<String>,
    #[serde(default)]
    pub shell_commands: Option<String>,
    #[serde(default)]
    pub shell_allowlist: Vec<String>,
    #[serde(default)]
    pub shell_denylist: Vec<String>,
    #[serde(default)]
    pub file_scope: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub network_allowlist: Vec<String>,
    #[serde(default)]
    pub git_actions: Option<String>,
    #[serde(default)]
    pub forbidden_paths: Vec<String>,
    #[serde(default)]
    pub rollback_protocol: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scope {
    #[serde(default)]
    pub may_change: Vec<String>,
    #[serde(default)]
    pub must_not_change: Vec<String>,
    #[serde(default)]
    pub existing_code_policy: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Testing {
    #[serde(default)]
    pub framework: Option<String>,
    #[serde(default)]
    pub definition_of_done: Vec<String>,
    #[serde(default)]
    pub required_commands: Vec<String>,
    #[serde(default)]
    pub coverage_expectation: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Dependencies {
    #[serde(default)]
    pub policy: Option<String>,
    #[serde(default)]
    pub prefer_stdlib: Option<bool>,
    #[serde(default)]
    pub approved: Vec<String>,
    #[serde(default)]
    pub banned: Vec<String>,
    #[serde(default)]
    pub licenses_allowed: Vec<String>,
    #[serde(default)]
    pub versioning: Option<String>,
    #[serde(default)]
    pub lockfile: Option<String>,
    #[serde(default)]
    pub security_scanning: Vec<String>,
    #[serde(default)]
    pub resolver_check_command: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Assumption {
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub assumed_value: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub confirmed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Decision {
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub change: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub alternatives_rejected: Vec<String>,
    #[serde(default)]
    pub preflight_passed: Option<bool>,
}
