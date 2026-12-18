# Security Policy

## Security Model

Synapse IDE is designed around strict local-first and official-integration principles:

- **No Credential Scraping:** Authentication is delegated strictly to official CLIs (`codex login`, `claude auth login`, `agy login`). Synapse never reads browser cookies or private OAuth tokens.
- **Direct Binary Execution:** Official CLIs are resolved directly to their executable paths and invoked with argument arrays rather than shell interpolation, preventing command injection.
- **Local-Only Bridge:** The embedded Axum HTTP server binds exclusively to `127.0.0.1` on an ephemeral port and is not exposed to external networks.
- **User-Controlled Secrets:** Custom OpenAI-compatible API keys added in Settings are stored locally in `~/.synapse-ide/custom_providers.json` and sent only to the user-configured endpoint.

## Supported Versions

Only the latest published release on the [Releases](https://github.com/denizpekova/synapse-ide/releases) page receives security fixes.

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, use GitHub's **Security → Advisories → Report a vulnerability** feature on this repository, or contact the maintainer directly with:

- A clear description of the vulnerability and its impact
- Minimal steps to reproduce
- Any suggested fix or mitigation

We aim to acknowledge reports within 72 hours and ship a patched release promptly once confirmed.
