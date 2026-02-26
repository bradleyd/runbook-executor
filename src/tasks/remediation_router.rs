use anyhow::anyhow;
use async_trait::async_trait;
use graph_flow::{Context, NextAction, Task, TaskResult};

use crate::tasks::execution::RunbookStatus;

pub struct RemediationRouter;

#[async_trait]
impl Task for RemediationRouter {
    fn id(&self) -> &str {
        "remediation_router"
    }

    async fn run(&self, context: Context) -> graph_flow::Result<TaskResult> {
        let runbook: crate::runbook::ParsedRunbook = context
            .get("runbook")
            .await
            .ok_or_else(|| anyhow!("remediation_router: no runbook in context"))?;

        if runbook.remediation_steps.is_empty() {
            println!("[executor] step failed and no remediation steps defined, halting");
            context.set("runbook_status", RunbookStatus::Failed).await;
            return Ok(TaskResult::new(None, NextAction::End));
        }

        println!("[executor] step failed, starting remediation");
        context.set("in_remediation", true).await;
        context.set("current_step", 0usize).await;

        Ok(TaskResult::new(
            None,
            NextAction::GoTo("dispatcher".to_string()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runbook::{ParsedRunbook, Step, StepType};
    use graph_flow::Task;

    fn make_runbook(remediation_steps: Vec<Step>) -> ParsedRunbook {
        ParsedRunbook {
            title: "Test".to_string(),
            steps: vec![],
            remediation_steps,
        }
    }

    fn shell_step(index: usize) -> Step {
        Step {
            index,
            context: String::new(),
            code: "rollback.sh".to_string(),
            step_type: StepType::Shell,
            intent: String::new(),
            expected_outcome: String::new(),
        }
    }

    #[tokio::test]
    async fn with_rollback_steps_sets_in_remediation_and_resets_step() {
        let ctx = Context::new();
        ctx.set("runbook", make_runbook(vec![shell_step(0)])).await;

        let result = RemediationRouter.run(ctx.clone()).await.unwrap();
        assert_eq!(
            result.next_action,
            NextAction::GoTo("dispatcher".to_string())
        );

        let in_remediation: bool = ctx.get("in_remediation").await.unwrap();
        assert!(in_remediation);

        let step: usize = ctx.get("current_step").await.unwrap();
        assert_eq!(step, 0);
    }

    #[tokio::test]
    async fn without_rollback_steps_halts_with_failed() {
        let ctx = Context::new();
        ctx.set("runbook", make_runbook(vec![])).await;

        let result = RemediationRouter.run(ctx.clone()).await.unwrap();
        assert_eq!(result.next_action, NextAction::End);

        let status: RunbookStatus = ctx.get("runbook_status").await.unwrap();
        assert_eq!(status, RunbookStatus::Failed);
    }
}
