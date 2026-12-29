use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Queue {
    pub schema_version: u32,
    #[serde(default)]
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSize {
    Trivial,
    Small,
    Large,
}

impl std::fmt::Display for TaskSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TaskSize::Trivial => write!(f, "trivial"),
            TaskSize::Small => write!(f, "small"),
            TaskSize::Large => write!(f, "large"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Routed,
    InProgress,
    Blocked,
    Verifying,
    Done,
    Escalated,
}

impl std::fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TaskStatus::Routed => write!(f, "routed"),
            TaskStatus::InProgress => write!(f, "in_progress"),
            TaskStatus::Blocked => write!(f, "blocked"),
            TaskStatus::Verifying => write!(f, "verifying"),
            TaskStatus::Done => write!(f, "done"),
            TaskStatus::Escalated => write!(f, "escalated"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    #[serde(default)]
    pub request: Option<String>,
    #[serde(default)]
    pub size: Option<TaskSize>,
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub assigned: Vec<String>,
    #[serde(default)]
    pub blocked_on: Option<String>,
    #[serde(default)]
    pub loop_count: u32,
    #[serde(default)]
    pub current_agent_index: usize,
}

impl Task {
    pub fn current_agent(&self) -> Option<&str> {
        self.assigned
            .get(self.current_agent_index)
            .map(|s| s.as_str())
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self.status,
            Some(TaskStatus::Done) | Some(TaskStatus::Escalated) | Some(TaskStatus::Blocked)
        )
    }
}
