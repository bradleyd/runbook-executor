use std::sync::Arc;

use async_trait::async_trait;
use graph_flow::{Context, NextAction, Task, TaskResult};

use crate::command_runner::CommandRunner;
use crate::tasks::result::{StepResult, StepStatus};

pub struct HttpExecutor {
    pub runner: Arc<dyn CommandRunner>,
}

#[async_trait]
impl Task for HttpExecutor {
    fn id(&self) -> &str {
        "http_executor"
    }

    async fn run(&self, context: Context) -> graph_flow::Result<TaskResult> {
        let step: crate::runbook::Step = context
            .get("current_step_data")
            .await
            .expect("no current step in context");

        let result = match self.runner.run_command(&step.code).await {
            Ok(out) => StepResult {
                step_index: step.index,
                stdout: out.stdout,
                stderr: out.stderr,
                exit_code: out.exit_code,
                status: if out.success {
                    StepStatus::Succeeded
                } else {
                    StepStatus::Failed
                },
                llm_verdict: None,
            },
            Err(e) => StepResult {
                step_index: step.index,
                stdout: String::new(),
                stderr: e,
                exit_code: None,
                status: StepStatus::Failed,
                llm_verdict: None,
            },
        };

        let next = if step.expected_outcome.is_empty() {
            "evaluator"
        } else {
            "llm_checker"
        };

        context.set("step_result", result).await;
        Ok(TaskResult::new(None, NextAction::GoTo(next.to_string())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runbook::{Step, StepType};
    use crate::test_helpers::mocks::MockCommandRunner;
    use graph_flow::Task;

    fn http_step(index: usize, code: &str) -> Step {
        Step {
            index,
            context: String::new(),
            code: code.to_string(),
            step_type: StepType::Http,
            intent: String::new(),
            expected_outcome: String::new(),
        }
    }

    fn http_step_with_expected(index: usize, code: &str) -> Step {
        Step {
            index,
            context: String::new(),
            code: code.to_string(),
            step_type: StepType::Http,
            intent: String::new(),
            expected_outcome: "200 OK".to_string(),
        }
    }

    #[tokio::test]
    async fn success_returns_succeeded_status() {
        let runner = Arc::new(MockCommandRunner::success("200 OK"));
        let executor = HttpExecutor { runner };

        let ctx = Context::new();
        ctx.set("current_step_data", http_step(0, "curl localhost"))
            .await;

        let result = executor.run(ctx.clone()).await.unwrap();
        assert_eq!(
            result.next_action,
            NextAction::GoTo("evaluator".to_string())
        );

        let step_result: StepResult = ctx.get("step_result").await.unwrap();
        assert_eq!(step_result.status, StepStatus::Succeeded);
    }

    #[tokio::test]
    async fn failure_returns_failed_status() {
        let runner = Arc::new(MockCommandRunner::failure("connection refused"));
        let executor = HttpExecutor { runner };

        let ctx = Context::new();
        ctx.set("current_step_data", http_step(0, "curl localhost"))
            .await;

        executor.run(ctx.clone()).await.unwrap();

        let step_result: StepResult = ctx.get("step_result").await.unwrap();
        assert_eq!(step_result.status, StepStatus::Failed);
    }

    #[tokio::test]
    async fn routes_to_llm_checker_when_expected_outcome_exists() {
        let runner = Arc::new(MockCommandRunner::success("ok"));
        let executor = HttpExecutor { runner };

        let ctx = Context::new();
        ctx.set(
            "current_step_data",
            http_step_with_expected(0, "curl localhost"),
        )
        .await;

        let result = executor.run(ctx).await.unwrap();
        assert_eq!(
            result.next_action,
            NextAction::GoTo("llm_checker".to_string())
        );
    }
}
