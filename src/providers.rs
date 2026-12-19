use crate::protocol::{
    AgentMessage, CustomLlmProvider, EffortLevel, MessageKind, OrchestratorEvent, PermissionMode,
    ProviderMode, RunConfig, StepKind,
};
use crate::subscriptions::{build_direct_command, SubscriptionVendor};
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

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

fn safe_workspace_path(ws: &Path, rel: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = rel.trim().trim_start_matches(['/', '\\']);
    if trimmed.is_empty() {
        return Ok(ws.to_path_buf());
    }
    let rel_p = std::path::Path::new(trimmed);
    for comp in rel_p.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)
        ) {
            return Err("Çalışma alanı dışına erişim engellendi.".to_string());
        }
    }
    Ok(ws.join(rel_p))
}

fn exec_local_tool(
    ws: &Path,
    name: &str,
    args: &serde_json::Value,
    can_write: bool,
) -> (String, String) {
    match name {
        "list_files" => {
            let sub = args.get("dir").and_then(|v| v.as_str()).unwrap_or("");
            let target = match safe_workspace_path(ws, sub) {
                Ok(p) => p,
                Err(e) => return (format!("list_files hata: {e}"), e),
            };
            let mut items = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&target) {
                for entry in rd.flatten().take(120) {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if fname.starts_with('.') || matches!(fname.as_str(), "node_modules" | "target") {
                        continue;
                    }
                    let is_dir = entry.path().is_dir();
                    items.push(if is_dir { format!("{fname}/") } else { fname });
                }
            }
            items.sort();
            let label = if sub.is_empty() {
                "list_files: .".to_string()
            } else {
                format!("list_files: {sub}")
            };
            (label, items.join("\n"))
        }
        "read_file" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let target = match safe_workspace_path(ws, rel) {
                Ok(p) => p,
                Err(e) => return (format!("read_file hata: {e}"), e),
            };
            match std::fs::read_to_string(&target) {
                Ok(raw) => {
                    let body = if raw.chars().count() > 24_000 {
                        let mut cut: String = raw.chars().take(24_000).collect();
                        cut.push_str("\n... [kısaltıldı]");
                        cut
                    } else {
                        raw
                    };
                    (format!("read_file: {rel}"), body)
                }
                Err(e) => (
                    format!("read_file hata ({rel}): {e}"),
                    format!("Dosya okunamadı ({rel}): {e}"),
                ),
            }
        }
        "write_file" => {
            if !can_write {
                let msg = "Quest (salt okunur) modunda dosya yazma kapalı.".to_string();
                return (format!("write_file reddedildi: {msg}"), msg);
            }
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let target = match safe_workspace_path(ws, rel) {
                Ok(p) => p,
                Err(e) => return (format!("write_file hata: {e}"), e),
            };
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&target, content) {
                Ok(()) => (
                    format!("write_file: {rel}"),
                    format!("Kaydedildi: {rel} ({} byte)", content.len()),
                ),
                Err(e) => (
                    format!("write_file hata ({rel}): {e}"),
                    format!("Dosya yazılamadı ({rel}): {e}"),
                ),
            }
        }
        "run_command" => {
            if !can_write {
                let msg = "Quest (salt okunur) modunda komut çalıştırma kapalı.".to_string();
                return (format!("run_command reddedildi: {msg}"), msg);
            }
            let cmd_str = args.get("command").and_then(|v| v.as_str()).unwrap_or("").trim();
            if cmd_str.is_empty() {
                return (
                    "run_command hata: boş komut".to_string(),
                    "Komut boş olamaz.".to_string(),
                );
            }
            let mut proc = if cfg!(windows) {
                let mut c = std::process::Command::new("powershell");
                c.args(["-NoProfile", "-Command", cmd_str]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x0800_0000);
                }
                c
            } else {
                let mut c = std::process::Command::new("sh");
                c.args(["-c", cmd_str]);
                c
            };
            proc.current_dir(ws);
            match proc.output() {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let combined = if stderr.trim().is_empty() {
                        stdout.to_string()
                    } else if stdout.trim().is_empty() {
                        stderr.to_string()
                    } else {
                        format!("{stdout}\n[stderr]\n{stderr}")
                    };
                    let trimmed: String = if combined.chars().count() > 12_000 {
                        let mut cut: String = combined.chars().take(12_000).collect();
                        cut.push_str("\n... [kısaltıldı]");
                        cut
                    } else {
                        combined
                    };
                    let short_cmd: String = cmd_str.chars().take(60).collect();
                    if out.status.success() {
                        (
                            format!("run_command: {short_cmd}"),
                            if trimmed.trim().is_empty() {
                                "(çıktı yok, başarılı)".to_string()
                            } else {
                                trimmed
                            },
                        )
                    } else {
                        let code = out.status.code().unwrap_or(-1);
                        (
                            format!("run_command failed (exit code {code}): {short_cmd}"),
                            format!("Exit code {code}:\n{trimmed}"),
                        )
                    }
                }
                Err(e) => (
                    format!("run_command hata: {e}"),
                    format!("Komut çalıştırılamadı: {e}"),
                ),
            }
        }
        other => (
            format!("Bilinmeyen araç: {other}"),
            format!("Bilinmeyen araç: {other}"),
        ),
    }
}

