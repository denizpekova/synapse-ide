use crate::protocol::{CustomLlmProvider, EffortLevel, ProviderMode, RunConfig, StepKind};
use crate::subscriptions::{enriched_path, SubscriptionVendor};
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

pub async fn invoke_custom_api(
    provider: &CustomLlmProvider,
    model: &str,
    effort: EffortLevel,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
    let base = provider.base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("API URL boş.".to_string());
    }
    let endpoint = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP istemcisi hatası: {e}"))?;

    let mut req = client.post(&endpoint).json(&json!({
        "model": model,
        "messages": [
            { "role": "system", "content": format!("{system_prompt}\n(Reasoning effort: {})", effort.as_flag()) },
            { "role": "user", "content": user_prompt }
        ]
    }));

    if !provider.api_key.trim().is_empty() {
        req = req.bearer_auth(provider.api_key.trim());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("{} bağlantı hatası: {e}", provider.name))?;

    let status = resp.status();
    let body_text = resp
        .text()
        .await
        .map_err(|e| format!("Yanıt okuma hatası: {e}"))?;

    if !status.is_success() {
        let snippet: String = body_text.chars().take(240).collect();
        return Err(format!("{} HTTP {status}: {snippet}", provider.name));
    }

    let val: serde_json::Value = serde_json::from_str(&body_text)
        .map_err(|e| format!("JSON ayrıştırma hatası: {e}"))?;

    val.pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "API boş içerik döndürdü.".to_string())
}

pub async fn fetch_custom_provider_models(
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>, String> {
    let base = base_url
        .trim()
        .trim_end_matches('/')
        .trim_end_matches("/chat/completions")
        .trim_end_matches('/');
    if base.is_empty() {
        return Err("API Base URL boş.".to_string());
    }
    let endpoint = format!("{base}/models");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP istemcisi hatası: {e}"))?;

    let mut req = client.get(&endpoint);
    if !api_key.trim().is_empty() {
        req = req.bearer_auth(api_key.trim());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Modeller çekilemedi ({endpoint}): {e}"))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Yanıt okuma hatası: {e}"))?;

    if !status.is_success() {
        let snippet: String = body.chars().take(200).collect();
        return Err(format!("HTTP {status}: {snippet}"));
    }

    let val: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("JSON hatası: {e}"))?;

    let mut models = Vec::new();

    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                models.push(id.to_string());
            }
        }
    }

    if models.is_empty() {
        if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(name) = item
                    .get("id")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())
                {
                    models.push(name.to_string());
                }
            }
        }
    }

    models.sort();
    models.dedup();
    if models.is_empty() {
        return Err("Bu API ucundan model listesi dönmedi.".to_string());
    }
    Ok(models)
}

pub async fn test_custom_provider(provider: &CustomLlmProvider) -> (bool, String) {
    let model = provider
        .models
        .first()
        .map(String::as_str)
        .unwrap_or("default");
    let start = Instant::now();
    match invoke_custom_api(
        provider,
        model,
        EffortLevel::Low,
        "Kısa yanıt ver.",
        "Sadece OK yaz.",
    )
    .await
    {
        Ok(out) => {
            let ms = start.elapsed().as_millis();
            let preview = out.lines().next().unwrap_or("OK");
            (true, format!("Bağlantı başarılı ({ms}ms) → {preview}"))
        }
        Err(e) => (false, e),
    }
}

