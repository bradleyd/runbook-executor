use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub step_index: usize,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub status: StepStatus,
    pub llm_verdict: Option<LlmVerdict>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StepStatus {
    Succeeded,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmVerdict {
    pub passed: bool,
    pub reasoning: String,
}