pub async fn invoke_custom_api_with_tools(
    provider: &CustomLlmProvider,
    model: &str,
    effort: EffortLevel,
    system_prompt: &str,
    user_prompt: &str,
    history: &[AgentMessage],
    workspace: Option<&Path>,
    permission_mode: PermissionMode,
    tx: &mpsc::UnboundedSender<OrchestratorEvent>,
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
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP istemcisi hatası: {e}"))?;

    let can_write = permission_mode != PermissionMode::Quest;
    let mut tools = vec![
        json!({
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "İnternette arama yapar ve özet sonuçları döndürür.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Arama sorgusu (ör. qbox ox_lib zones docs)." }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "fetch_url",
                "description": "Verilen HTTP/HTTPS adresinin içeriğini (dokümantasyon, API yanıtı vb.) okur.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Okunacak URL (http:// veya https://)." }
                    },
                    "required": ["url"]
                }
            }
        }),
    ];
    if workspace.is_some() {
        tools.push(json!({
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "Çalışma alanındaki dosya ve klasörleri listeler.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "dir": { "type": "string", "description": "Alt klasör yolu (kök için boş bırak)." }
                    }
                }
            }
        }));
        tools.push(json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Çalışma alanındaki bir dosyanın içeriğini okur.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Okunacak dosyanın göreceli yolu (ör. AI_KURALLAR.md)." }
                    },
                    "required": ["path"]
                }
            }
        }));
        if can_write {
            tools.push(json!({
                "type": "function",
                "function": {
                    "name": "write_file",
                    "description": "Çalışma alanında dosya oluşturur veya günceller.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string", "description": "Yazılacak dosyanın göreceli yolu." },
                            "content": { "type": "string", "description": "Dosyanın tam içeriği." }
                        },
                        "required": ["path", "content"]
                    }
                }
            }));
            tools.push(json!({
                "type": "function",
                "function": {
                    "name": "run_command",
                    "description": "Çalışma alanında PowerShell / Python / shell komutu çalıştırır (ör. python scripti çalıştırma, arama, test).",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "command": { "type": "string", "description": "Çalıştırılacak komut (ör. python -c \"...\" veya dir)." }
                        },
                        "required": ["command"]
                    }
                }
            }));
        }
    }

    // Automatically load project rules file (AI_KURALLAR.md / CLAUDE.md / AGENTS.md) into system prompt
    let mut rules_block = String::new();
    if let Some(ws) = workspace {
        for rule_name in ["AI_KURALLAR.md", "CLAUDE.md", "AGENTS.md"] {
            let p = ws.join(rule_name);
            if p.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    let trimmed: String = if raw.chars().count() > 10_000 {
                        let mut c: String = raw.chars().take(10_000).collect();
                        c.push_str("\n... [kısaltıldı]");
                        c
                    } else {
                        raw
                    };
                    rules_block.push_str(&format!(
                        "\n\n[PROJE KURALLARI — {rule_name} (HER KODDA VE CEVAPTA ZORUNLU)]\n{trimmed}\n[/PROJE KURALLARI]"
                    ));
                    break;
                }
            }
        }
    }

    let tool_summary = if workspace.is_some() {
        if can_write {
            "web_search, fetch_url, list_files, read_file, write_file, run_command"
        } else {
            "web_search, fetch_url, list_files, read_file"
        }
    } else {
        "web_search, fetch_url (Not: kullanıcı henüz klasör seçmemiş, dosya işlemi gerekirse sol alttan Select folder ile klasör seçmesini söyle)"
    };

    let sys_msg = format!(
        "Sen bir kodlama ajanısın. Kullanılabilir araçlar: {tool_summary}.\n\
        ZORUNLU ARAÇ KURALI:\n\
        - Asla 'Bekleyin, okuyorum/yapacağım' yazıp durma!\n\
        - Bir dosyayı okuman, yazman, listelemen, komut çalıştırman veya web'de araman gerekiyorsa HİÇ AÇIKLAMA YAZMADAN doğrudan araç çağrısı yap.\n\
        - Araç çağırmak için native tool_calls kullan veya tek satır JSON döndür: {{\"name\": \"read_file\", \"arguments\": {{\"path\": \"dosya_yolu\"}}}}\n\
        - Sadece tüm araç işleri bittikten sonra kullanıcıya temiz Markdown yanıt ver.\n\
        {system_prompt}{rules_block}\n(Reasoning effort: {})",
        effort.as_flag()
    );

    let mut messages = vec![json!({ "role": "system", "content": sys_msg })];
    let hist_slice = if history
        .last()
        .is_some_and(|m| m.kind == MessageKind::Goal && m.content == user_prompt)
    {
        &history[..history.len() - 1]
    } else {
        history
    };
    for m in hist_slice.iter().rev().take(6).rev() {
        let role = if m.kind == MessageKind::Goal {
            "user"
        } else {
            "assistant"
        };
        let content: String = if m.content.chars().count() > 2_000 {
            let mut c: String = m.content.chars().take(2_000).collect();
            c.push_str("…");
            c
        } else {
            m.content.clone()
        };
        messages.push(json!({ "role": role, "content": content }));
    }
    messages.push(json!({ "role": "user", "content": user_prompt }));

    let mut nudged_for_tool = false;
    let mut called_any_tool = false;
    let mut last_tool_sig = String::new();
    let mut repeat_count: u32 = 0;
    let mut completed_acts: Vec<String> = Vec::new();
    loop {
        let payload = json!({
            "model": model,
            "messages": messages,
            "tools": tools,
            "tool_choice": "auto",
            "stream": true,
            "temperature": 0.2,
            "options": {
                "num_ctx": 8192,
                "temperature": 0.2,
                "repeat_penalty": 1.1
            }
        });
        let send_once = || {
            let mut r = client.post(&endpoint).json(&payload);
            if !provider.api_key.trim().is_empty() {
                r = r.bearer_auth(provider.api_key.trim());
            }
            r.send()
        };
        let mut resp = match send_once().await {
            Ok(r) => r,
            Err(first_err)
                if endpoint.contains("localhost:11434") || endpoint.contains("127.0.0.1:11434") =>
            {
                let _ = tx.send(OrchestratorEvent::StreamActivity(
                    "Ollama başlatılıyor…".to_string(),
                ));
                try_autostart_ollama();
                tokio::time::sleep(Duration::from_millis(1800)).await;
                send_once()
                    .await
                    .map_err(|_| format!("{} bağlantı hatası: {first_err}", provider.name))?
            }
            Err(e) => return Err(format!("{} bağlantı hatası: {e}", provider.name)),
        };
        let status = resp.status();
        if !status.is_success() {
            let body_text = resp.text().await.unwrap_or_default();
            if status.as_u16() == 400 && body_text.to_lowercase().contains("tool") {
                return invoke_custom_api(provider, model, effort, system_prompt, user_prompt).await;
            }
            let snippet: String = body_text.chars().take(240).collect();
            return Err(format!("{} HTTP {status}: {snippet}", provider.name));
        }

        // Stream SSE chunks live so user sees thinking, tool calls, and tokens word-by-word
        let mut sse_buf = String::new();
        let mut content_acc = String::new();
        let mut reasoning_acc = String::new();
        let mut last_reason_emit = Instant::now();
        // (id, name, arguments_json)
        let mut tool_calls: Vec<(String, String, String)> = Vec::new();

        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Akış okuma hatası: {e}"))?
        {
            sse_buf.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(nl) = sse_buf.find('\n') {
                let raw_line = sse_buf[..nl].trim().to_string();
                sse_buf.drain(..=nl);
                let Some(data) = raw_line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                let Ok(ev) = serde_json::from_str::<serde_json::Value>(data) else {
                    continue;
                };
                let Some(delta) = ev.pointer("/choices/0/delta") else {
                    continue;
                };

                // Reasoning / thinking tokens (DeepSeek-R1, Qwen3, etc.)
                if let Some(rc) = delta
                    .get("reasoning_content")
                    .or_else(|| delta.get("reasoning"))
                    .and_then(|v| v.as_str())
                {
                    if !rc.is_empty() {
                        reasoning_acc.push_str(rc);
                        if last_reason_emit.elapsed() >= Duration::from_millis(220) {
                            let tail: String = reasoning_acc
                                .replace('\n', " ")
                                .chars()
                                .rev()
                                .take(90)
                                .collect::<String>()
                                .chars()
                                .rev()
                                .collect();
                            let _ = tx.send(OrchestratorEvent::StreamActivity(format!(
                                "Düşünüyor: …{}",
                                tail.trim()
                            )));
                            last_reason_emit = Instant::now();
                        }
                    }
                }

                // Content tokens streamed live!
                if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                    if !c.is_empty() {
                        content_acc.push_str(c);
                        // Don't flash raw inline JSON tool calls (plain or ```json fenced) to chat
                        let trimmed = content_acc.trim_start();
                        let looks_like_json_tool = trimmed.starts_with('{')
                            || trimmed.starts_with("<tool_call>")
                            || trimmed.starts_with("```json")
                            || trimmed.starts_with("```tool")
                            || trimmed.starts_with("```") && trimmed.len() < 12
                            || trimmed.contains("\"name\": \"read_file\"")
                            || trimmed.contains("\"name\": \"write_file\"")
                            || trimmed.contains("\"name\": \"edit_file\"")
                            || trimmed.contains("\"name\": \"list_files\"")
                            || trimmed.contains("\"name\": \"run_command\"")
                            || trimmed.contains("\"name\": \"web_search\"")
                            || trimmed.contains("\"name\": \"fetch_url\"");
                        if looks_like_json_tool {
                            let _ = tx.send(OrchestratorEvent::StreamResetText);
                        } else {
                            let _ = tx.send(OrchestratorEvent::StreamChunk(c.to_string()));
                        }
                    }
                }

                // Tool calls accumulated across SSE chunks
                if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                    for tc in tcs {
                        let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        while tool_calls.len() <= idx {
                            tool_calls.push((
                                format!("call_{}", tool_calls.len()),
                                String::new(),
                                String::new(),
                            ));
                        }
                        if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                            if !id.is_empty() {
                                tool_calls[idx].0 = id.to_string();
                            }
                        }
                        if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                            tool_calls[idx].1.push_str(name);
                        }
                        if let Some(args) =
                            tc.pointer("/function/arguments").and_then(|v| v.as_str())
                        {
                            tool_calls[idx].2.push_str(args);
                        }
                    }
                }
            }
        }

        if !tool_calls.is_empty() {
            called_any_tool = true;
            let tc_json: Vec<serde_json::Value> = tool_calls
                .iter()
                .map(|(id, name, args)| {
                    json!({
                        "id": id,
                        "type": "function",
                        "function": { "name": name, "arguments": args }
                    })
                })
                .collect();
            messages.push(json!({
                "role": "assistant",
                "content": content_acc,
                "tool_calls": tc_json
            }));
            let mut sig = String::new();
            for (call_id, fn_name, args_str) in tool_calls {
                sig.push_str(&fn_name);
                sig.push(':');
                sig.push_str(&args_str);
                sig.push('|');
                let args_val = serde_json::from_str::<serde_json::Value>(&args_str)
                    .unwrap_or_else(|_| json!({}));
                let (act_line, tool_out) = match fn_name.as_str() {
                    "web_search" => exec_web_search(&client, &args_val).await,
                    "fetch_url" => exec_fetch_url(&client, &args_val).await,
                    _ => match workspace {
                        Some(ws) => exec_local_tool(ws, &fn_name, &args_val, can_write),
                        None => (
                            format!("{fn_name} hata: klasör seçilmedi"),
                            "Henüz çalışma klasörü seçilmedi (Select folder).".to_string(),
                        ),
                    },
                };
                completed_acts.push(act_line.clone());
                let _ = tx.send(OrchestratorEvent::StreamActivity(act_line));
                let tool_payload = if fn_name == "read_file" {
                    format!(
                        "{tool_out}\n\n[SİSTEM NOTU: Dosya okundu. Dosyayı özetleme — kullanıcının istediği asıl işlemi (ör. write_file ile dosya oluşturma/düzenleme) şimdi yap.]"
                    )
                } else {
                    tool_out
                };
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "content": tool_payload
                }));
            }
            if sig == last_tool_sig {
                repeat_count += 1;
                if repeat_count >= 2 {
                    return Ok(format!(
                        "İşlemler tamamlandı:\n{}",
                        completed_acts
                            .iter()
                            .map(|a| format!("- `{a}`"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ));
                }
                messages.push(json!({
                    "role": "user",
                    "content": "Bu araç çağrısı zaten tamamlandı. Aynı aracı tekrar çağırma; başka bir dosya gerekiyorsa ona geç, bittiyse kullanıcıya kısa özet ver."
                }));
            } else {
                last_tool_sig = sig;
                repeat_count = 0;
            }
            continue;
        }

        let content = content_acc.trim().to_string();
        if !content.is_empty() {
            let inline_calls = extract_inline_tool_calls(&content);
            if !inline_calls.is_empty() {
                let _ = tx.send(OrchestratorEvent::StreamResetText);
                called_any_tool = true;
                let mut combined_out = String::new();
                let mut sig = String::new();
                for (fn_name, args_val) in inline_calls {
                    sig.push_str(&fn_name);
                    sig.push(':');
                    sig.push_str(&args_val.to_string());
                    sig.push('|');
                    let (act_line, tool_out) = match fn_name.as_str() {
                        "web_search" => exec_web_search(&client, &args_val).await,
                        "fetch_url" => exec_fetch_url(&client, &args_val).await,
                        _ => match workspace {
                            Some(ws) => exec_local_tool(ws, &fn_name, &args_val, can_write),
                            None => (
                                format!("{fn_name} hata: klasör seçilmedi"),
                                "Henüz çalışma klasörü seçilmedi (Select folder).".to_string(),
                            ),
                        },
                    };
                    completed_acts.push(act_line.clone());
                    let _ = tx.send(OrchestratorEvent::StreamActivity(act_line));
                    combined_out.push_str(&format!("[Araç Sonucu — {fn_name}]\n{tool_out}\n\n"));
                }
                if sig == last_tool_sig {
                    repeat_count += 1;
                    if repeat_count >= 2 {
                        return Ok(format!(
                            "İşlemler tamamlandı:\n{}",
                            completed_acts
                                .iter()
                                .map(|a| format!("- `{a}`"))
                                .collect::<Vec<_>>()
                                .join("\n")
                        ));
                    }
                    messages.push(json!({ "role": "assistant", "content": content }));
                    messages.push(json!({
                        "role": "user",
                        "content": format!("{combined_out}Bu araç çağrısı zaten tamamlandı. Aynı aracı tekrar çağırma; iş bittiyse kullanıcıya kısa özet ver.")
                    }));
                } else {
                    last_tool_sig = sig;
                    repeat_count = 0;
                    messages.push(json!({ "role": "assistant", "content": content }));
                    messages.push(json!({
                        "role": "user",
                        "content": format!("{combined_out}Devam et: başka dosya okuman/yazman gerekiyorsa hemen sıradaki aracı çağır; iş bittiyse kullanıcıya net Markdown yanıt ver.")
                    }));
                }
                continue;
            }

            // If a local model narrated "Bekleyin, okuyorum..." instead of calling a tool, nudge it once!
            let low = content.to_lowercase();
            let narrated_action = low.contains("okuyorum")
                || low.contains("bekleyin")
                || low.contains("inceleyeceğim")
                || low.contains("gerçekleştireceğim")
                || low.contains("oluşturacağım")
                || low.contains("i will read")
                || low.contains("let me read");
            if !called_any_tool && !nudged_for_tool && narrated_action {
                nudged_for_tool = true;
                let _ = tx.send(OrchestratorEvent::StreamClear);
                let _ = tx.send(OrchestratorEvent::StreamStart {
                    from_label: provider.name.clone(),
                    from_vendor: None,
                    model: Some(model.to_string()),
                });
                let _ = tx.send(OrchestratorEvent::StreamActivity(
                    "Araç çağrısı isteniyor…".to_string(),
                ));
                messages.push(json!({ "role": "assistant", "content": content }));
                messages.push(json!({
                    "role": "user",
                    "content": "Hiçbir araç çağırmadın, sadece yapacağını yazdın. Açıklama yazma — ŞİMDİ doğrudan ilk aracı çağır. Örnek format: {\"name\": \"read_file\", \"arguments\": {\"path\": \"AI_KURALLAR.md\"}}"
                }));
                continue;
            }

            return Ok(content);
        }
        return Err("API boş içerik döndürdü.".to_string());
    }
}