pub async fn invoke_direct(
    vendor: SubscriptionVendor,
    model: &str,
    user_prompt: &str,
    cfg: &RunConfig,
) -> Result<String, String> {
    let sys = "Kullanıcının mesajına doğrudan, net ve yardımcı şekilde yanıt ver. Kod yazman istenirse temiz ve çalışır kod üret.";
    match cfg.mode {
        ProviderMode::DemoSimulation => {
            tokio::time::sleep(Duration::from_millis(550)).await;
            let lower = user_prompt.to_lowercase();
            if lower.contains("selam") || lower.contains("merhaba") || lower.trim().len() <= 12 {
                Ok(format!(
                    "Selam! Şu an **{} ({model} · efor: {})** ile tek model modundasın. Ne üzerine çalışalım?",
                    vendor.title(),
                    cfg.effort.as_flag()
                ))
            } else {
                Ok(format!(
                    "**{} ({model} · efor: {})** tek model yanıtı (Demo):\n\n\
                    İsteğini aldım. Gerçek abonelik yanıtları için alt çubuktan **Resmi CLI** moduna geçebilirsin.",
                    vendor.title(),
                    cfg.effort.as_flag()
                ))
            }
        }
        ProviderMode::LiveCli => {
            let base_cmd = cfg
                .exec_cmds
                .get(&vendor)
                .map(String::as_str)
                .unwrap_or_else(|| vendor.default_exec_cmd());
            let final_cmd = build_cli_command(vendor, base_cmd, model, cfg.effort);
            run_official_cli(
                &final_cmd,
                sys,
                user_prompt,
                cfg.workspace_root.as_deref(),
            )
            .await
        }
    }
}

pub async fn invoke_step(
    vendor: SubscriptionVendor,
    model: &str,
    kind: StepKind,
    system_prompt: &str,
    user_prompt: &str,
    round: u32,
    cfg: &RunConfig,
) -> Result<String, String> {
    match cfg.mode {
        ProviderMode::DemoSimulation => {
            simulate_step(vendor, model, kind, round, user_prompt).await
        }
        ProviderMode::LiveCli => {
            let base_cmd = cfg
                .exec_cmds
                .get(&vendor)
                .map(String::as_str)
                .unwrap_or_else(|| vendor.default_exec_cmd());
            let final_cmd = build_cli_command(vendor, base_cmd, model, cfg.effort);
            run_official_cli(
                &final_cmd,
                system_prompt,
                user_prompt,
                cfg.workspace_root.as_deref(),
            )
            .await
        }
    }
}

fn build_cli_command(
    vendor: SubscriptionVendor,
    base_cmd: &str,
    model: &str,
    effort: EffortLevel,
) -> String {
    let trimmed = base_cmd.trim();
    let m = model.trim();
    let use_model = !m.is_empty()
        && !m.eq_ignore_ascii_case("default")
        && !trimmed.contains("--model")
        && !trimmed.contains(" -m ");

    let mut flags = Vec::new();
    if vendor == SubscriptionVendor::Codex && !trimmed.contains("--skip-git-repo-check") {
        flags.push("--skip-git-repo-check".to_string());
    }
    if use_model {
        flags.push(format!("--model {m}"));
    }
    if vendor == SubscriptionVendor::AntigravityCli && !trimmed.contains("--effort") {
        flags.push(format!("--effort {}", effort.as_flag()));
    }

    if flags.is_empty() {
        return trimmed.to_string();
    }
    let flag_str = flags.join(" ");

    match vendor {
        SubscriptionVendor::Codex => {
            if let Some(prefix) = trimmed.strip_suffix(" -") {
                format!("{prefix} {flag_str} -")
            } else {
                format!("{trimmed} {flag_str}")
            }
        }
        SubscriptionVendor::ClaudeCode | SubscriptionVendor::AntigravityCli => {
            if let Some(prefix) = trimmed.strip_suffix(" -p") {
                format!("{prefix} {flag_str} -p")
            } else if let Some(prefix) = trimmed.strip_suffix(" --print") {
                format!("{prefix} {flag_str} --print")
            } else {
                format!("{trimmed} {flag_str}")
            }
        }
    }
}

