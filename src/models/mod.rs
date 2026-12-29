pub mod agent;
pub mod db;
pub mod handoff;
pub mod profile;
pub mod protocol;
pub mod queue;
pub mod security;
pub mod skill;
pub mod state;
pub mod tool;
pub mod verification;

pub use agent::{AgentDefinition, AgentSkills};
pub use db::DbConventions;
#[allow(unused_imports)]
pub use handoff::{ChangedItem, Handoff, InvariantToProtect, OpenQuestion, TruthClaim};
pub use profile::Profile;
pub use protocol::Protocol;
pub use queue::{Queue, Task, TaskSize, TaskStatus};
pub use security::Security;
pub use skill::SkillDefinition;
pub use state::{Invariant, State};
pub use tool::{ToolDefinition, ToolMode};
pub use verification::{DoneCheckItem, VerificationCheck, VerificationReport, VerificationResult};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DeployedPatch {
    pub id: String,
    pub summary: String,
    pub commit: Option<String>,
    pub why: String,
}
