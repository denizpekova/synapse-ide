use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("SYNAPSE_VERSION");
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/denizpekova/synapse-ide/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub checking: bool,
    pub installing: bool,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub status_text: String,
}

impl Default for UpdateInfo {
    fn default() -> Self {
        Self {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: None,
            update_available: false,
            checking: false,
            installing: false,
            release_url: "https://github.com/denizpekova/synapse-ide/releases".to_string(),
            download_url: None,
            asset_name: None,
            status_text: format!("v{CURRENT_VERSION} (güncel)"),
        }
    }
}

pub async fn check_github_release() -> UpdateInfo {
    let mut info = UpdateInfo::default();
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("synapse-ide/{CURRENT_VERSION}"))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            info.status_text = format!("Güncelleme istemcisi hatası: {e}");
            return info;
        }
    };

    let resp = match client.get(LATEST_RELEASE_API).send().await {
        Ok(r) => r,
        Err(e) => {
            info.status_text = format!("Kontrol edilemedi: {e}");
            return info;
        }
    };

    if !resp.status().is_success() {
        info.status_text = format!("v{CURRENT_VERSION} (yayınlanmış sürüm bulunamadı)");
        return info;
    }

    let val: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => {
            info.status_text = format!("Yanıt okunamadı: {e}");
            return info;
        }
    };

    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let latest_clean = tag.trim_start_matches('v').to_string();

    if let Some(html_url) = val.get("html_url").and_then(|v| v.as_str()) {
        info.release_url = html_url.to_string();
    }

    if let Some(assets) = val.get("assets").and_then(|v| v.as_array()) {
        if let Some((name, url)) = pick_platform_asset(assets) {
            info.asset_name = Some(name);
            info.download_url = Some(url);
        }
    }

    info.latest_version = Some(latest_clean.clone());
    info.update_available = is_newer_version(&latest_clean, CURRENT_VERSION);
    info.status_text = if info.update_available {
        format!("Yeni sürüm hazır: v{latest_clean}")
    } else {
        format!("Güncelsin (v{CURRENT_VERSION})")
    };

    info
}

pub async fn download_and_launch_installer(
    download_url: &str,
    asset_name: &str,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent(format!("synapse-ide/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("HTTP hatası: {e}"))?;

    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("İndirme hatası: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("İndirme başarısız (HTTP {})", resp.status()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Dosya okunamadı: {e}"))?;

    let dir = std::env::temp_dir().join("synapse-ide-update");
    fs::create_dir_all(&dir).map_err(|e| format!("Geçici klasör hatası: {e}"))?;
    let file_path: PathBuf = dir.join(asset_name);
    fs::write(&file_path, &bytes).map_err(|e| format!("Dosya yazılamadı: {e}"))?;

    launch_downloaded_installer(&file_path)?;
    Ok(format!("Güncelleme başlatıldı: {asset_name}"))
}

fn launch_downloaded_installer(path: &PathBuf) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
            .spawn()
            .map_err(|e| format!("Kurulum başlatılamadı: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("DMG açılamadı: {e}"))?;
        Ok(())
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Paket açılamadı: {e}"))?;
        Ok(())
    }
}

fn pick_platform_asset(assets: &[serde_json::Value]) -> Option<(String, String)> {
    let want_suffixes: &[&str] = if cfg!(target_os = "windows") {
        &["Setup-x64.exe", ".exe", ".zip"]
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            &["arm64.dmg", ".dmg"]
        } else {
            &["x64.dmg", ".dmg"]
        }
    } else {
        &[".deb", ".tar.gz"]
    };

    for suffix in want_suffixes {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !url.is_empty() && name.ends_with(suffix) {
                return Some((name.to_string(), url.to_string()));
            }
        }
    }
    None
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u32>()
                    .unwrap_or(0)
            })
            .collect()
    };
    let a = parse(latest);
    let b = parse(current);
    let len = a.len().max(b.len());
    for i in 0..len {
        let va = *a.get(i).unwrap_or(&0);
        let vb = *b.get(i).unwrap_or(&0);
        if va != vb {
            return va > vb;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::is_newer_version;

    #[test]
    fn four_part_versions_compare() {
        assert!(is_newer_version("0.5.5.1", "0.5.5"));
        assert!(!is_newer_version("0.5.5.1", "0.5.5.1"));
        assert!(!is_newer_version("0.5.5", "0.5.5.1"));
        assert!(is_newer_version("0.5.6", "0.5.5.1"));
    }
}
