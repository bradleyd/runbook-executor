pub mod dispatcher;
pub mod evaluator;
pub mod execution;
pub mod http;
pub mod llm_checker;
pub mod remediation_router;
pub mod result;
pub mod shell;

use crate::command_runner::CommandRunner;
use crate::llm_client::LlmClient;
use graph_flow::{Graph, GraphBuilder, Task};
use std::sync::Arc;

use dispatcher::Dispatcher;
use evaluator::Evaluator;
use http::HttpExecutor;
use llm_checker::LlmChecker;
use remediation_router::RemediationRouter;
use shell::ShellExecutor;

pub fn build_graph(llm: Arc<dyn LlmClient>, runner: Arc<dyn CommandRunner>) -> Graph {
    GraphBuilder::new("runbook_executor")
        .add_task(Arc::new(Dispatcher) as Arc<dyn Task>)
        .add_task(Arc::new(ShellExecutor { runner: runner.clone() }))
        .add_task(Arc::new(HttpExecutor { runner }))
        .add_task(Arc::new(LlmChecker { llm }))
        .add_task(Arc::new(Evaluator))
        .add_task(Arc::new(RemediationRouter))
        // dispatcher routes to executors
        .add_edge("dispatcher", "shell_executor")
        .add_edge("dispatcher", "http_executor")
        // executors route to llm_checker or directly to evaluator
        .add_edge("shell_executor", "llm_checker")
        .add_edge("shell_executor", "evaluator")
        .add_edge("http_executor", "evaluator")
        // llm_checker always goes to evaluator
        .add_edge("llm_checker", "evaluator")
        // evaluator loops back or remediates
        .add_edge("evaluator", "dispatcher")
        .add_edge("evaluator", "remediation_router")
        // remediation loops back through dispatcher
        .add_edge("remediation_router", "dispatcher")
        .build()
}
