# Synapse IDE

An open-source, Rust-powered autonomous multi-agent desktop IDE that unifies official **OpenAI Codex**, **Claude Code**, and **Antigravity CLI** subscriptions — alongside any OpenAI-compatible custom LLM API — in a single native workspace.

## Features

- **Autonomous Agent Council (Plan-First Workflow)**
  - **Advisor & Planner:** Collaborates with you first to clarify requirements and draft an architectural plan. Downstream agents never run until you approve the plan.
  - **Implementer:** Turns the approved plan into code and surfaces file patches directly in the Diff & Patch view.
  - **Auditor:** Reviews generated code against the plan and automatically routes revision requests back to the Implementer until approved.
- **Council Mode Toggle:** Switch effortlessly between multi-agent orchestration and direct single-model chat with categorized model selection.
- **Customizable Roles, Models & Reasoning Effort:** Assign any subscription CLI to any stage, customize system prompts, pick models, and adjust reasoning effort (`Low`, `Medium`, `High`, `Max`).
- **Official Subscription CLI Integration:** Uses your existing official CLI OAuth sessions (`codex`, `claude`, `agy`) without requiring separate API keys, with built-in status detection, connection tests, and one-click CLI install triggers.
- **Custom OpenAI-Compatible Providers:** Add OpenRouter, DeepSeek, Groq, local Ollama, or any OpenAI-compatible `Base URL + API Key` from Settings and auto-fetch available models via `GET /models`.
- **4-Hour & Weekly Quota Tracking:** Tracks separate 4-hour and weekly usage per provider, syncing from local CLI session logs where available.
- **Native Rust Performance:** Built with `tokio` + `axum` on the backend and `tao` + `wry` (WebView2) for a lightweight native desktop experience.

## Download

Pre-built installers for **Windows** (`.exe` Setup & `.zip`), **macOS** (Apple Silicon & Intel `.dmg`), and **Linux** (`.deb` & `.tar.gz`) are published on the [Releases](https://github.com/denizpekova/synapse-ide/releases) page.

## Getting Started

### Prerequisites

- [Rust](https://rustup.rs/) (edition 2024 / 1.85+)
- Windows 10 or 11 (WebView2 runtime included)
- Optional official CLIs: `codex`, `claude`, `agy`

### Run from Source

```bash
git clone https://github.com/denizpekova/synapse-ide.git
cd synapse-ide
cargo run
```

### Release Build

```bash
cargo build --release
```

The compiled executable will be located at `target/release/synapse-ide.exe`.

## Project Structure

```text
synapse-ide/
├── build.rs              # Generates Windows .ico and embeds executable icon resource
├── src/
│   ├── main.rs           # Native desktop window (tao) and WebView2 host (wry)
│   ├── server.rs         # Local Axum HTTP API and state management
│   ├── orchestrator.rs   # Interactive planning gate and autonomous revision loop
│   ├── providers.rs      # Official CLI runner and OpenAI-compatible HTTP client
│   ├── subscriptions.rs  # CLI detection, OAuth login, and installer launcher
│   ├── quota.rs          # 4-hour and weekly quota tracker with local log sync
│   └── protocol.rs       # Council roles, effort levels, and message types
└── ui/
    └── index.html        # Embedded desktop UI
```

## Contributing

Issues and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines, rules, and the pull request workflow before submitting changes.

## License

Licensed under the [GNU General Public License v3.0](LICENSE).
