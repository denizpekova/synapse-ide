//! Up-to-date model lists for each subscription CLI, with friendly display names.
//!
//! - Codex: the CLI's own cache (`~/.codex/models_cache.json`).
//! - Claude Code: a curated current set, plus older ids found in `~/.claude/settings.json`.
//! - Antigravity: `agy models`.

use crate::subscriptions::{build_direct_command, user_home_dir, SubscriptionVendor};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct ModelEntry {
    pub id: String,
    pub label: String,
    /// Hidden behind "Show more" in the picker.
    pub more: bool,
}

fn entry(id: &str, label: &str, more: bool) -> ModelEntry {
    ModelEntry {
        id: id.to_string(),
        label: label.to_string(),
        more,
    }
}

const CLAUDE_CURRENT: [(&str, &str); 4] = [
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-fable-5-2", "Claude Fable 5.2"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
];

/// Used before the first fetch finishes, or when a source is unavailable.
pub fn fallback(vendor: SubscriptionVendor) -> Vec<ModelEntry> {
    match vendor {
        SubscriptionVendor::Codex => vec![entry("default", "Varsayılan", false)],
        SubscriptionVendor::ClaudeCode => CLAUDE_CURRENT
            .iter()
            .map(|(id, label)| entry(id, label, false))
            .collect(),
        SubscriptionVendor::AntigravityCli => [
            ("gemini-4-neon-medium", "Gemini Neon"),
            ("gemini-4-carbon-medium", "Gemini Carbon"),
            ("gemini-helium-medium", "Gemini Helium"),
            ("gemini-4-hydrogen-medium", "Gemini Hydrogen"),
        ]
        .iter()
        .map(|(id, label)| entry(id, label, false))
        .collect(),
    }
}

pub fn fallback_all() -> HashMap<SubscriptionVendor, Vec<ModelEntry>> {
    SubscriptionVendor::all()
        .into_iter()
        .map(|v| (v, fallback(v)))
        .collect()
}

pub async fn fetch_all() -> HashMap<SubscriptionVendor, Vec<ModelEntry>> {
    let mut out = fallback_all();
    for vendor in SubscriptionVendor::all() {
        let fetched = match vendor {
            SubscriptionVendor::Codex => codex_models(),
            SubscriptionVendor::ClaudeCode => claude_models(),
            SubscriptionVendor::AntigravityCli => antigravity_models().await,
        };
        if let Some(list) = fetched.filter(|l| !l.is_empty()) {
            out.insert(vendor, list);
        }
    }
    out
}

fn codex_models() -> Option<Vec<ModelEntry>> {
    let path = user_home_dir()?.join(".codex").join("models_cache.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut out = vec![entry("default", "Varsayılan", false)];
    let mut shown = 0;
    for m in v.get("models")?.as_array()? {
        if m.get("visibility").and_then(|s| s.as_str()) != Some("list") {
            continue;
        }
        let Some(slug) = m.get("slug").and_then(|s| s.as_str()) else {
            continue;
        };
        let label = m
            .get("display_name")
            .and_then(|s| s.as_str())
            .unwrap_or(slug);
        out.push(entry(slug, label, shown >= 4));
        shown += 1;
    }
    Some(out)
}

/// "claude-opus-4-8" -> "Claude Opus 4.8"
fn pretty_claude(id: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut nums: Vec<&str> = Vec::new();
    for part in id.split('-') {
        if part.chars().all(|c| c.is_ascii_digit()) {
            nums.push(part);
        } else {
            let mut cs = part.chars();
            if let Some(f) = cs.next() {
                words.push(f.to_uppercase().collect::<String>() + cs.as_str());
            }
        }
    }
    if !nums.is_empty() {
        words.push(nums.join("."));
    }
    words.join(" ")
}

fn claude_models() -> Option<Vec<ModelEntry>> {
    let mut out: Vec<ModelEntry> = CLAUDE_CURRENT
        .iter()
        .map(|(id, label)| entry(id, label, false))
        .collect();
    let path = user_home_dir()?.join(".claude").join("settings.json");
    if let Some(v) = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
    {
        if let Some(map) = v.get("modelSettings").and_then(|m| m.as_object()) {
            let mut extra: Vec<&String> = map
                .keys()
                .filter(|k| k.starts_with("claude-") && !CLAUDE_CURRENT.iter().any(|(id, _)| id == k))
                .collect();
            extra.sort_by(|a, b| b.cmp(a));
            for id in extra {
                out.push(entry(id, &pretty_claude(id), true));
            }
        }
    }
    Some(out)
}

async fn antigravity_models() -> Option<Vec<ModelEntry>> {
    let mut cmd = build_direct_command("agy", &["models".to_string()]);
    cmd.stdin(std::process::Stdio::null());
    let out = tokio::time::timeout(Duration::from_secs(20), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut list = Vec::new();
    for line in text.lines() {
        let Some((id, label)) = line.split_once('\t') else {
            continue;
        };
        let (id, label) = (id.trim(), label.trim());
        // Effort variants (-low/-high/-xhigh) go under "Show more"; the medium one is the main entry.
        let is_variant =
            id.ends_with("-low") || id.ends_with("-high") || id.ends_with("-xhigh");
        let main_label = label.strip_suffix(" (Medium)").unwrap_or(label);
        list.push(entry(id, if is_variant { label } else { main_label }, is_variant));
    }
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_names() {
        assert_eq!(pretty_claude("claude-opus-4-8"), "Claude Opus 4.8");
        assert_eq!(pretty_claude("claude-sonnet-5"), "Claude Sonnet 5");
    }

    #[tokio::test]
    async fn fetch_lists_every_vendor() {
        let all = fetch_all().await;
        for v in SubscriptionVendor::all() {
            let list = &all[&v];
            assert!(!list.is_empty(), "{v:?} has no models");
            for m in list {
                println!("{:?} | {} | {} | more={}", v, m.id, m.label, m.more);
            }
        }
    }
}
