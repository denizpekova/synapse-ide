use crate::state::{load_json_config, save_json_config};
use serde::{Deserialize, Serialize};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServer {
    pub id: String,
    pub name: String,
    pub target: String,
    pub last_status: String,
}

pub fn load_mcps() -> Vec<McpServer> {
    load_json_config("mcp.json").unwrap_or_default()
}

pub fn save_mcps(list: &[McpServer]) {
    save_json_config("mcp.json", &list);
}

fn run_cli(program: &str, args: &[String]) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("{program} çalıştırılamadı: {e}"))?;
    if out.status.success() {
        Ok(format!("{program}: eklendi"))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(format!(
            "{program}: {}",
            if !err.is_empty() { err } else { stdout }
        ))
    }
}

pub fn sync_mcp_to_clis(name: &str, target: &str) -> String {
    let is_url = target.starts_with("http://") || target.starts_with("https://");
    let mut results: Vec<String> = Vec::new();

    if is_url {
        let codex_args = vec![
            "mcp".to_string(),
            "add".to_string(),
            name.to_string(),
            "--url".to_string(),
            target.to_string(),
        ];
        match run_cli("codex", &codex_args) {
            Ok(m) => results.push(m),
            Err(e) => results.push(e),
        }

        let claude_args = vec![
            "mcp".to_string(),
            "add".to_string(),
            "--transport".to_string(),
            "http".to_string(),
            name.to_string(),
            target.to_string(),
        ];
        match run_cli("claude", &claude_args) {
            Ok(m) => results.push(m),
            Err(e) => results.push(e),
        }
    } else {
        let parts: Vec<String> = target.split_whitespace().map(ToString::to_string).collect();
        if parts.is_empty() {
            return "Komut boş olamaz.".to_string();
        }
        let mut codex_args = vec![
            "mcp".to_string(),
            "add".to_string(),
            name.to_string(),
            "--".to_string(),
        ];
        codex_args.extend(parts.iter().cloned());
        match run_cli("codex", &codex_args) {
            Ok(m) => results.push(m),
            Err(e) => results.push(e),
        }

        let mut claude_args = vec![
            "mcp".to_string(),
            "add".to_string(),
            name.to_string(),
            "--".to_string(),
        ];
        claude_args.extend(parts);
        match run_cli("claude", &claude_args) {
            Ok(m) => results.push(m),
            Err(e) => results.push(e),
        }
    }

    results.join(" · ")
}

pub fn remove_mcp_from_clis(name: &str) {
    let args = vec!["mcp".to_string(), "remove".to_string(), name.to_string()];
    let _ = run_cli("codex", &args);
    let _ = run_cli("claude", &args);
}
