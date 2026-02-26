use crate::tasks::{
    execution::RunbookStatus,
    result::{StepResult, StepStatus},
};
use anyhow::anyhow;
use async_trait::async_trait;
use graph_flow::{Context, NextAction, Task, TaskResult};

pub struct Evaluator;

#[async_trait]
impl Task for Evaluator {
    fn id(&self) -> &str {
        "evaluator"
    }

    async fn run(&self, context: Context) -> graph_flow::Result<TaskResult> {
        let result: StepResult = context
            .get("step_result")
            .await
            .ok_or_else(|| anyhow!("evaluator: no step result found in context"))?;

        let index: usize = context
            .get("current_step")
            .await
            .ok_or_else(|| anyhow!("evaluator: no current_step found in context"))?;

        let in_remediation: bool = context
            .get("in_remediation")
            .await
            .ok_or_else(|| anyhow!("evaluator: no in_remediation found in context"))?;

        println!(
            "[{} step {}] {} — {}",
            if in_remediation {
                "remediation"
            } else {
                "runbook"
            },
            result.step_index,
            match result.status {
                StepStatus::Succeeded => "✓",
                StepStatus::Failed => "✗",
                StepStatus::Skipped => "⊘",
            },
            result
                .llm_verdict
                .as_ref()
                .map(|v| v.reasoning.as_str())
                .unwrap_or(match result.status {
                    StepStatus::Succeeded => "exited successfully",
                    StepStatus::Failed => "non-zero exit code",
                    StepStatus::Skipped => "step was skipped",
                })
        );

        let next = match result.status {
            StepStatus::Succeeded | StepStatus::Skipped => {
                context.set("current_step", index + 1).await;
                context
                    .set("runbook_status", RunbookStatus::Succeeded)
                    .await;
                NextAction::GoTo("dispatcher".to_string())
            }
            StepStatus::Failed => {
                if in_remediation {
                    println!(
                        "[executor] remediation failed at step {}, halting — \
                         manual intervention required",
                        result.step_index
                    );
                    context
                        .set("runbook_status", RunbookStatus::RemediationFailed)
                        .await;
                    NextAction::End
                } else {
                    println!(
                        "[executor] step {} failed, attempting remediation",
                        result.step_index
                    );
                    NextAction::GoTo("remediation_router".to_string())
                }
            }
        };

        Ok(TaskResult::new(None, next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_flow::Task;

    fn succeeded_result(index: usize) -> StepResult {
        StepResult {
            step_index: index,
            stdout: "ok".to_string(),
            stderr: String::new(),
            exit_code: Some(0),
            status: StepStatus::Succeeded,
            llm_verdict: None,
        }
    }

    fn failed_result(index: usize) -> StepResult {
        StepResult {
            step_index: index,
            stdout: String::new(),
            stderr: "error".to_string(),
            exit_code: Some(1),
            status: StepStatus::Failed,
            llm_verdict: None,
        }
    }

    #[tokio::test]
    async fn success_advances_step_and_loops_to_dispatcher() {
        let ctx = Context::new();
        ctx.set("step_result", succeeded_result(0)).await;
        ctx.set("current_step", 0usize).await;
        ctx.set("in_remediation", false).await;

        let result = Evaluator.run(ctx.clone()).await.unwrap();
        assert_eq!(
            result.next_action,
            NextAction::GoTo("dispatcher".to_string())
        );

        let step: usize = ctx.get("current_step").await.unwrap();
        assert_eq!(step, 1);

        let status: RunbookStatus = ctx.get("runbook_status").await.unwrap();
        assert_eq!(status, RunbookStatus::Succeeded);
    }

    #[tokio::test]
    async fn failure_routes_to_remediation_router() {
        let ctx = Context::new();
        ctx.set("step_result", failed_result(0)).await;
        ctx.set("current_step", 0usize).await;
        ctx.set("in_remediation", false).await;

        let result = Evaluator.run(ctx).await.unwrap();
        assert_eq!(
            result.next_action,
            NextAction::GoTo("remediation_router".to_string())
        );
    }

    #[tokio::test]
    async fn failure_during_remediation_halts_with_remediation_failed() {
        let ctx = Context::new();
        ctx.set("step_result", failed_result(0)).await;
        ctx.set("current_step", 0usize).await;
        ctx.set("in_remediation", true).await;

        let result = Evaluator.run(ctx.clone()).await.unwrap();
        assert_eq!(result.next_action, NextAction::End);

        let status: RunbookStatus = ctx.get("runbook_status").await.unwrap();
        assert_eq!(status, RunbookStatus::RemediationFailed);
    }
}
