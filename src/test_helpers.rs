#[cfg(test)]
pub mod mocks {
    use crate::command_runner::{CommandOutput, CommandRunner};
    use crate::llm_client::LlmClient;
    use async_trait::async_trait;
    use std::sync::Mutex;

    pub struct MockLlmClient {
        responses: Mutex<Vec<String>>,
    }

    impl MockLlmClient {
        pub fn new(responses: Vec<String>) -> Self {
            Self {
                responses: Mutex::new(responses),
            }
        }

        pub fn unavailable() -> Self {
            Self::new(vec![])
        }
    }

    #[async_trait]
    impl LlmClient for MockLlmClient {
        async fn generate(&self, _model: &str, _prompt: &str) -> Option<String> {
            let mut responses = self.responses.lock().unwrap();
            if responses.is_empty() {
                None
            } else {
                Some(responses.remove(0))
            }
        }
    }

    pub struct MockCommandRunner {
        results: Mutex<Vec<Result<CommandOutput, String>>>,
    }

    impl MockCommandRunner {
        pub fn new(results: Vec<Result<CommandOutput, String>>) -> Self {
            Self {
                results: Mutex::new(results),
            }
        }

        pub fn success(stdout: &str) -> Self {
            Self::new(vec![Ok(CommandOutput {
                stdout: stdout.to_string(),
                stderr: String::new(),
                exit_code: Some(0),
                success: true,
            })])
        }

        pub fn failure(stderr: &str) -> Self {
            Self::new(vec![Ok(CommandOutput {
                stdout: String::new(),
                stderr: stderr.to_string(),
                exit_code: Some(1),
                success: false,
            })])
        }
    }

    #[async_trait]
    impl CommandRunner for MockCommandRunner {
        async fn run_command(&self, _command: &str) -> Result<CommandOutput, String> {
            let mut results = self.results.lock().unwrap();
            if results.is_empty() {
                Err("no more mock results".to_string())
            } else {
                results.remove(0)
            }
        }
    }
}
