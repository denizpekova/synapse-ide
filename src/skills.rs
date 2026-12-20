//! Skills: folders with a `SKILL.md` (frontmatter `name` + `description`, then instructions).
//!
//! Imported skills are copied into `~/.synapse-ide/skills/<name>/`. Skills already present in
//! `~/.claude/skills` and `~/.agents/skills` are offered for one-click import. The skills the user
//! ticks are appended to the system prompt (see `prompt_block`).

use crate::state::config_dir;
use crate::subscriptions::user_home_dir;
use std::fs;
use std::path::{Path, PathBuf};

const PER_SKILL_LIMIT: usize = 12_000;
const TOTAL_LIMIT: usize = 30_000;
const COPY_BYTES_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub dir: PathBuf,
}

pub fn skills_root() -> PathBuf {
    config_dir().join("skills")
}

/// Returns (name, description, body) from a SKILL.md text.
fn parse(text: &str) -> (Option<String>, Option<String>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let normalized = text.replace("\r\n", "\n");
    let Some(rest) = normalized.strip_prefix("---\n") else {
        return (None, None, normalized);
    };
    let Some(end) = rest.find("\n---") else {
        return (None, None, normalized);
    };
    let front = &rest[..end];
    let body = rest[end + 4..].trim_start_matches('\n').to_string();

    let (mut name, mut description) = (None, None);
    let lines: Vec<&str> = front.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim();
            let mut value = value.trim().to_string();
            if matches!(value.as_str(), ">" | "|" | ">-" | "|-") {
                value.clear();
                while i + 1 < lines.len() && lines[i + 1].starts_with(|c: char| c == ' ' || c == '\t') {
                    i += 1;
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    value.push_str(lines[i].trim());
                }
            }
            let value = value.trim_matches(|c| c == '"' || c == '\'').to_string();
            match key {
                "name" if !value.is_empty() => name = Some(value),
                "description" if !value.is_empty() => description = Some(value),
                _ => {}
            }
        }
        i += 1;
    }
    (name, description, body)
}

fn read_skill(dir: &Path) -> Option<Skill> {
    let text = fs::read_to_string(dir.join("SKILL.md")).ok()?;
    let (name, description, _) = parse(&text);
    let fallback = dir.file_name()?.to_string_lossy().to_string();
    Some(Skill {
        name: name.unwrap_or(fallback),
        description: description.unwrap_or_default(),
        dir: dir.to_path_buf(),
    })
}

fn scan(base: &Path) -> Vec<Skill> {
    let Ok(rd) = fs::read_dir(base) else {
        return Vec::new();
    };
    let mut out: Vec<Skill> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| read_skill(&e.path()))
        .collect();
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

pub fn list_installed() -> Vec<Skill> {
    scan(&skills_root())
}

/// Skills sitting in other tools' folders that are not imported yet.
pub fn discover_external(installed: &[Skill]) -> Vec<Skill> {
    let Some(home) = user_home_dir() else {
        return Vec::new();
    };
    let mut out: Vec<Skill> = Vec::new();
    for base in [home.join(".claude").join("skills"), home.join(".agents").join("skills")] {
        for s in scan(&base) {
            let known = installed.iter().chain(out.iter()).any(|k| k.name == s.name);
            if !known {
                out.push(s);
            }
        }
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        "skill".to_string()
    } else {
        s
    }
}