fn try_autostart_ollama() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let cli = std::path::PathBuf::from(local).join("Programs\\Ollama\\ollama.exe");
            if cli.is_file() {
                let _ = std::process::Command::new(cli)
                    .arg("serve")
                    .creation_flags(0x0800_0000)
                    .spawn();
                return;
            }
        }
        let _ = std::process::Command::new("ollama")
            .arg("serve")
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("ollama").arg("serve").spawn();
    }
}

fn sanitize_json_string_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 32);
    let mut in_str = false;
    let mut escape = false;
    for ch in s.chars() {
        if in_str {
            if escape {
                out.push(ch);
                escape = false;
            } else if ch == '\\' {
                out.push(ch);
                escape = true;
            } else if ch == '"' {
                out.push(ch);
                in_str = false;
            } else if ch == '\n' {
                out.push_str("\\n");
            } else if ch == '\r' {
                out.push_str("\\r");
            } else if ch == '\t' {
                out.push_str("\\t");
            } else {
                out.push(ch);
            }
        } else {
            if ch == '"' {
                in_str = true;
            }
            out.push(ch);
        }
    }
    out
}

fn extract_inline_tool_calls(content: &str) -> Vec<(String, serde_json::Value)> {
    let parse_one = |s: &str| -> Option<(String, serde_json::Value)> {
        let trimmed = s.trim();
        let val: serde_json::Value = serde_json::from_str(trimmed)
            .or_else(|_| serde_json::from_str(&sanitize_json_string_controls(trimmed)))
            .ok()?;
        let name = val.get("name").and_then(|v| v.as_str())?;
        if !matches!(
            name,
            "list_files" | "read_file" | "write_file" | "run_command" | "web_search" | "fetch_url"
        ) {
            return None;
        }
        let args = match val.get("arguments") {
            Some(serde_json::Value::String(s)) => {
                serde_json::from_str::<serde_json::Value>(s).unwrap_or_else(|_| json!({}))
            }
            Some(v) => v.clone(),
            None => json!({}),
        };
        Some((name.to_string(), args))
    };

    let cleaned = content
        .trim()
        .trim_start_matches("<tool_call>")
        .trim_end_matches("</tool_call>")
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    if let Some(single) = parse_one(cleaned) {
        return vec![single];
    }

    // Parse multiple JSON tool calls emitted one per line (or stacked)
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start_idx: Option<usize> = None;
    let mut in_str = false;
    let mut escape = false;
    for (i, ch) in cleaned.char_indices() {
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => {
                if depth == 0 {
                    start_idx = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(st) = start_idx.take() {
                        if let Some(call) = parse_one(&cleaned[st..=i]) {
                            out.push(call);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(16_000));
    let mut in_tag = false;
    let mut prev_space = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            c if !in_tag => {
                if c.is_whitespace() {
                    if !prev_space {
                        out.push(' ');
                        prev_space = true;
                    }
                } else {
                    out.push(c);
                    prev_space = false;
                }
            }
            _ => {}
        }
        if out.len() >= 12_000 {
            break;
        }
    }
    out.trim().to_string()
}

async fn exec_web_search(
    client: &reqwest::Client,
    args: &serde_json::Value,
) -> (String, String) {
    let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
    if query.is_empty() {
        return (
            "web_search hata: boş sorgu".to_string(),
            "Arama sorgusu boş olamaz.".to_string(),
        );
    }
    let resp = client
        .get("https://html.duckduckgo.com/html/")
        .query(&[("q", query)])
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .send()
        .await;
    match resp {
        Ok(r) if r.status().is_success() => match r.text().await {
            Ok(html) => {
                let text = strip_html_tags(&html);
                let cut: String = text.chars().take(6_000).collect();
                (format!("web_search: {query}"), cut)
            }
            Err(e) => (
                format!("web_search hata: {e}"),
                format!("Arama yanıtı okunamadı: {e}"),
            ),
        },
        Ok(r) => (
            format!("web_search failed (HTTP {})", r.status()),
            format!("Arama HTTP {} döndürdü.", r.status()),
        ),
        Err(e) => (
            format!("web_search failed: {e}"),
            format!("İnternet araması başarısız: {e}"),
        ),
    }
}

async fn exec_fetch_url(
    client: &reqwest::Client,
    args: &serde_json::Value,
) -> (String, String) {
    let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return (
            "fetch_url hata: geçersiz URL".to_string(),
            "URL http:// veya https:// ile başlamalı.".to_string(),
        );
    }
    match client
        .get(url)
        .header("User-Agent", "Synapse-IDE/0.5")
        .send()
        .await
    {
        Ok(r) => {
            let status = r.status();
            match r.text().await {
                Ok(body) => {
                    let clean = if body.trim_start().starts_with('<') {
                        strip_html_tags(&body)
                    } else {
                        body
                    };
                    let cut: String = clean.chars().take(12_000).collect();
                    if status.is_success() {
                        (format!("fetch_url: {url}"), cut)
                    } else {
                        (
                            format!("fetch_url failed (HTTP {status}): {url}"),
                            format!("HTTP {status}:\n{cut}"),
                        )
                    }
                }
                Err(e) => (
                    format!("fetch_url failed: {e}"),
                    format!("Sayfa okunamadı: {e}"),
                ),
            }
        }
        Err(e) => (
            format!("fetch_url failed: {e}"),
            format!("URL'ye bağlanılamadı: {e}"),
        ),
    }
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
    system_prompt: &str,
    user_prompt: &str,
    cfg: &RunConfig,
    stream_tx: &mpsc::UnboundedSender<OrchestratorEvent>,
) -> Result<String, String> {
    let sys = system_prompt;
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
            let (program, args) =
                build_cli_args(vendor, base_cmd, model, cfg.effort, cfg.permission_mode);
            run_official_cli_streaming(
                vendor,
                &program,
                &args,
                sys,
                user_prompt,
                cfg.workspace_root.as_deref(),
                stream_tx,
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
    stream_tx: &mpsc::UnboundedSender<OrchestratorEvent>,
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
            let (program, args) =
                build_cli_args(vendor, base_cmd, model, cfg.effort, cfg.permission_mode);
            run_official_cli_streaming(
                vendor,
                &program,
                &args,
                system_prompt,
                user_prompt,
                cfg.workspace_root.as_deref(),
                stream_tx,
            )
            .await
        }
    }
}

