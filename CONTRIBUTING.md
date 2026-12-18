# Contributing to Synapse IDE

Thank you for your interest in contributing to **Synapse IDE**. We welcome bug reports, feature proposals, documentation improvements, and pull requests.

## Ground Rules

1. **Official Integrations Only:** Subscription integrations must use official CLIs (`codex`, `claude`, `agy`) or standard OpenAI-compatible HTTP APIs. Pull requests that scrape browser cookies, reverse-engineer private session tokens, or bypass provider authentication will not be accepted.
2. **Keep Changes Focused:** One feature or fix per pull request. Avoid bundling unrelated refactors or formatting churn.
3. **Zero Warnings Policy:** All Rust code must compile cleanly with `cargo check` and pass `cargo fmt --check`.
4. **Respectful Collaboration:** Keep discussions constructive, technical, and welcoming in issues and PR reviews.

## Reporting Bugs

Before opening a new issue, check existing issues to avoid duplicates. Include:

- OS version and Rust toolchain version (`rustc --version`)
- Clear steps to reproduce the problem
- Expected vs. actual behavior
- Relevant logs or screenshots (redact any API keys or personal paths)

## Proposing Features

For major architectural changes, new agent workflows, or UI redesigns, please open an issue first so we can align on the design before you spend time implementing it.

## Pull Request Workflow

1. Fork the repository and create a feature branch from `main`:
   ```bash
   git checkout -b feat/your-feature-name
   ```
2. Make your changes and verify everything builds cleanly:
   ```bash
   cargo fmt
   cargo check
   cargo build
   ```
3. Write clear, imperative commit messages (e.g., `Add model refresh button for custom providers`, `Fix Windows CLI command resolution`).
4. Push your branch and open a Pull Request against `main` with a brief summary of what changed and how you tested it.

## Code Guidelines

- **Rust (`src/`):** Avoid `.unwrap()` in runtime paths; return `Result` or handle errors gracefully so the desktop app never panics.
- **UI (`ui/index.html`):** Keep the interface minimal, responsive, and consistent with the existing dark matte palette. Avoid adding heavy external runtime dependencies.
- **No Secrets:** Never commit API keys, local config files (`~/.synapse-ide/*`), or build artifacts (`/target/`).

## License

By contributing to Synapse IDE, you agree that your contributions will be licensed under the [GNU General Public License v3.0](LICENSE).