fn copy_dir(src: &Path, dst: &Path, budget: &mut u64, depth: usize) -> Result<(), String> {
    if depth > 6 {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        let lname = name.to_string_lossy().to_lowercase();
        if matches!(lname.as_str(), ".git" | "node_modules" | "target" | ".ds_store") {
            continue;
        }
        let path = entry.path();
        let to = dst.join(&name);
        if path.is_dir() {
            copy_dir(&path, &to, budget, depth + 1)?;
        } else if path.is_file() {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if len > *budget {
                return Err("Skill klasörü çok büyük (en fazla 8 MB).".to_string());
            }
            *budget -= len;
            fs::copy(&path, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Import a skill folder (must contain SKILL.md) or a single markdown file.
pub fn import(path: &Path) -> Result<Skill, String> {
    let root = skills_root();
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;

    if path.is_dir() {
        let skill = read_skill(path).ok_or("Klasörde SKILL.md bulunamadı.")?;
        let dest = root.join(slug(&skill.name));
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        }
        let mut budget = COPY_BYTES_LIMIT;
        if let Err(e) = copy_dir(path, &dest, &mut budget, 0) {
            let _ = fs::remove_dir_all(&dest);
            return Err(e);
        }
        return read_skill(&dest).ok_or_else(|| "Skill kopyalanamadı.".to_string());
    }

    if path.is_file() {
        let text = fs::read_to_string(path).map_err(|e| format!("Dosya okunamadı: {e}"))?;
        let (name, _, _) = parse(&text);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".to_string());
        let dest = root.join(slug(&name.unwrap_or(stem)));
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        fs::write(dest.join("SKILL.md"), text).map_err(|e| e.to_string())?;
        return read_skill(&dest).ok_or_else(|| "Skill kaydedilemedi.".to_string());
    }

    Err("Yol bulunamadı.".to_string())
}

fn clip(text: &str, limit: usize) -> (String, bool) {
    if text.chars().count() <= limit {
        return (text.to_string(), false);
    }
    (text.chars().take(limit).collect(), true)
}

/// The text appended to the system prompt for the selected skills.
pub fn prompt_block(installed: &[Skill], selected: &[String]) -> Option<String> {
    let mut out = String::new();
    let mut used = 0usize;
    let mut skipped: Vec<String> = Vec::new();

    for skill in installed.iter().filter(|s| selected.contains(&s.name)) {
        let Ok(text) = fs::read_to_string(skill.dir.join("SKILL.md")) else {
            continue;
        };
        let (_, _, body) = parse(&text);
        let (body, cut) = clip(body.trim(), PER_SKILL_LIMIT);
        if used + body.len() > TOTAL_LIMIT {
            skipped.push(skill.name.clone());
            continue;
        }
        used += body.len();
        out.push_str(&format!("\n### Skill: {}\n", skill.name));
        if !skill.description.is_empty() {
            out.push_str(&format!("{}\n", skill.description));
        }
        out.push_str(&format!("(Klasör: {})\n\n{body}\n", skill.dir.display()));
        if cut {
            out.push_str("[… kısaltıldı; tamamı için SKILL.md dosyasını oku]\n");
        }
    }
    if !skipped.is_empty() {
        out.push_str(&format!(
            "\n(Boyut sınırı nedeniyle eklenmeyen skill'ler: {})\n",
            skipped.join(", ")
        ));
    }
    if out.is_empty() {
        return None;
    }
    Some(format!(
        "\n\n[SKILLS — KULLANICININ SEÇTİĞİ YETENEKLER]\nAşağıdaki skill'ler kullanıcı tarafından seçildi. Göreve uygun olanların talimatlarını uygula.\n{out}[/SKILLS]"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_variants() {
        let (n, d, b) = parse("---\nname: demo\ndescription: Does things.\n---\n\n# Body\nhi");
        assert_eq!(n.as_deref(), Some("demo"));
        assert_eq!(d.as_deref(), Some("Does things."));
        assert!(b.starts_with("# Body"));

        let (n, d, _) = parse("---\r\nname: \"x y\"\r\ndescription: >\r\n  line one\r\n  line two\r\n---\r\nbody");
        assert_eq!(n.as_deref(), Some("x y"));
        assert_eq!(d.as_deref(), Some("line one line two"));

        let (n, _, b) = parse("no frontmatter");
        assert!(n.is_none());
        assert_eq!(b, "no frontmatter");
    }

    #[test]
    fn slugs_are_safe() {
        assert_eq!(slug("My Skill/../x"), "my-skill----x");
        assert_eq!(slug("///"), "skill");
    }

    #[test]
    fn prompt_block_uses_selected_only_and_caps() {
        let tmp = std::env::temp_dir().join(format!("synapse-skill-test-{}", std::process::id()));
        let a = tmp.join("a");
        let b = tmp.join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("SKILL.md"), "---\nname: alpha\ndescription: A skill\n---\nALPHA-BODY").unwrap();
        fs::write(b.join("SKILL.md"), format!("---\nname: beta\n---\n{}", "x".repeat(20_000))).unwrap();
        let all = scan(&tmp);
        assert_eq!(all.len(), 2);
        let block = prompt_block(&all, &["alpha".to_string()]).unwrap();
        assert!(block.contains("ALPHA-BODY") && !block.contains("### Skill: beta"));
        let block = prompt_block(&all, &["beta".to_string()]).unwrap();
        assert!(block.contains("kısaltıldı"));
        assert!(prompt_block(&all, &[]).is_none());
        let _ = fs::remove_dir_all(&tmp);
    }
}