fn build_cli_args(
    vendor: SubscriptionVendor,
    base_cmd: &str,
    model: &str,
    effort: EffortLevel,
    permission_mode: PermissionMode,
) -> (String, Vec<String>) {
    let tokens: Vec<String> = base_cmd
        .split_whitespace()
        .map(ToString::to_string)
        .collect();
    let Some((prog, rest)) = tokens.split_first() else {
        return (vendor.binary_name().to_string(), Vec::new());
    };
    let mut args: Vec<String> = rest.to_vec();
    let has_flag = |list: &[String], f: &str| {
        list.iter()
            .any(|a| a == f || a.starts_with(&format!("{f}=")))
    };

    let trailing_token = match vendor {
        SubscriptionVendor::Codex => {
            if args.last().map(String::as_str) == Some("-") {
                args.pop()
            } else {
                None
            }
        }
        SubscriptionVendor::ClaudeCode | SubscriptionVendor::AntigravityCli => {
            if matches!(args.last().map(String::as_str), Some("-p" | "--print")) {
                args.pop()
            } else {
                None
            }
        }
    };

    let m = model.trim();
    if !m.is_empty()
        && !m.eq_ignore_ascii_case("default")
        && !has_flag(&args, "--model")
        && !has_flag(&args, "-m")
    {
        args.push("--model".to_string());
        args.push(m.to_string());
    }

    match vendor {
        SubscriptionVendor::Codex => {
            if !has_flag(&args, "--skip-git-repo-check") {
                args.push("--skip-git-repo-check".to_string());
            }
            if !has_flag(&args, "--sandbox")
                && !has_flag(&args, "-s")
                && !has_flag(&args, "--full-auto")
                && !has_flag(&args, "--dangerously-bypass-approvals-and-sandbox")
            {
                match permission_mode {
                    PermissionMode::FullAccess => {
                        args.push("--dangerously-bypass-approvals-and-sandbox".to_string());
                    }
                    PermissionMode::WorkspaceWrite => {
                        args.push("--sandbox".to_string());
                        args.push("workspace-write".to_string());
                    }
                    PermissionMode::Quest => {
                        args.push("--sandbox".to_string());
                        args.push("read-only".to_string());
                    }
                }
            }
            if !args.iter().any(|a| a.contains("model_reasoning_effort")) {
                args.push("-c".to_string());
                args.push(format!("model_reasoning_effort={}", effort.as_flag()));
            }
            if !has_flag(&args, "--json") && !has_flag(&args, "-j") {
                args.push("--json".to_string());
            }
        }
        SubscriptionVendor::ClaudeCode => {
            if !has_flag(&args, "--permission-mode")
                && !has_flag(&args, "--dangerously-skip-permissions")
            {
                match permission_mode {
                    PermissionMode::FullAccess => {
                        args.push("--dangerously-skip-permissions".to_string());
                    }
                    PermissionMode::WorkspaceWrite => {
                        args.push("--permission-mode".to_string());
                        args.push("acceptEdits".to_string());
                    }
                    PermissionMode::Quest => {
                        args.push("--permission-mode".to_string());
                        args.push("default".to_string());
                    }
                }
            }
            if !has_flag(&args, "--effort") {
                args.push("--effort".to_string());
                args.push(effort.as_flag().to_string());
            }
            if !has_flag(&args, "--output-format") {
                args.push("--output-format".to_string());
                args.push("stream-json".to_string());
            }
            if !has_flag(&args, "--verbose") {
                args.push("--verbose".to_string());
            }
            if !has_flag(&args, "--include-partial-messages") {
                args.push("--include-partial-messages".to_string());
            }
        }
        SubscriptionVendor::AntigravityCli => {
            if permission_mode == PermissionMode::FullAccess
                && !has_flag(&args, "--dangerously-skip-permissions")
            {
                args.push("--dangerously-skip-permissions".to_string());
            }
            let model_has_effort = m.ends_with("-low")
                || m.ends_with("-medium")
                || m.ends_with("-high")
                || m.ends_with("-xhigh");
            if !model_has_effort && !has_flag(&args, "--effort") {
                args.push("--effort".to_string());
                args.push(effort.as_flag().to_string());
            }
            if !has_flag(&args, "--output-format") {
                args.push("--output-format".to_string());
                args.push("stream-json".to_string());
            }
        }
    }

    if let Some(tail) = trailing_token {
        args.push(tail);
    }

    (prog.clone(), args)
}

