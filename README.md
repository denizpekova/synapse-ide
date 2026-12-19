<div align="center">

# synapse-ide

**Autonomous multi-agent desktop IDE — Codex, Claude Code & Antigravity in one workspace**

Unify your official CLI subscriptions and OpenAI-compatible LLM APIs inside a fast, open-source Rust desktop app.

[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg?style=flat-square)](CONTRIBUTING.md)
[![License: GPL v3](https://img.shields.io/badge/license-GPL--3.0-blue.svg?style=flat-square)](LICENSE)
[![Release](https://img.shields.io/github/v/release/denizpekova/synapse-ide?style=flat-square&color=8b73ff)](https://github.com/denizpekova/synapse-ide/releases)

<br />

<img src="assets/preview.jpg" alt="Synapse IDE Preview" width="100%" />

</div>

## Why

Developers with official **OpenAI Codex**, **Claude Code**, and **Antigravity CLI** subscriptions constantly bounce between separate terminals, copy-pasting plans from one model, code from another, and review feedback from a third.

**synapse-ide** brings all three into a single native Rust workspace: an Advisor plans with you first, and only after your approval does the autonomous council hand off between Implementer and Auditor until the diff is clean — or switch off Council Mode anytime for direct single-model streaming chat.

## What you get out of the box

| Part | What it already does |
| --- | --- |
| [`src/orchestrator.rs`](src/orchestrator.rs) | Plan-first consultation gate, approval handoff, autonomous Implementer ↔ Auditor revision loop, and single-model direct chat mode |
| [`src/providers.rs`](src/providers.rs) | Direct binary execution (no shell wrapper), live NDJSON/JSONL token streaming (`--json`, `stream-json`), reasoning effort control, and OpenAI-compatible HTTP client (`GET /models` + `/chat/completions`) |
| [`src/subscriptions.rs`](src/subscriptions.rs) | Official CLI detection (`codex`, `claude`, `agy`), Windows/macOS/Linux PATH resolution, official OAuth login/logout launchers, and one-click CLI install triggers |
| [`src/quota.rs`](src/quota.rs) | 4-hour and weekly quota tracking per vendor with live Codex CLI rollout log sync and direct links to official provider usage dashboards |
| [`src/checkpoint.rs`](src/checkpoint.rs) | Local patch checkpoints so applied file edits can be inspected and reverted safely |
| [`src/updater.rs`](src/updater.rs) | Automatic GitHub Releases update checker and one-click silent installer upgrade with auto-relaunch |
| [`src/ui/`](src/ui/) | Native **GPUI 0.3.0** GPU-accelerated desktop UI with frosted glass translucency, continuous-rounded panels, 5 themes + custom UI editor, Git & Pull Requests, visual Automation workflow canvas, Command Center (`Ctrl+P`), and TR/EN localization |

## Quick start

Pre-built installers for **Windows** (`.exe` Setup & `.zip`), **macOS** (Apple Silicon & Intel `.dmg`), and **Linux** (`.deb` & `.tar.gz`) are published on [Releases](https://github.com/denizpekova/synapse-ide/releases).

To build and run from source (requires Rust 1.85+):

```bash
git clone https://github.com/denizpekova/synapse-ide.git && cd synapse-ide
cargo check            # verify toolchain and dependencies
cargo run              # launch the native desktop IDE
cargo build --release  # build optimized executable
```

Start with [CONTRIBUTING.md](CONTRIBUTING.md) if you want to submit a feature or fix.

## Repository map

| Path | What it is |
| --- | --- |
| [`src/main.rs`](src/main.rs) | Native GPUI 0.3.0 window setup, frosted glass decorations, and Tokio runtime bootstrap |
| [`src/state.rs`](src/state.rs) | Thread-safe application state, session history, Git/PR refresh, MCP & custom provider storage |
| [`src/orchestrator.rs`](src/orchestrator.rs) | Planning gate and autonomous multi-agent revision engine |
| [`src/providers.rs`](src/providers.rs) | Direct CLI streaming runner (`codex`, `claude`, `agy`) and custom API client |
| [`src/subscriptions.rs`](src/subscriptions.rs) | Binary discovery, official auth status checks, login/logout, and installer launchers |
| [`src/protocol.rs`](src/protocol.rs) | Shared types for council roles, effort levels, messages, streaming deltas, and sessions |
| [`src/quota.rs`](src/quota.rs) | Per-vendor 4-hour and weekly quota state |
| [`src/checkpoint.rs`](src/checkpoint.rs) | File backup and rollback checkpoints for applied patches |
| [`src/updater.rs`](src/updater.rs) | GitHub Releases self-updater |
| [`src/icon.rs`](src/icon.rs) | Procedural Synapse orbital rings icon renderer |
| [`ui/index.html`](ui/index.html) | Embedded single-file desktop interface |
| [`installer/windows/`](installer/windows/synapse-setup.iss) | Inno Setup script for the Windows installer |
| [`.github/workflows/release.yml`](.github/workflows/release.yml) | Automated cross-platform CI/CD release pipeline |

## Security

Synapse IDE delegates authentication exclusively to official CLIs (`codex login`, `claude auth login`, `agy login`). It never scrapes browser cookies, never extracts private session tokens, and spawns resolved binaries directly without shell interpolation. Report vulnerabilities through the [Security Policy](SECURITY.md).

## Contributing

Issues and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md) before opening a PR.

## License

[GNU General Public License v3.0](LICENSE).
