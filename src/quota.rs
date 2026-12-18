use crate::subscriptions::{user_home_dir, SubscriptionVendor};
use chrono::{DateTime, Duration, Utc};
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

    pub window_5h_used_pct: f32,

    pub weekly_used_pct: f32,

    pub requests_count: u32,

    pub est_tokens: u64,

    pub window_5h_reset_at: String,

    pub last_updated: String,
}

impl VendorQuota {
    pub fn default_for(vendor: SubscriptionVendor) -> Self {
        let now = Utc::now();
        let reset = now + Duration::hours(4);
        let plan_tier = match vendor {
            SubscriptionVendor::Codex => "ChatGPT Plus / Pro",
            SubscriptionVendor::ClaudeCode => "Claude Pro / Max",
            SubscriptionVendor::AntigravityCli => "Google Antigravity",
        };
        Self {
            vendor,
            title: vendor.title().to_string(),
            plan_tier: plan_tier.to_string(),
            source: "Yerel Takip".to_string(),
            window_5h_used_pct: 0.0,
            weekly_used_pct: 0.0,
            requests_count: 0,
            est_tokens: 0,
            window_5h_reset_at: reset.to_rfc3339(),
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
        self.check_window_rollover();
        let est_tok = ((prompt_chars + response_chars) / 4).max(120) as u64;
        self.requests_count += 1;
        self.est_tokens += est_tok;

        let (cap_5h, cap_weekly): (f32, f32) = match self.vendor {
            SubscriptionVendor::Codex => (180_000.0, 1_400_000.0),
            SubscriptionVendor::ClaudeCode => (150_000.0, 1_200_000.0),
            SubscriptionVendor::AntigravityCli => (250_000.0, 2_000_000.0),
        };

        let delta_5h = (est_tok as f32 / cap_5h) * 100.0;
        let delta_wk = (est_tok as f32 / cap_weekly) * 100.0;

        self.window_5h_used_pct = (self.window_5h_used_pct + delta_5h.max(0.4)).min(100.0);
        self.weekly_used_pct = (self.weekly_used_pct + delta_wk.max(0.1)).min(100.0);
        self.last_updated = Utc::now().format("%H:%M:%S").to_string();
    }

    pub fn check_window_rollover(&mut self) {
        if let Ok(dt) = DateTime::parse_from_rfc3339(&self.window_5h_reset_at) {
            if Utc::now() >= dt.with_timezone(&Utc) {
                self.window_5h_used_pct = 0.0;
                self.requests_count = 0;
                self.window_5h_reset_at = (Utc::now() + Duration::hours(4)).to_rfc3339();
            }
        }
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
        q.check_window_rollover();
        match q.vendor {
            SubscriptionVendor::Codex => {
                if let Some((p5, pw, tokens, reqs)) = read_codex_local_quota() {
                    q.window_5h_used_pct = p5.clamp(0.0, 100.0);
                    q.weekly_used_pct = pw.clamp(0.0, 100.0);
                    q.est_tokens = tokens;
                    q.requests_count = reqs;
                    q.source = "Codex CLI Oturum Logu".to_string();
                    q.last_updated = now_str.clone();
                }
            }
            SubscriptionVendor::ClaudeCode => {
                if let Some((tok_5h, tok_wk, reqs_5h)) = read_claude_local_usage() {
                    let pct_5h = ((tok_5h as f32 / 180_000.0) * 100.0).min(100.0);
                    let pct_wk = ((tok_wk as f32 / 1_500_000.0) * 100.0).min(100.0);
                    q.window_5h_used_pct = pct_5h;
                    q.weekly_used_pct = pct_wk;
                    q.est_tokens = tok_5h;
                    q.requests_count = reqs_5h;
                    q.source = "Claude Code Yerel Logu".to_string();
                    q.last_updated = now_str.clone();
                }
            }
            SubscriptionVendor::AntigravityCli => {
                if let Some((reqs_5h, reqs_wk)) = read_antigravity_local_activity() {
                    if reqs_5h > 0 || reqs_wk > 0 {
                        q.requests_count = q.requests_count.max(reqs_5h);
                        let est_5h = ((reqs_5h as f32 / 80.0) * 100.0).min(100.0);
                        let est_wk = ((reqs_wk as f32 / 500.0) * 100.0).min(100.0);
                        q.window_5h_used_pct = q.window_5h_used_pct.max(est_5h);
                        q.weekly_used_pct = q.weekly_used_pct.max(est_wk);
                        q.source = "Antigravity Yerel Oturum (Tahmini)".to_string();
                        q.last_updated = now_str.clone();
                    }
                }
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

fn read_claude_local_usage() -> Option<(u64, u64, u32)> {
    let projects_dir = user_home_dir()?.join(".claude").join("projects");
    if !projects_dir.is_dir() {
        return None;
    }

    let mut jsonl_files = Vec::new();
    collect_recent_files(&projects_dir, "jsonl", 4, 7 * 24 * 3600, &mut jsonl_files);
    if jsonl_files.is_empty() {
        return None;
    }

    let now = Utc::now();
    let cutoff_5h = now - Duration::hours(4);
    let cutoff_7d = now - Duration::days(7);

    let mut tok_5h: u64 = 0;
    let mut tok_wk: u64 = 0;
    let mut reqs_5h: u32 = 0;
    let mut found_any = false;

    for (path, _) in jsonl_files.into_iter().take(40) {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        for line in content.lines() {
            if !line.contains("\"usage\"") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let ts = v
                .get("timestamp")
                .and_then(|t| t.as_str())
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc));

            let Some(ts) = ts else {
                continue;
            };
            if ts < cutoff_7d {
                continue;
            }

            let usage = v.pointer("/message/usage").or_else(|| v.get("usage"));
            let Some(u) = usage else {
                continue;
            };
            let input = u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
            let output = u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
            let cache_c = u
                .get("cache_creation_input_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let total = input + output + cache_c;
            if total == 0 {
                continue;
            }
            found_any = true;
            tok_wk += total;
            if ts >= cutoff_5h {
                tok_5h += total;
                reqs_5h += 1;
            }
        }
    }

    if found_any {
        Some((tok_5h, tok_wk, reqs_5h))
    } else {
        None
    }
}

fn read_antigravity_local_activity() -> Option<(u32, u32)> {
    let brain_dir = user_home_dir()?.join(".gemini").join("antigravity").join("brain");
    if !brain_dir.is_dir() {
        return None;
    }
    let mut files_wk = Vec::new();
    collect_recent_files(&brain_dir, "jsonl", 4, 7 * 24 * 3600, &mut files_wk);
    let now = SystemTime::now();
    let mut c5 = 0u32;
    let mut cwk = 0u32;
    for (_, mtime) in files_wk {
        cwk += 1;
        if let Ok(age) = now.duration_since(mtime) {
            if age.as_secs() <= 4 * 3600 {
                c5 += 1;
            }
        }
    }
    Some((c5, cwk))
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