async fn run_official_cli_streaming(
    vendor: SubscriptionVendor,
    program: &str,
    args: &[String],
    system_prompt: &str,
    user_prompt: &str,
    workspace: Option<&Path>,
    stream_tx: &mpsc::UnboundedSender<OrchestratorEvent>,
) -> Result<String, String> {
    let full_prompt = format!(
        "=== SYSTEM ROLE ===\n{system_prompt}\n\n=== TASK / CONTEXT ===\n{user_prompt}\n"
    );

    let mut effective_args: Vec<String> = args.to_vec();
    let use_stdin = if vendor == SubscriptionVendor::AntigravityCli {
        if let Some(pos) = effective_args
            .iter()
            .position(|a| a == "-p" || a == "--print")
        {
            effective_args[pos] = format!("-p={full_prompt}");
        } else {
            effective_args.push(format!("-p={full_prompt}"));
        }
        false
    } else {
        true
    };

    let display_cmd = format!("{program} {}", args.join(" "));
    let mut cmd = build_direct_command(program, &effective_args);
    if let Some(ws) = workspace {
        cmd.current_dir(ws);
    }
    cmd.stdin(if use_stdin {
        std::process::Stdio::piped()
    } else {
        std::process::Stdio::null()
    })
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("'{display_cmd}' başlatılamadı (Abonelikler'den kur/bağla): {e}"))?;

    if use_stdin {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(full_prompt.as_bytes())
                .await
                .map_err(|e| format!("stdin yazma hatası ({display_cmd}): {e}"))?;
            drop(stdin);
        }
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "stdout açılamadı.".to_string())?;
    let mut stderr = child.stderr.take();

    let stderr_handle = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut s) = stderr {
            let _ = s.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).trim().to_string()
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut streamed_text = String::new();
    let mut fallback_text = String::new();
    let mut saw_delta = false;
    let mut json_error: Option<String> = None;

    let _ = stream_tx.send(OrchestratorEvent::StreamActivity(format!(
        "Başlatıldı: {program}"
    )));

    while let Ok(Some(line)) = reader.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let is_err_event = matches!(
                val.get("type").and_then(|t| t.as_str()),
                Some("error") | Some("turn.failed")
            );
            if is_err_event {
                let msg = val
                    .get("message")
                    .or_else(|| val.get("error").and_then(|e| e.get("message")))
                    .and_then(|m| m.as_str());
                if let Some(m) = msg {
                    json_error = Some(m.to_string());
                }
                continue;
            }
            if let Some(act) = extract_activity(vendor, &val) {
                let _ = stream_tx.send(OrchestratorEvent::StreamActivity(act));
            }
            // A new text block (e.g. after a tool call) must start on its own paragraph.
            let starts_text_block = val.pointer("/event/type").and_then(|t| t.as_str())
                == Some("content_block_start")
                && val.pointer("/event/content_block/type").and_then(|t| t.as_str())
                    == Some("text");
            if starts_text_block && !streamed_text.trim().is_empty() && !streamed_text.ends_with("\n\n") {
                let sep = if streamed_text.ends_with('\n') { "\n" } else { "\n\n" };
                streamed_text.push_str(sep);
                let _ = stream_tx.send(OrchestratorEvent::StreamChunk(sep.to_string()));
            }
            if let Some(delta) = extract_stream_delta(vendor, &val) {
                saw_delta = true;
                streamed_text.push_str(&delta);
                let _ = stream_tx.send(OrchestratorEvent::StreamChunk(delta));
            } else if let Some(full) = extract_final_message(vendor, &val) {
                if !saw_delta {
                    if !fallback_text.is_empty() {
                        fallback_text.push_str("\n\n");
                        let _ = stream_tx.send(OrchestratorEvent::StreamChunk("\n\n".to_string()));
                    }
                    fallback_text.push_str(&full);
                    let _ = stream_tx.send(OrchestratorEvent::StreamChunk(full));
                }
            }
        } else {
            if !streamed_text.is_empty() {
                streamed_text.push('\n');
                let _ = stream_tx.send(OrchestratorEvent::StreamChunk("\n".to_string()));
            }
            streamed_text.push_str(&line);
            let _ = stream_tx.send(OrchestratorEvent::StreamChunk(line));
            saw_delta = true;
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("CLI yürütme hatası ({display_cmd}): {e}"))?;
    let stderr_text = stderr_handle.await.unwrap_or_default();

    let final_output = if !streamed_text.trim().is_empty() {
        streamed_text.trim().to_string()
    } else {
        fallback_text.trim().to_string()
    };

    if !status.success() {
        let detail = if let Some(e) = json_error {
            if stderr_text.is_empty() {
                e
            } else {
                format!("{e}\n{stderr_text}")
            }
        } else if !stderr_text.is_empty() {
            stderr_text
        } else {
            final_output
        };
        if let Some(msg) = friendly_limit_message(vendor, &detail) {
            return Err(msg);
        }
        return Err(format!(
            "'{display_cmd}' hata kodu ile çıktı ({:?}): {}",
            status.code(),
            detail.trim()
        ));
    }

    if final_output.is_empty() {
        return Err(format!("'{display_cmd}' boş yanıt döndürdü."));
    }
    Ok(final_output)
}

