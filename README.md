# runbook-executor

An agent-graph workflow built with [graph-flow](https://crates.io/crates/graph-flow) in Rust that parses Markdown runbooks and executes them step-by-step, using a local LLM (Ollama) to understand intent and verify outcomes.

## TL;DR

You hand it a Markdown runbook. It parses the steps, asks a local LLM what each step *should* do, executes the commands, asks the LLM whether the output *actually* matched expectations, and — if something fails — automatically runs the rollback/remediation section. The whole thing is wired as a directed graph where each node is an async task that reads/writes shared context and decides which node runs next.

## Flow Diagram

```
                          ┌─────────────────┐
                          │   Parse Runbook  │
                          │  (Markdown → Steps)│
                          └────────┬────────┘
                                   │
                          ┌────────▼────────┐
                          │   LLM Extractor  │  Ollama (qwen2.5:7b)
                          │  intent + expected│  enriches each step
                          │  outcome per step │
                          └────────┬────────┘
                                   │
            ┌──────────────────────▼──────────────────────┐
            │              GRAPH-FLOW LOOP                 │
            │                                              │
            │  ┌──────────────┐                            │
            │  │  Dispatcher   │ reads current step,       │
            │  │               │ routes by StepType        │
            │  └──┬────────┬──┘                            │
            │     │        │                               │
            │     │ Shell  │ HTTP                          │
            │     ▼        ▼                               │
            │  ┌──────┐ ┌──────┐                           │
            │  │Shell │ │HTTP  │  execute command           │
            │  │Exec  │ │Exec  │  via sh -c               │
            │  └──┬───┘ └──┬───┘                           │
            │     │        │                               │
            │     │  has expected_outcome?                  │
            │     │  ┌─yes─┤  no──┐                        │
            │     ▼  ▼     │      ▼                        │
            │  ┌──────────┐│  ┌──────────┐                 │
            │  │LLM       ││  │Evaluator │                 │
            │  │Checker   ││  │          │                 │
            │  │(14b)     ││  │          │                 │
            │  └────┬─────┘│  └────┬─────┘                 │
            │       │      │       │                       │
            │       └──────┘───────┤                       │
            │                      │                       │
            │              ┌───────▼───────┐               │
            │              │   Evaluator    │               │
            │              │               │               │
            │              │  ✓ pass →     │               │
            │              │    next step   │               │
            │              │    (dispatcher)│               │
            │              │               │               │
            │              │  ✗ fail →     │               │
            │              │    remediate   │               │
            │              └──┬─────────┬──┘               │
            │                 │         │                   │
            │          pass ──┘         └── fail            │
            │          ┌──┘                  │              │
            │          ▼                     ▼              │
            │  ┌──────────────┐  ┌───────────────────┐     │
            │  │  Dispatcher   │  │Remediation Router │     │
            │  │  (next step)  │  │                   │     │
            │  └──────────────┘  │ has rollback steps?│     │
            │                    │ yes → dispatcher    │     │
            │                    │ no  → halt (Failed) │     │
            │                    └───────────────────┘     │
            └──────────────────────────────────────────────┘

Final status:  Succeeded │ Remediated │ RemediationFailed │ Failed
```

### Graph Edges (from `tasks/mod.rs`)

```
dispatcher ──────→ shell_executor
dispatcher ──────→ http_executor
shell_executor ──→ llm_checker      (if expected_outcome exists)
shell_executor ──→ evaluator        (if no expected_outcome)
http_executor ───→ llm_checker      (if expected_outcome exists)
http_executor ───→ evaluator        (if no expected_outcome)
llm_checker ─────→ evaluator
evaluator ───────→ dispatcher       (step passed → advance)
evaluator ───────→ remediation_router (step failed)
remediation_router → dispatcher     (run rollback steps)
```

## Project Structure

```
src/
├── main.rs              # entry point — loads runbook, builds graph, runs loop
├── runbook.rs           # data types: ParsedRunbook, Step, StepType
├── parser/
│   ├── mod.rs           # Markdown → ParsedRunbook (pulldown-cmark)
│   └── extractor.rs     # LLM enrichment: intent + expected_outcome per step
└── tasks/
    ├── mod.rs           # build_graph() — wires all nodes + edges
    ├── dispatcher.rs    # reads current step, routes to shell or http executor
    ├── shell.rs         # runs bash commands via sh -c
    ├── http.rs          # runs curl/http commands via sh -c
    ├── llm_checker.rs   # asks LLM if output matches expected_outcome
    ├── evaluator.rs     # decides pass/fail/remediate
    ├── remediation_router.rs  # switches to rollback steps or halts
    ├── execution.rs     # LogEntry, RunbookStatus enum
    └── result.rs        # StepResult, StepStatus, LlmVerdict
```

## Runbook Format

Runbooks are **standard Markdown** files with a specific structure the parser understands:

### Required Structure

````markdown
# Title of the Runbook

## Any Section Heading

Prose describing what this step does and why.

```bash
some-command --flag
```

More prose for the next step.

```bash
another-command
```

## Rollback (or Remediation)

Prose describing the rollback step.

```bash
undo-command
```
````

### Rules

| Element | How it's parsed |
|---|---|
| `# H1` | Runbook title (first H1 text) |
| `## H2+` | Section headings — resets the prose buffer |
| Prose text | Captured as `context` for the next code block |
| `` ```bash `` or `` ```sh `` or bare `` ``` `` | Parsed as a **Shell** step |
| `` ```curl `` or `` ```http `` | Parsed as an **HTTP** step |
| Section containing "rollback" or "remediat" (case-insensitive) | All subsequent code blocks become **remediation steps** |

### LLM Enrichment

During parsing, each step's prose context and command are sent to **Ollama (qwen2.5:7b)** to extract:
- **intent** — what the step is trying to accomplish
- **expected_outcome** — what success looks like

If Ollama is unavailable, steps still execute but without LLM-based outcome verification.

## Prerequisites

- **Rust** (edition 2024 / nightly toolchain)
- **Ollama** running locally on `localhost:11434` with models:
  - `qwen2.5:7b` — used during parsing for intent extraction
  - `qwen2.5:14b` — used at runtime for outcome verification

### Install Ollama Models

```bash
ollama pull qwen2.5:7b
ollama pull qwen2.5:14b
```

## Usage

```bash
cargo run -- <path-to-runbook.md>
```

Example:

```bash
cargo run -- sample-runbook.md
```

## Testing

There are no tests yet. Here's a plan for adding them:

### Unit Tests

**Parser tests** (`src/parser/mod.rs`) — the highest value, no external dependencies:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    // Test that a simple runbook parses title + steps correctly
    // (call parse() with mock extractor or skip enrichment)
    #[tokio::test]
    async fn parses_title_and_steps() { ... }

    // Test that rollback section is detected
    #[tokio::test]
    async fn detects_rollback_section() { ... }

    // Test code block language → StepType mapping
    #[tokio::test]
    async fn maps_lang_to_step_type() { ... }
}
```

To make `parse()` testable without Ollama, extract the enrichment call behind a trait or feature flag so tests can skip LLM calls.

**Evaluator tests** (`src/tasks/evaluator.rs`) — verify routing logic:
- Succeeded step → advances `current_step`, routes to `dispatcher`
- Failed step (not in remediation) → routes to `remediation_router`
- Failed step (in remediation) → halts with `RemediationFailed`

**RemediationRouter tests** (`src/tasks/remediation_router.rs`):
- Runbook with remediation steps → sets `in_remediation`, routes to `dispatcher`
- Runbook without remediation steps → halts with `Failed`

### Integration Tests

Place in `tests/` directory. These require Ollama running:

```rust
// tests/full_runbook.rs
// Parse + execute a simple runbook with known-good commands (echo, true)
// and verify the final RunbookStatus is Succeeded

// tests/remediation_flow.rs
// Parse + execute a runbook where a step fails (false command)
// and verify remediation kicks in
```

### Running Tests

```bash
# Unit tests (no external dependencies once parser is refactored)
cargo test

# All tests including integration (requires Ollama running)
cargo test -- --include-ignored
```

## License

MIT
