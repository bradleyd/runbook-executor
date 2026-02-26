use crate::llm_client::LlmClient;
use crate::runbook::{ParsedRunbook, Step, StepType};
pub mod extractor;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

pub async fn parse(markdown: &str, llm: &dyn LlmClient) -> anyhow::Result<ParsedRunbook> {
    let mut steps: Vec<Step> = Vec::new();
    let mut remediation_steps: Vec<Step> = Vec::new();
    let mut title = String::new();

    let mut current_prose = String::new();
    let mut in_remediation = false;
    let mut in_code_block = false;
    let mut current_code = String::new();
    let mut current_lang = String::new();
    let mut step_index = 0;
    let mut remediation_index = 0;

    let parser = Parser::new_ext(markdown, Options::empty());

    for event in parser {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            }) => {
                // next text event will be the title
            }
            Event::Start(Tag::Heading { .. }) => {
                // reset prose on new heading
                current_prose.clear();
            }
            Event::Text(text) => {
                let text_str = text.as_ref();
                // detect remediation headings
                if text_str.to_lowercase().contains("rollback")
                    || text_str.to_lowercase().contains("remediat")
                {
                    in_remediation = true;
                    current_prose.clear();
                } else if in_code_block {
                    current_code.push_str(text_str);
                } else {
                    if title.is_empty() {
                        title = text_str.to_string();
                    }
                    current_prose.push_str(text_str);
                    current_prose.push(' ');
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code_block = true;
                current_code.clear();
                current_lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(lang) => lang.to_string(),
                    pulldown_cmark::CodeBlockKind::Indented => String::new(),
                };
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;

                let step_type = match current_lang.trim() {
                    "bash" | "sh" | "" => StepType::Shell,
                    "curl" | "http" => StepType::Http,
                    _ => StepType::Shell,
                };

                let step = Step {
                    index: if in_remediation {
                        remediation_index
                    } else {
                        step_index
                    },
                    context: current_prose.trim().to_string(),
                    code: current_code.trim().to_string(),
                    step_type,
                    intent: String::new(), // filled by extractor
                    expected_outcome: String::new(),
                };

                if in_remediation {
                    remediation_steps.push(step);
                    remediation_index += 1;
                } else {
                    steps.push(step);
                    step_index += 1;
                }

                current_prose.clear();
            }
            _ => {}
        }
    }

    // run LLM extraction on each step
    let steps = extractor::enrich_steps(steps, "steps", llm).await?;
    let remediation_steps = extractor::enrich_steps(remediation_steps, "remediation", llm).await?;

    Ok(ParsedRunbook {
        title,
        steps,
        remediation_steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::mocks::MockLlmClient;

    #[tokio::test]
    async fn parses_title_and_step_count_without_llm() {
        let md = r#"# Deploy Service

## Step 1: Check status

```bash
systemctl status myservice
```

## Step 2: Restart

```bash
systemctl restart myservice
```
"#;
        let llm = MockLlmClient::unavailable();
        let runbook = parse(md, &llm).await.unwrap();

        assert_eq!(runbook.title, "Deploy Service");
        assert_eq!(runbook.steps.len(), 2);
        assert_eq!(runbook.remediation_steps.len(), 0);
    }

    #[tokio::test]
    async fn detects_remediation_section_boundary() {
        let md = r#"# My Runbook

## Deploy

```bash
deploy.sh
```

## Rollback Steps

```bash
rollback.sh
```

```bash
cleanup.sh
```
"#;
        let llm = MockLlmClient::unavailable();
        let runbook = parse(md, &llm).await.unwrap();

        assert_eq!(runbook.steps.len(), 1);
        assert_eq!(runbook.remediation_steps.len(), 2);
    }

    #[tokio::test]
    async fn maps_code_block_language_to_step_type() {
        let md = r#"# API Runbook

## Check health

```bash
echo ok
```

## Call API

```curl
curl http://localhost/health
```
"#;
        let llm = MockLlmClient::unavailable();
        let runbook = parse(md, &llm).await.unwrap();

        assert!(matches!(runbook.steps[0].step_type, StepType::Shell));
        assert!(matches!(runbook.steps[1].step_type, StepType::Http));
    }

    #[tokio::test]
    async fn llm_enrichment_populates_intent_and_expected_outcome() {
        let md = r#"# Runbook

## Check disk space

```bash
df -h
```
"#;
        let llm = MockLlmClient::new(vec![
            r#"{"intent": "Check available disk space", "expected_outcome": "Disk usage below 90%"}"#.to_string(),
        ]);
        let runbook = parse(md, &llm).await.unwrap();

        assert_eq!(runbook.steps[0].intent, "Check available disk space");
        assert_eq!(runbook.steps[0].expected_outcome, "Disk usage below 90%");
    }
}