fn extract_activity(vendor: SubscriptionVendor, v: &serde_json::Value) -> Option<String> {
    if vendor == SubscriptionVendor::AntigravityCli {
        if v.get("event").and_then(|x| x.as_str()) == Some("step_update") {
            let su = v.get("step_update")?;
            let step_type = su.get("step_type").and_then(|x| x.as_str()).unwrap_or("");
            let state = su.get("state").and_then(|x| x.as_str()).unwrap_or("");
            if step_type.is_empty() || step_type == "user_input" {
                return None;
            }
            if step_type == "agent_response" {
                return Some(if state == "DONE" {
                    "Yanıt hazırlandı".to_string()
                } else {
                    "Yanıt yazıyor...".to_string()
                });
            }
            let detail = su
                .get("tool_name")
                .or_else(|| su.get("name"))
                .or_else(|| su.get("summary"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if !detail.is_empty() {
                return Some(format!("[{state}] {step_type}: {detail}"));
            }
            return Some(format!("[{state}] {step_type}"));
        }
        if let Some(ev) = v.get("event").and_then(|x| x.as_str()) {
            if ev == "init" {
                let model = v.pointer("/init/model").and_then(|x| x.as_str()).unwrap_or("");
                return Some(format!("Oturum açıldı ({model})"));
            }
            if ev.contains("permission") {
                return Some("İzin / onay bekleniyor...".to_string());
            }
        }
    }

    if vendor == SubscriptionVendor::ClaudeCode {
        if let Some(arr) = v.pointer("/message/content").and_then(|x| x.as_array()) {
            for item in arr {
                let t = item.get("type").and_then(|x| x.as_str()).unwrap_or("");
                if t == "tool_use" {
                    let name = item.get("name").and_then(|x| x.as_str()).unwrap_or("tool");
                    return Some(format!("Araç çağrısı: {name}"));
                }
                if t == "thinking" {
                    return Some("Düşünüyor...".to_string());
                }
            }
        }
    }

    if vendor == SubscriptionVendor::Codex {
        let ev = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        if ev == "item.started" || ev == "item.completed" {
            let item_type = v.pointer("/item/type").and_then(|x| x.as_str()).unwrap_or("");
            if !item_type.is_empty() && item_type != "agent_message" {
                let tag = if ev == "item.started" { "Başladı" } else { "Bitti" };
                let detail = v
                    .pointer("/item/command")
                    .or_else(|| v.pointer("/item/message"))
                    .or_else(|| v.pointer("/item/error/message"))
                    .or_else(|| v.pointer("/item/text"))
                    .and_then(|x| x.as_str())
                    .map(|s| {
                        let clean = s.replace('\n', " ");
                        let t = clean.trim();
                        if t.chars().count() > 90 {
                            format!("{}…", t.chars().take(90).collect::<String>())
                        } else {
                            t.to_string()
                        }
                    });
                return Some(match detail {
                    Some(d) if !d.is_empty() => format!("[{tag}] {item_type}: {d}"),
                    _ => format!("[{tag}] {item_type}"),
                });
            }
        }
    }

    None
}

fn extract_stream_delta(vendor: SubscriptionVendor, v: &serde_json::Value) -> Option<String> {
    if let Some(t) = v
        .pointer("/event/delta/text")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    if let Some(t) = v
        .pointer("/delta/text")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    if let Some(t) = v
        .get("delta")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    if vendor == SubscriptionVendor::AntigravityCli {
        if let Some(t) = v
            .pointer("/step_update/text_delta")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            return Some(t.to_string());
        }
        if v.get("type").and_then(|x| x.as_str()) == Some("text") {
            if let Some(t) = v
                .get("text")
                .or_else(|| v.get("content"))
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
            {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn extract_final_message(vendor: SubscriptionVendor, v: &serde_json::Value) -> Option<String> {
    let ev_type = v.get("type").and_then(|x| x.as_str()).unwrap_or("");

    if vendor == SubscriptionVendor::Codex {
        if ev_type == "item.completed" || ev_type == "item.updated" {
            let item = v.get("item")?;
            let item_type = item.get("type").and_then(|x| x.as_str()).unwrap_or("");
            if item_type == "agent_message" || item_type == "message" {
                if let Some(t) = item.get("text").and_then(|x| x.as_str()) {
                    if !t.trim().is_empty() {
                        return Some(t.to_string());
                    }
                }
                if let Some(arr) = item.get("content").and_then(|x| x.as_array()) {
                    let joined: String = arr
                        .iter()
                        .filter_map(|c| c.get("text").and_then(|x| x.as_str()))
                        .collect::<Vec<_>>()
                        .join("");
                    if !joined.trim().is_empty() {
                        return Some(joined);
                    }
                }
            }
        }
    }

    if ev_type == "assistant" {
        if let Some(arr) = v.pointer("/message/content").and_then(|x| x.as_array()) {
            let joined: String = arr
                .iter()
                .filter_map(|c| {
                    if c.get("type").and_then(|t| t.as_str()) == Some("text") {
                        c.get("text").and_then(|x| x.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("");
            if !joined.trim().is_empty() {
                return Some(joined);
            }
        }
    }

    if vendor == SubscriptionVendor::AntigravityCli {
        if v.get("event").and_then(|x| x.as_str()) == Some("result") {
            if let Some(r) = v.pointer("/result/response").and_then(|x| x.as_str()) {
                if !r.trim().is_empty() {
                    return Some(r.to_string());
                }
            }
        }
    }

    if ev_type == "result" {
        if let Some(r) = v.get("result").and_then(|x| x.as_str()) {
            if !r.trim().is_empty() {
                return Some(r.to_string());
            }
        }
    }

    None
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

/// Detects "usage limit reached" style errors and returns a short Turkish message
/// with the reset time when the CLI provides one.
fn friendly_limit_message(vendor: SubscriptionVendor, detail: &str) -> Option<String> {
    let lower = detail.to_lowercase();
    let is_limit = lower.contains("usage limit")
        || lower.contains("rate limit")
        || lower.contains("quota")
        || lower.contains("limit reached")
        || lower.contains("limit exceeded");
    if !is_limit {
        return None;
    }
    let reset = ["try again at ", "try again in ", "resets at ", "resets in ", "reset at ", "reset in "]
        .iter()
        .find_map(|key| {
            lower.find(key).map(|i| {
                let start = i + key.len();
                let rest = &detail[start..];
                let end = rest.find('\n').unwrap_or(rest.len());
                let mut t = rest[..end].trim().trim_end_matches('.').to_string();
                if t.is_empty() {
                    t = rest.trim().to_string();
                }
                (key.contains("in "), t)
            })
        });
    let name = format!("{vendor:?}");
    Some(match reset {
        Some((true, t)) => format!("{name} limiti doldu. Sıfırlanmaya kalan süre: {t}"),
        Some((false, t)) => format!("{name} limiti doldu. Sıfırlanma zamanı: {t}"),
        None => format!("{name} limiti doldu. Sıfırlanma süresi CLI tarafından bildirilmedi."),
    })
}

#[cfg(test)]
mod effort_arg_tests {
    use super::*;

    fn joined(vendor: SubscriptionVendor, cmd: &str, effort: EffortLevel) -> String {
        build_cli_args(vendor, cmd, "default", effort, PermissionMode::Quest)
            .1
            .join(" ")
    }

    #[test]
    fn codex_and_claude_get_effort() {
        let c = joined(SubscriptionVendor::Codex, "codex exec --skip-git-repo-check -", EffortLevel::High);
        assert!(c.contains("-c model_reasoning_effort=high"), "{c}");
        assert!(c.ends_with(" -") || c.ends_with("-"), "{c}");
        let c = joined(SubscriptionVendor::ClaudeCode, "claude -p", EffortLevel::Max);
        assert!(c.contains("--effort max"), "{c}");
    }

    #[test]
    fn user_set_effort_is_respected() {
        let c = joined(SubscriptionVendor::Codex, "codex exec -c model_reasoning_effort=low -", EffortLevel::Max);
        assert_eq!(c.matches("model_reasoning_effort").count(), 1, "{c}");
        let c = joined(SubscriptionVendor::ClaudeCode, "claude --effort low -p", EffortLevel::Max);
        assert_eq!(c.matches("--effort").count(), 1, "{c}");
    }
}
