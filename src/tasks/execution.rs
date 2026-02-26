use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub step_index: usize,
    pub timestamp: DateTime<Utc>,
    pub message: String,
}

impl LogEntry {
    pub fn new(step_index: usize, message: impl Into<String>) -> Self {
        Self {
            step_index,
            timestamp: Utc::now(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RunbookStatus {
    Succeeded,
    Failed,
    Remediated,
    RemediationFailed,
}
