use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Instant;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubscriptionVendor {
    Codex,
    ClaudeCode,
    AntigravityCli,
}

impl SubscriptionVendor {
    pub fn all() -> [Self; 3] {
        [Self::Codex, Self::ClaudeCode, Self::AntigravityCli]
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Codex => "OpenAI Codex",
            Self::ClaudeCode => "Claude Code",
            Self::AntigravityCli => "Antigravity CLI",
        }
    }

    pub fn plan_label(self) -> &'static str {
        match self {
            Self::Codex => "ChatGPT Plus / Pro / Team Aboneliği",
            Self::ClaudeCode => "Claude Pro / Max Aboneliği",
            Self::AntigravityCli => "Google Antigravity Aboneliği (agy CLI)",
        }
    }

    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::ClaudeCode => "claude",
            Self::AntigravityCli => "agy",
        }
    }

    pub fn install_cmd(self) -> &'static str {
        match self {
            Self::Codex => "npm i -g @openai/codex",
            Self::ClaudeCode => "npm i -g @anthropic-ai/claude-code",
            Self::AntigravityCli => "npm i -g @google/antigravity-cli",
        }
    }

    pub fn default_exec_cmd(self) -> &'static str {
        match self {
            Self::Codex => "codex exec --skip-git-repo-check -",
            Self::ClaudeCode => "claude -p",
            Self::AntigravityCli => "agy -p",
        }
    }

    pub fn default_login_cmd(self) -> &'static str {
        match self {
            Self::Codex => "codex login",
            Self::ClaudeCode => "claude auth login",
            Self::AntigravityCli => "agy login",
        }
    }

    pub fn default_logout_cmd(self) -> &'static str {
        match self {
            Self::Codex => "codex logout",
            Self::ClaudeCode => "claude auth logout",
            Self::AntigravityCli => "agy logout",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail")]
pub enum ConnectionState {
    Unknown,
    Checking,
    Connected { version: String },
    NeedsLogin { version: String },
    CliNotFound,
    Error(String),
}

impl ConnectionState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionAccount {
    pub vendor: SubscriptionVendor,
    pub title: String,
    pub plan_label: String,
    pub install_cmd: String,
    pub state: ConnectionState,
    pub exec_cmd: String,
    pub login_cmd: String,
    pub last_ping: Option<String>,
}

impl SubscriptionAccount {
    pub fn new(vendor: SubscriptionVendor) -> Self {
        Self {
            vendor,
            title: vendor.title().to_string(),
            plan_label: vendor.plan_label().to_string(),
            install_cmd: vendor.install_cmd().to_string(),
            state: ConnectionState::Unknown,
            exec_cmd: vendor.default_exec_cmd().to_string(),
            login_cmd: vendor.default_login_cmd().to_string(),
            last_ping: None,
        }
    }
}

pub fn enriched_path() -> String {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = user_home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".cargo").join("bin"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local.join("Programs").join("OpenAI").join("Codex").join("bin"));
        dirs.push(local.join("agy").join("bin"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        dirs.push(roaming.join("npm"));
    }
    let sep = if cfg!(target_os = "windows") { ";" } else { ":" };
    let existing = std::env::var("PATH").unwrap_or_default();
    let mut parts: Vec<String> = dirs
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| p.display().to_string())
        .collect();
    if !existing.is_empty() {
        parts.push(existing);
    }
    parts.join(sep)
}

pub async fn check_subscription_status(vendor: SubscriptionVendor) -> ConnectionState {
    let bin = vendor.binary_name();

    let output = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", bin, "--version"])
            .env("PATH", enriched_path());
        #[cfg(target_os = "windows")]
        c.creation_flags(0x08000000);
        c.output().await
    } else {
        Command::new(bin)
            .arg("--version")
            .env("PATH", enriched_path())
            .output()
            .await
    };

    match output {
        Ok(out) if out.status.success() => {
            let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let version = if raw.is_empty() {
                String::from_utf8_lossy(&out.stderr).trim().to_string()
            } else {
                raw
            };
            let version = version
                .lines()
                .next()
                .unwrap_or("kurulu")
                .trim()
                .to_string();

            if let Some(detail) = check_official_auth_status(vendor).await {
                ConnectionState::Connected { version: detail }
            } else if has_local_auth_session(vendor) {
                ConnectionState::Connected { version }
            } else {
                ConnectionState::NeedsLogin { version }
            }
        }
        Ok(_) => ConnectionState::CliNotFound,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ConnectionState::CliNotFound,
        Err(e) => ConnectionState::Error(e.to_string()),
    }
}

