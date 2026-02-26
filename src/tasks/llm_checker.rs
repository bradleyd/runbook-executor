use std::sync::Arc;

use crate::llm_client::LlmClient;
use crate::tasks::result::{LlmVerdict, StepResult, StepStatus};
use async_trait::async_trait;
use graph_flow::{Context, NextAction, Task, TaskResult};
use serde::Deserialize;

pub struct LlmChecker {
    pub llm: Arc<dyn LlmClient>,
}

#[derive(Deserialize)]
struct Verdict {
    passed: bool,
    reasoning: String,
}

#[async_trait]
impl Task for LlmChecker {
    fn id(&self) -> &str {
        "llm_checker"
    }

    async fn run(&self, context: Context) -> graph_flow::Result<TaskResult> {
        let mut result: StepResult = context
            .get("step_result")
            .await
            .expect("no step result in context");

        let step: crate::runbook::Step = context
            .get("current_step_data")
            .await
            .expect("no current step in context");

        let prompt = format!(
            r#"You are evaluating whether a runbook step succeeded.

Expected outcome: {}
Command stdout: {}
Command stderr: {}
Exit code: {:?}

Respond with ONLY a JSON object with two fields:
- "passed": true if the output indicates success, false otherwise
- "reasoning": one sentence explaining your decision"#,
            step.expected_outcome, result.stdout, result.stderr, result.exit_code
        );

        println!(
            "[llm] evaluating step {} output against expected outcome",
            step.index
        );

        if let Some(response) = self.llm.generate("qwen2.5:14b", &prompt).await {
            if let Ok(v) = serde_json::from_str::<Verdict>(&response) {
                if !v.passed {
                    result.status = StepStatus::Failed;
                }
                result.llm_verdict = Some(LlmVerdict {
                    passed: v.passed,
                    reasoning: v.reasoning,
                });
            }
        }

        context.set("step_result", result).await;
        Ok(TaskResult::new(
            None,
            NextAction::GoTo("evaluator".to_string()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runbook::{Step, StepType};
    use crate::test_helpers::mocks::MockLlmClient;
    use graph_flow::Task;

    fn make_step() -> Step {
        Step {
            index: 0,
            context: String::new(),
            code: "echo ok".to_string(),
            step_type: StepType::Shell,
            intent: String::new(),
            expected_outcome: "should print ok".to_string(),
        }
    }

    fn make_step_result() -> StepResult {
        StepResult {
            step_index: 0,
            stdout: "ok".to_string(),
            stderr: String::new(),
            exit_code: Some(0),
            status: StepStatus::Succeeded,
            llm_verdict: None,
        }
    }

    #[tokio::test]
    async fn passing_verdict_keeps_succeeded() {
        let llm = Arc::new(MockLlmClient::new(vec![
            r#"{"passed": true, "reasoning": "output matches expected"}"#.to_string(),
        ]));
        let checker = LlmChecker { llm };

        let ctx = Context::new();
        ctx.set("step_result", make_step_result()).await;
        ctx.set("current_step_data", make_step()).await;

        checker.run(ctx.clone()).await.unwrap();

        let result: StepResult = ctx.get("step_result").await.unwrap();
        assert_eq!(result.status, StepStatus::Succeeded);
        assert!(result.llm_verdict.unwrap().passed);
    }

    #[tokio::test]
    async fn failing_verdict_flips_to_failed() {
        let llm = Arc::new(MockLlmClient::new(vec![
            r#"{"passed": false, "reasoning": "output does not match"}"#.to_string(),
        ]));
        let checker = LlmChecker { llm };

        let ctx = Context::new();
        ctx.set("step_result", make_step_result()).await;
        ctx.set("current_step_data", make_step()).await;

        checker.run(ctx.clone()).await.unwrap();

        let result: StepResult = ctx.get("step_result").await.unwrap();
        assert_eq!(result.status, StepStatus::Failed);
        assert!(!result.llm_verdict.unwrap().passed);
    }

    #[tokio::test]
    async fn unavailable_llm_leaves_result_unchanged() {
        let llm = Arc::new(MockLlmClient::unavailable());
        let checker = LlmChecker { llm };

        let ctx = Context::new();
        ctx.set("step_result", make_step_result()).await;
        ctx.set("current_step_data", make_step()).await;

        checker.run(ctx.clone()).await.unwrap();

        let result: StepResult = ctx.get("step_result").await.unwrap();
        assert_eq!(result.status, StepStatus::Succeeded);
        assert!(result.llm_verdict.is_none());
    }
}
