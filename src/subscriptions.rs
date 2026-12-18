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

pub fn resolve_cli_executable(program: &str) -> PathBuf {
    let p = PathBuf::from(program);
    if p.is_absolute() && p.is_file() {
        return p;
    }

    let path_str = enriched_path();
    let sep = if cfg!(target_os = "windows") { ';' } else { ':' };
    let exts: &[&str] = if cfg!(target_os = "windows") {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };

    for dir in path_str.split(sep).filter(|d| !d.is_empty()) {
        for ext in exts {
            let candidate = PathBuf::from(dir).join(format!("{program}{ext}"));
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    p
}

pub fn build_direct_command(program: &str, args: &[String]) -> Command {
    let exe = resolve_cli_executable(program);
    let is_batch = exe
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
        .unwrap_or(false);

    let mut cmd = if cfg!(target_os = "windows") && is_batch {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(&exe).args(args);
        c
    } else {
        let mut c = Command::new(&exe);
        c.args(args);
        c
    };

    cmd.env("PATH", enriched_path());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    cmd
}

pub async fn check_subscription_status(vendor: SubscriptionVendor) -> ConnectionState {
    let bin = vendor.binary_name();
    let args = vec!["--version".to_string()];
    let output = build_direct_command(bin, &args).output().await;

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
    let (prog, args): (&str, Vec<String>) = match vendor {
        SubscriptionVendor::Codex => (
            "codex",
            vec!["login".to_string(), "status".to_string()],
        ),
        SubscriptionVendor::ClaudeCode => (
            "claude",
            vec!["auth".to_string(), "status".to_string()],
        ),
        SubscriptionVendor::AntigravityCli => return None,
    };

    let out = build_direct_command(prog, &args).output().await.ok()?;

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

    let parts: Vec<String> = exec_cmd
        .split_whitespace()
        .map(ToString::to_string)
        .collect();
    let Some((prog, args)) = parts.split_first() else {
        return (false, "Komut boş.".to_string());
    };
    let mut cmd = build_direct_command(prog, args);
    cmd.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let spawn_res = cmd.spawn();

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
