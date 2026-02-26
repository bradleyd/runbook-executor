use anyhow::anyhow;
use graph_flow::{FlowRunner, InMemorySessionStorage, Session, SessionStorage};
use std::sync::Arc;

use crate::tasks::execution::{LogEntry, RunbookStatus};

mod command_runner;
mod llm_client;
mod parser;
mod runbook;
mod tasks;
#[cfg(test)]
mod test_helpers;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .expect("usage: runbook-executor <path>");
    let markdown = std::fs::read_to_string(&path)?;

    let ollama = Arc::new(llm_client::OllamaClient::new("http://localhost:11434"));
    let shell_runner = Arc::new(command_runner::ShellCommandRunner);

    let runbook = parser::parse(&markdown, ollama.as_ref()).await?;

    let graph = Arc::new(tasks::build_graph(ollama, shell_runner));
    let storage = Arc::new(InMemorySessionStorage::new());
    let runner = FlowRunner::new(graph, storage.clone());

    let session = Session::new_from_task("runbook-session".to_string(), "dispatcher");
    session
        .context
        .set("execution_log", Vec::<LogEntry>::new())
        .await;
    session.context.set("runbook", runbook).await;
    session.context.set("current_step", 0usize).await;
    session.context.set("in_remediation", false).await;

    storage.save(session).await?;

    loop {
        let result = runner.run("runbook-session").await?;
        match result.status {
            graph_flow::ExecutionStatus::Completed => {
                break;
            }
            graph_flow::ExecutionStatus::Error(e) => {
                println!("[executor] error: {}", e);
                break;
            }
            _ => {
                // still running, continue
            }
        }
    }

    // retrieve final status from storage
    let session = storage
        .get("runbook-session")
        .await?
        .ok_or_else(|| anyhow!("session not found after execution"))?;

    let final_status: Option<RunbookStatus> = session.context.get("runbook_status").await;
    match final_status {
        Some(RunbookStatus::Succeeded) => println!("[executor] runbook completed successfully"),
        Some(RunbookStatus::Remediated) => {
            println!("[executor] runbook failed but remediation completed")
        }
        Some(RunbookStatus::RemediationFailed) => println!(
            "[executor] runbook failed and remediation failed — manual intervention required"
        ),
        Some(RunbookStatus::Failed) => {
            println!("[executor] runbook failed — no remediation steps defined")
        }
        None => println!("[executor] runbook exited with unknown status"),
    }

    Ok(())
}
