use crate::{runbook::StepType, tasks::execution::RunbookStatus};
use anyhow::anyhow;
use async_trait::async_trait;
use graph_flow::{Context, NextAction, Task, TaskResult};

pub struct Dispatcher;

#[async_trait]
impl Task for Dispatcher {
    fn id(&self) -> &str {
        "dispatcher"
    }

    async fn run(&self, context: Context) -> graph_flow::Result<TaskResult> {
        let index: usize = context
            .get("current_step")
            .await
            .ok_or_else(|| anyhow!("dispatcher: no current_step in context"))?;

        let in_remediation: bool = context
            .get("in_remediation")
            .await
            .ok_or_else(|| anyhow!("dispatcher: no in_remediation in context"))?;

        let runbook: crate::runbook::ParsedRunbook = context
            .get("runbook")
            .await
            .ok_or_else(|| anyhow!("dispatcher: no runbook in context"))?;

        let steps = if in_remediation {
            &runbook.remediation_steps
        } else {
            &runbook.steps
        };

        if index >= steps.len() {
            println!(
                "[executor] {} complete",
                if in_remediation {
                    "remediation"
                } else {
                    "runbook"
                }
            );
            if in_remediation {
                context
                    .set("runbook_status", RunbookStatus::Remediated)
                    .await;
            } else {
                context
                    .set("runbook_status", RunbookStatus::Succeeded)
                    .await;
            }
            return Ok(TaskResult::new(None, NextAction::End));
        }

        let step = &steps[index];
        println!(
            "[step {}/{}] {}",
            index + 1,
            steps.len(),
            if step.intent.is_empty() {
                step.context.chars().take(80).collect::<String>()
            } else {
                step.intent.clone()
            }
        );

        println!("[command] {}", step.code.trim());
        context.set("current_step_data", step.clone()).await;

        let next = match step.step_type {
            StepType::Shell => "shell_executor",
            StepType::Http => "http_executor",
        };

        Ok(TaskResult::new(None, NextAction::GoTo(next.to_string())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runbook::{ParsedRunbook, Step};
    use graph_flow::Task;

    fn make_runbook(steps: Vec<Step>, remediation_steps: Vec<Step>) -> ParsedRunbook {
        ParsedRunbook {
            title: "Test".to_string(),
            steps,
            remediation_steps,
        }
    }

    fn shell_step(index: usize, code: &str) -> Step {
        Step {
            index,
            context: String::new(),
            code: code.to_string(),
            step_type: StepType::Shell,
            intent: String::new(),
            expected_outcome: String::new(),
        }
    }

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

    #[tokio::test]
    async fn routes_shell_step_to_shell_executor() {
        let ctx = Context::new();
        ctx.set("current_step", 0usize).await;
        ctx.set("in_remediation", false).await;
        ctx.set(
            "runbook",
            make_runbook(vec![shell_step(0, "echo hi")], vec![]),
        )
        .await;

        let result = Dispatcher.run(ctx).await.unwrap();
        assert_eq!(result.next_action, NextAction::GoTo("shell_executor".to_string()));
    }

    #[tokio::test]
    async fn routes_http_step_to_http_executor() {
        let ctx = Context::new();
        ctx.set("current_step", 0usize).await;
        ctx.set("in_remediation", false).await;
        ctx.set(
            "runbook",
            make_runbook(vec![http_step(0, "curl localhost")], vec![]),
        )
        .await;

        let result = Dispatcher.run(ctx).await.unwrap();
        assert_eq!(result.next_action, NextAction::GoTo("http_executor".to_string()));
    }

    #[tokio::test]
    async fn ends_when_steps_exhausted() {
        let ctx = Context::new();
        ctx.set("current_step", 1usize).await;
        ctx.set("in_remediation", false).await;
        ctx.set(
            "runbook",
            make_runbook(vec![shell_step(0, "echo hi")], vec![]),
        )
        .await;

        let result = Dispatcher.run(ctx.clone()).await.unwrap();
        assert_eq!(result.next_action, NextAction::End);

        let status: RunbookStatus = ctx.get("runbook_status").await.unwrap();
        assert_eq!(status, RunbookStatus::Succeeded);
    }

    #[tokio::test]
    async fn sets_remediated_status_when_remediation_exhausted() {
        let ctx = Context::new();
        ctx.set("current_step", 1usize).await;
        ctx.set("in_remediation", true).await;
        ctx.set(
            "runbook",
            make_runbook(vec![], vec![shell_step(0, "rollback.sh")]),
        )
        .await;

        let result = Dispatcher.run(ctx.clone()).await.unwrap();
        assert_eq!(result.next_action, NextAction::End);

        let status: RunbookStatus = ctx.get("runbook_status").await.unwrap();
        assert_eq!(status, RunbookStatus::Remediated);
    }
}
