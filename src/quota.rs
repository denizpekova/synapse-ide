use crate::subscriptions::{user_home_dir, SubscriptionVendor};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VendorQuota {
    pub vendor: SubscriptionVendor,
    pub title: String,
    pub plan_tier: String,
    pub source: String,
    pub has_live_pct: bool,
    pub window_5h_used_pct: f32,
    pub weekly_used_pct: f32,
    pub requests_count: u32,
    pub est_tokens: u64,
    pub official_usage_url: String,
    pub last_updated: String,
}

impl VendorQuota {
    pub fn default_for(vendor: SubscriptionVendor) -> Self {
        let now = Utc::now();
        let (plan_tier, url) = match vendor {
            SubscriptionVendor::Codex => (
                "ChatGPT Plus / Pro",
                "https://chatgpt.com/codex/settings/usage",
            ),
            SubscriptionVendor::ClaudeCode => (
                "Claude Pro / Max",
                "https://claude.ai/settings/usage",
            ),
            SubscriptionVendor::AntigravityCli => (
                "Google Antigravity",
                "https://antigravity.google/docs/plans",
            ),
        };
        Self {
            vendor,
            title: vendor.title().to_string(),
            plan_tier: plan_tier.to_string(),
            source: "Resmi CLI kota API'si yok".to_string(),
            has_live_pct: false,
            window_5h_used_pct: 0.0,
            weekly_used_pct: 0.0,
            requests_count: 0,
            est_tokens: 0,
            official_usage_url: url.to_string(),
            last_updated: now.format("%H:%M:%S").to_string(),
        }
    }

    pub fn default_all() -> Vec<Self> {
        SubscriptionVendor::all()
            .into_iter()
            .map(Self::default_for)
            .collect()
    }

    pub fn record_usage(&mut self, prompt_chars: usize, response_chars: usize) {
        let est_tok = ((prompt_chars + response_chars) / 4).max(120) as u64;
        self.requests_count += 1;
        self.est_tokens += est_tok;
        self.last_updated = Utc::now().format("%H:%M:%S").to_string();
    }
}

fn quota_file() -> Option<PathBuf> {
    let dir = user_home_dir()?.join(".synapse-ide");
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("quota.json"))
}

pub fn load_quotas() -> Vec<VendorQuota> {
    let loaded: Option<Vec<VendorQuota>> = quota_file()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok());

    let mut list = loaded.unwrap_or_else(VendorQuota::default_all);
    for vendor in SubscriptionVendor::all() {
        if !list.iter().any(|q| q.vendor == vendor) {
            list.push(VendorQuota::default_for(vendor));
        }
    }
    sync_quotas_from_local_clis(&mut list);
    list
}

pub fn save_quotas(quotas: &[VendorQuota]) {
    if let Some(path) = quota_file() {
        if let Ok(json) = serde_json::to_string_pretty(quotas) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn sync_quotas_from_local_clis(quotas: &mut [VendorQuota]) {
    let now_str = Utc::now().format("%H:%M:%S").to_string();

    for q in quotas.iter_mut() {
        match q.vendor {
            SubscriptionVendor::Codex => {
                if let Some((p5, pw, tokens, reqs)) = read_codex_local_quota() {
                    q.has_live_pct = true;
                    q.window_5h_used_pct = p5.clamp(0.0, 100.0);
                    q.weekly_used_pct = pw.clamp(0.0, 100.0);
                    q.est_tokens = tokens;
                    q.requests_count = reqs;
                    q.source = "Codex CLI (Gerçek Sunucu Kotası)".to_string();
                    q.last_updated = now_str.clone();
                }
            }
            SubscriptionVendor::ClaudeCode => {
                if !q.source.starts_with("Manuel") {
                    q.has_live_pct = false;
                    q.source = "Claude CLI kota yüzdesi paylaşmıyor".to_string();
                }
                q.last_updated = now_str.clone();
            }
            SubscriptionVendor::AntigravityCli => {
                if !q.source.starts_with("Manuel") {
                    q.has_live_pct = false;
                    q.source = "Antigravity CLI kota yüzdesi paylaşmıyor".to_string();
                }
                q.last_updated = now_str.clone();
            }
        }
    }
}

fn read_codex_local_quota() -> Option<(f32, f32, u64, u32)> {
    let sessions_dir = user_home_dir()?.join(".codex").join("sessions");
    if !sessions_dir.is_dir() {
        return None;
    }

    let mut jsonl_files = Vec::new();
    collect_recent_files(&sessions_dir, "jsonl", 5, 7 * 24 * 3600, &mut jsonl_files);
    jsonl_files.sort_by(|a, b| b.1.cmp(&a.1));

    for (path, _) in jsonl_files.into_iter().take(6) {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let mut last_primary: Option<f32> = None;
        let mut last_secondary: Option<f32> = None;
        let mut last_tokens: u64 = 0;
        let mut reqs: u32 = 0;

        for line in content.lines() {
            if !line.contains("rate_limits") && !line.contains("token_count") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let payload = v.get("payload").unwrap_or(&v);
            if let Some(rl) = payload.get("rate_limits") {
                if let Some(p) = rl
                    .pointer("/primary/used_percent")
                    .and_then(|x| x.as_f64())
                {
                    last_primary = Some(p as f32);
                }
                if let Some(s) = rl
                    .pointer("/secondary/used_percent")
                    .and_then(|x| x.as_f64())
                {
                    last_secondary = Some(s as f32);
                }
            }
            if let Some(tot) = payload
                .pointer("/info/total_token_usage/total_tokens")
                .and_then(|x| x.as_u64())
            {
                last_tokens = tot;
                reqs += 1;
            }
        }

        if let Some(p5) = last_primary {
            return Some((p5, last_secondary.unwrap_or(0.0), last_tokens, reqs));
        }
    }
    None
}

fn collect_recent_files(
    dir: &Path,
    ext: &str,
    max_depth: usize,
    max_age_secs: u64,
    out: &mut Vec<(PathBuf, SystemTime)>,
) {
    if max_depth == 0 || out.len() >= 120 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_recent_files(&path, ext, max_depth - 1, max_age_secs, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    if let Ok(age) = now.duration_since(mtime) {
                        if age.as_secs() <= max_age_secs {
                            out.push((path, mtime));
                        }
                    }
                }
            }
        }
    }
}