async fn run_official_cli(
    cmd_template: &str,
    system_prompt: &str,
    user_prompt: &str,
    workspace: Option<&Path>,
) -> Result<String, String> {
    let trimmed = cmd_template.trim();
    if trimmed.is_empty() {
        return Err("CLI komutu boş.".to_string());
    }

    let full_prompt = format!(
        "=== SYSTEM ROLE ===\n{system_prompt}\n\n=== TASK / CONTEXT ===\n{user_prompt}\n"
    );

    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", trimmed]).env("PATH", enriched_path());
        #[cfg(target_os = "windows")]
        c.creation_flags(0x08000000);
        c
    } else {
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let (program, args) = parts
            .split_first()
            .ok_or_else(|| "CLI komutu boş.".to_string())?;
        let mut c = Command::new(program);
        c.args(args).env("PATH", enriched_path());
        c
    };

    if let Some(ws) = workspace {
        cmd.current_dir(ws);
    }

    cmd.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("'{trimmed}' başlatılamadı (Abonelikler'den kur/bağla): {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(full_prompt.as_bytes())
            .await
            .map_err(|e| format!("stdin yazma hatası ({trimmed}): {e}"))?;
        drop(stdin);
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("CLI yürütme hatası ({trimmed}): {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "'{trimmed}' hata kodu ile çıktı ({:?}): {}",
            output.status.code(),
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        return Err(format!("'{trimmed}' boş yanıt döndürdü."));
    }
    Ok(stdout)
}

