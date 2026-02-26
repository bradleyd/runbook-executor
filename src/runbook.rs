use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedRunbook {
    pub title: String,
    pub steps: Vec<Step>,
    pub remediation_steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub index: usize,
    pub context: String, // prose preceding the code block
    pub code: String,    // raw content of the code block
    pub step_type: StepType,
    pub intent: String,           // LLM-extracted: what this step is trying to do
    pub expected_outcome: String, // LLM-extracted: what success looks like
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StepType {
    Shell,
    Http,
}