async fn check_official_auth_status(vendor: SubscriptionVendor) -> Option<String> {
    let cmd_str = match vendor {
        SubscriptionVendor::Codex => "codex login status",
        SubscriptionVendor::ClaudeCode => "claude auth status",
        SubscriptionVendor::AntigravityCli => return None,
    };

    let out = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd_str]).env("PATH", enriched_path());
        #[cfg(target_os = "windows")]
        c.creation_flags(0x08000000);
        c.output().await
    } else {
        let parts: Vec<&str> = cmd_str.split_whitespace().collect();
        Command::new(parts[0])
            .args(&parts[1..])
            .env("PATH", enriched_path())
            .output()
            .await
    }
    .ok()?;

    if !out.status.success() {
        return None;
    }

    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    match vendor {
        SubscriptionVendor::Codex => {
            let line = combined.lines().find(|l| !l.trim().is_empty())?.trim();
            if line.to_lowercase().contains("logged in") {
                Some(line.to_string())
            } else {
                None
            }
        }
        SubscriptionVendor::ClaudeCode => {
            let v: serde_json::Value = serde_json::from_str(combined.trim()).ok()?;
            if v.get("loggedIn").and_then(|b| b.as_bool()) == Some(true) {
                let plan = v
                    .get("subscriptionType")
                    .or_else(|| v.get("planTier"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("Pro");
                let email = v.get("email").and_then(|s| s.as_str()).unwrap_or("");
                if email.is_empty() {
                    Some(format!("Claude {plan}"))
                } else {
                    Some(format!("{plan} · {email}"))
                }
            } else {
                None
            }
        }
        SubscriptionVendor::AntigravityCli => None,
    }
}

pub fn launch_terminal_command(title: &str, cmd_text: &str) -> Result<(), String> {
    if cfg!(target_os = "windows") {
        std::process::Command::new("cmd")
            .args([
                "/C",
                "start",
                title,
                "powershell",
                "-NoExit",
                "-Command",
                cmd_text,
            ])
            .spawn()
            .map_err(|e| format!("Terminal başlatılamadı: {e}"))?;
        Ok(())
    } else {
        Err(format!(
            "Bu platformda komutu terminalden çalıştırın: {cmd_text}"
        ))
    }
}

pub async fn test_connection_ping(
    vendor: SubscriptionVendor,
    exec_cmd: &str,
) -> (bool, String) {
    let start = Instant::now();
    let prompt = "Sadece tek kelimeyle yanıt ver: OK";

    let spawn_res = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", exec_cmd])
            .env("PATH", enriched_path())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(target_os = "windows")]
        c.creation_flags(0x08000000);
        c.spawn()
    } else {
        let parts: Vec<&str> = exec_cmd.split_whitespace().collect();
        let Some((prog, args)) = parts.split_first() else {
            return (false, "Komut boş.".to_string());
        };
        Command::new(prog)
            .args(args)
            .env("PATH", enriched_path())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
    };

    let mut child = match spawn_res {
        Ok(c) => c,
        Err(e) => return (false, format!("{} başlatılamadı: {e}", vendor.binary_name())),
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        drop(stdin);
    }

    match tokio::time::timeout(std::time::Duration::from_secs(20), child.wait_with_output()).await {
        Ok(Ok(out)) if out.status.success() => {
            let ms = start.elapsed().as_millis();
            let text = String::from_utf8_lossy(&out.stdout);
            let preview = text.trim().lines().next().unwrap_or("OK");
            (true, format!("Bağlantı başarılı ({ms}ms) → {preview}"))
        }
        Ok(Ok(out)) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            (
                false,
                if err.is_empty() {
                    "Oturum doğrulanamadı (önce Bağla butonunu kullan).".to_string()
                } else {
                    format!("CLI hatası: {}", err.lines().next().unwrap_or(&err))
                },
            )
        }
        Ok(Err(e)) => (false, format!("Çalıştırma hatası: {e}")),
        Err(_) => (false, "Zaman aşımı (20sn).".to_string()),
    }
}

fn has_local_auth_session(vendor: SubscriptionVendor) -> bool {
    let Some(home) = user_home_dir() else {
        return false;
    };
    let candidates: &[&str] = match vendor {
        SubscriptionVendor::Codex => &[".codex/auth.json", ".codex/config.toml", ".codex"],
        SubscriptionVendor::ClaudeCode => &[".claude/.credentials.json", ".claude.json", ".claude"],
        SubscriptionVendor::AntigravityCli => &[
            ".gemini/antigravity",
            ".antigravity",
            ".gemini/oauth_creds.json",
        ],
    };

    candidates.iter().any(|rel| home.join(rel).exists())
}

pub fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}