async fn simulate_step(
    vendor: SubscriptionVendor,
    model: &str,
    kind: StepKind,
    round: u32,
    user_prompt: &str,
) -> Result<String, String> {
    tokio::time::sleep(Duration::from_millis(700)).await;
    let vname = format!("{} ({model})", vendor.title());

    match kind {
        StepKind::Planner => {
            let lower = user_prompt.to_lowercase();
            let last_msg = user_prompt
                .rsplit("Kullanıcının Yeni Mesajı:")
                .next()
                .unwrap_or(user_prompt)
                .trim()
                .to_lowercase();
            if last_msg.len() <= 14
                && (last_msg.contains("selam")
                    || last_msg.contains("merhaba")
                    || last_msg.contains("naber")
                    || last_msg == "hi"
                    || last_msg == "hey")
            {
                return Ok(format!(
                    "Selam! ({vname}) Proje fikrini veya üzerinde çalışmak istediğin görevi anlat, önce birlikte planlayalım."
                ));
            }
            if round == 1 || lower.len() < 120 {
                Ok(format!(
                    "Harika, fikrini birlikte netleştirelim ({vname}). Henüz diğer ajanlara göndermedim — önce kapsamı oturtalım:\n\n\
                    1. **Hedef kullanıcı & temel problem** nedir?\n\
                    2. **Teknoloji yığını** tercihin var mı? (Örn: Rust + Web / Next.js / Postgres)\n\
                    3. **İlk sürüm (MVP)** içinde mutlaka olması gereken 2–3 ana özellik hangileri?\n\n\
                    Detayları yazdığında mimari planı çıkarayım; sen onaylayınca diğer ajanlara devredelim."
                ))
            } else {
                Ok(format!(
                    "## Mimari Plan ({vname})\n\
                    Verdiğin detaylara göre uygulama planını netleştirdim:\n\n\
                    1. Çekirdek alan modelleri ve servis katmanı `generated_module.rs` içinde izole edilecek.\n\
                    2. Tüm hatalar `Result<T, AppError>` ile yönetilecek, `unwrap()` kullanılmayacak.\n\
                    3. Kritik akışlar için birim testleri eklenecek.\n\n\
                    Planı beğendiysen aşağıdaki **\"Planı Onayla ve Konseye Devret\"** butonuna basabilir veya ek düzeltme yazabilirsin."
                ))
            }
        }
        StepKind::Implementer if round == 1 => Ok(format!(
            "Onaylanan plan alındı ({vname}). İlk uygulama üretildi:\n\
            TARGET_FILE: generated_module.rs\n\
            ```rust\n\
            // generated_module.rs (Tur 1 - {vname})\n\
            use std::collections::HashMap;\n\
            \n\
            #[derive(Debug, Clone)]\n\
            pub struct ProjectService {{\n\
                items: HashMap<String, String>,\n\
            }}\n\
            \n\
            impl ProjectService {{\n\
                pub fn new() -> Self {{\n\
                    Self {{ items: HashMap::new() }}\n\
                }}\n\
            \n\
                pub fn create(&mut self, id: String, title: String) {{\n\
                    self.items.insert(id, title);\n\
                }}\n\
            \n\
                pub fn get(&self, id: &str) -> &str {{\n\
                    self.items.get(id).unwrap()\n\
                }}\n\
            }}\n\
            ```\n\
            Denetleyiciye gönderildi."
        )),
        StepKind::Auditor if round == 1 => Ok(format!(
            "VERDICT: REVISE\n\
            Denetim bulguları ({vname} · Tur 1):\n\
            - [KRİTİK] `ProjectService::get` içinde `.unwrap()` kullanılmış; kayıt yoksa panic atar.\n\
            - [EKSİK] `Default` implementasyonu ve birim testleri eklenmemiş.\n\n\
            Uygulayıcıya revizyon için geri gönderiliyor."
        )),
        StepKind::Implementer => Ok(format!(
            "Denetim bulguları giderildi ({vname} · Tur {round}).\n\
            TARGET_FILE: generated_module.rs\n\
            ```rust\n\
            // generated_module.rs (Tur {round} - {vname}, Revize)\n\
            use std::collections::HashMap;\n\
            use std::fmt;\n\
            \n\
            #[derive(Debug, Clone, PartialEq, Eq)]\n\
            pub enum ServiceError {{\n\
                NotFound(String),\n\
            }}\n\
            \n\
            impl fmt::Display for ServiceError {{\n\
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {{\n\
                    match self {{\n\
                        Self::NotFound(id) => write!(f, \"kayıt bulunamadı: {{id}}\"),\n\
                    }}\n\
                }}\n\
            }}\n\
            \n\
            impl std::error::Error for ServiceError {{}}\n\
            \n\
            #[derive(Debug, Clone, Default)]\n\
            pub struct ProjectService {{\n\
                items: HashMap<String, String>,\n\
            }}\n\
            \n\
            impl ProjectService {{\n\
                pub fn new() -> Self {{ Self::default() }}\n\
                pub fn create(&mut self, id: impl Into<String>, title: impl Into<String>) {{\n\
                    self.items.insert(id.into(), title.into());\n\
                }}\n\
                pub fn get(&self, id: &str) -> Result<&str, ServiceError> {{\n\
                    self.items\n\
                        .get(id)\n\
                        .map(String::as_str)\n\
                        .ok_or_else(|| ServiceError::NotFound(id.to_string()))\n\
                }}\n\
            }}\n\
            \n\
            #[cfg(test)]\n\
            mod tests {{\n\
                use super::*;\n\
                #[test]\n\
                fn creates_and_handles_missing_record() {{\n\
                    let mut svc = ProjectService::new();\n\
                    svc.create(\"p1\", \"SaaS MVP\");\n\
                    assert_eq!(svc.get(\"p1\").unwrap(), \"SaaS MVP\");\n\
                    assert_eq!(svc.get(\"none\"), Err(ServiceError::NotFound(\"none\".into())));\n\
                }}\n\
            }}\n\
            ```\n\
            Tekrar denetime gönderildi."
        )),
        StepKind::Auditor => {
            let _ = user_prompt;
            Ok(format!(
                "VERDICT: APPROVED\n\
                Denetim özeti ({vname}):\n\
                - `unwrap()` kaldırıldı, `ServiceError` temiz şekilde uygulandı.\n\
                - `Default` ve birim testleri tam. Onaylandı."
            ))
        }
    }
}
