use crate::llm_client::LlmClient;
use crate::runbook::Step;
use serde::Deserialize;

#[derive(Deserialize)]
struct StepMeta {
    intent: String,
    expected_outcome: String,
}

pub async fn enrich_steps(
    steps: Vec<Step>,
    label: &str,
    llm: &dyn LlmClient,
) -> anyhow::Result<Vec<Step>> {
    let mut enriched = Vec::with_capacity(steps.len());

    for mut step in steps {
        if step.context.is_empty() {
            enriched.push(step);
            continue;
        }

        let prompt = format!(
            r#"You are analyzing a runbook step. Given the context and command below, respond with ONLY a JSON object with two fields:
- "intent": a single sentence describing what this step is trying to accomplish
- "expected_outcome": a single sentence describing what success looks like

Context: {}
Command: {}

Respond with only the JSON object, no explanation."#,
            step.context, step.code
        );

        println!("[llm] extracting intent for {} step {}", label, step.index);

        if let Some(response) = llm.generate("qwen2.5:7b", &prompt).await {
            if let Ok(meta) = serde_json::from_str::<StepMeta>(&response) {
                step.intent = meta.intent;
                step.expected_outcome = meta.expected_outcome;
            }
        }

        enriched.push(step);
    }

    Ok(enriched)
}
