use serde::Deserialize;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct GitFileChange {
    pub path: String,
    pub status: String,
    pub staged: bool,
}

#[derive(Debug, Clone)]
pub struct GitCommit {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct GitPullRequest {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub branch: String,
    pub author: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct LocalRepo {
    pub name: String,
    pub path: std::path::PathBuf,
}

#[derive(Debug, Clone)]
pub struct RemoteRepo {
    pub name: String,
    pub full_name: String,
    pub is_private: bool,
    pub default_branch: String,
    pub url: String,
}

#[derive(Debug, Clone, Default)]
pub struct GitSnapshot {
    pub is_repo: bool,
    pub branch: String,
    pub remote_url: String,
    pub branches: Vec<String>,
    pub local_repos: Vec<LocalRepo>,
    pub remote_repos: Vec<RemoteRepo>,
    pub changes: Vec<GitFileChange>,
    pub commits: Vec<GitCommit>,
    pub pull_requests: Vec<GitPullRequest>,
    pub gh_available: bool,
    pub gh_authed: bool,
    pub gh_user: String,
    pub last_error: Option<String>,
}

pub fn discover_local_repos(start_dir: &Path) -> Vec<LocalRepo> {
    let mut repos: Vec<LocalRepo> = Vec::new();
    let mut scan_roots: Vec<std::path::PathBuf> = vec![start_dir.to_path_buf()];
    if let Some(parent) = start_dir.parent() {
        scan_roots.push(parent.to_path_buf());
    }

    let push_if_repo = |dir: &Path, out: &mut Vec<LocalRepo>| {
        if dir.join(".git").exists() {
            let name = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo")
                .to_string();
            let canon = dir.to_path_buf();
            if !out.iter().any(|r| r.path == canon) {
                out.push(LocalRepo { name, path: canon });
            }
        }
    };

    for root in scan_roots {
        push_if_repo(&root, &mut repos);
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.starts_with('.') || fname == "node_modules" || fname == "target" {
                    continue;
                }
                push_if_repo(&p, &mut repos);
                if repos.len() >= 24 {
                    break;
                }
            }
        }
        if repos.len() >= 24 {
            break;
        }
    }

    repos.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    repos
}

fn new_cmd(program: &str, repo_root: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(repo_root);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn run_git(repo_root: &Path, args: &[&str]) -> Result<String, String> {
    let out = new_cmd("git", repo_root)
        .args(args)
        .output()
        .map_err(|e| format!("git çalıştırılamadı: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Err(stderr)
    } else {
        Err(stdout.trim().to_string())
    }
}

pub fn read_snapshot(repo_root: &Path) -> GitSnapshot {
    let local_repos = discover_local_repos(repo_root);
    if run_git(repo_root, &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return GitSnapshot {
            is_repo: false,
            local_repos,
            last_error: Some("Bu klasör bir Git deposu değil.".to_string()),
            ..Default::default()
        };
    }

    let branch = run_git(repo_root, &["branch", "--show-current"])
        .map(|s| {
            let t = s.trim();
            if t.is_empty() {
                "HEAD".to_string()
            } else {
                t.to_string()
            }
        })
        .unwrap_or_else(|_| "HEAD".to_string());

    let remote_url = run_git(repo_root, &["remote", "get-url", "origin"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let branches = run_git(repo_root, &["branch", "-a", "--format=%(refname:short)"])
        .map(|s| {
            let mut list: Vec<String> = Vec::new();
            for raw in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
                if raw.contains("HEAD") || raw == "origin" {
                    continue;
                }
                let cleaned = raw.strip_prefix("origin/").unwrap_or(raw).to_string();
                if !cleaned.is_empty() && cleaned != "origin" && !list.contains(&cleaned) {
                    list.push(cleaned);
                }
            }
            list
        })
        .unwrap_or_default();

    let mut changes = Vec::new();
    if let Ok(raw) = run_git(repo_root, &["status", "--porcelain=v1", "-uall"]) {
        for line in raw.lines() {
            if line.len() < 4 {
                continue;
            }
            let x = line.chars().next().unwrap_or(' ');
            let y = line.chars().nth(1).unwrap_or(' ');
            let path = line[3..].trim().trim_matches('"').to_string();
            let staged = x != ' ' && x != '?';
            let code = if x == '?' && y == '?' {
                "U".to_string()
            } else if staged {
                x.to_string()
            } else {
                y.to_string()
            };
            changes.push(GitFileChange {
                path,
                status: code,
                staged,
            });
        }
    }

    let mut commits = Vec::new();
    if let Ok(raw) = run_git(
        repo_root,
        &[
            "log",
            "-n",
            "15",
            "--pretty=format:%h%x1f%an%x1f%ar%x1f%s",
        ],
    ) {
        for line in raw.lines() {
            let parts: Vec<&str> = line.split('\x1f').collect();
            if parts.len() == 4 {
                commits.push(GitCommit {
                    hash: parts[0].to_string(),
                    author: parts[1].to_string(),
                    date: parts[2].to_string(),
                    message: parts[3].to_string(),
                });
            }
        }
    }

    let (gh_available, gh_authed, gh_user, pull_requests, gh_err) = list_prs(repo_root);
    let remote_repos = if gh_authed {
        list_github_repos(repo_root)
    } else {
        Vec::new()
    };

    GitSnapshot {
        is_repo: true,
        branch,
        remote_url,
        branches,
        local_repos,
        remote_repos,
        changes,
        commits,
        pull_requests,
        gh_available,
        gh_authed,
        gh_user,
        last_error: gh_err,
    }
}

pub fn git_diff(repo_root: &Path, path: &str, staged: bool) -> String {
    let args = if staged {
        vec!["diff", "--cached", "--", path]
    } else {
        vec!["diff", "--", path]
    };
    match run_git(repo_root, &args) {
        Ok(s) if !s.trim().is_empty() => s,
        _ => {
            // Untracked file preview fallback
            let full = repo_root.join(path);
            if let Ok(raw) = std::fs::read_to_string(full) {
                raw.lines()
                    .take(160)
                    .map(|l| format!("+{l}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                "Fark bulunamadı.".to_string()
            }
        }
    }
}

pub fn stage_file(repo_root: &Path, path: &str) -> Result<(), String> {
    run_git(repo_root, &["add", "--", path]).map(|_| ())
}

pub fn unstage_file(repo_root: &Path, path: &str) -> Result<(), String> {
    run_git(repo_root, &["reset", "HEAD", "--", path]).map(|_| ())
}

pub fn stage_all(repo_root: &Path) -> Result<(), String> {
    run_git(repo_root, &["add", "-A"]).map(|_| ())
}

pub fn commit(repo_root: &Path, message: &str) -> Result<String, String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Commit mesajı boş olamaz.".to_string());
    }
    run_git(repo_root, &["commit", "-m", msg])
}

pub fn pull(repo_root: &Path) -> Result<String, String> {
    run_git(repo_root, &["pull"])
}

pub fn push(repo_root: &Path) -> Result<String, String> {
    match run_git(repo_root, &["push"]) {
        Ok(out) => Ok(out),
        Err(e) if e.contains("no upstream branch") || e.contains("set-upstream") => {
            run_git(repo_root, &["push", "-u", "origin", "HEAD"])
        }
        Err(e) => Err(e),
    }
}

pub fn checkout_branch(repo_root: &Path, branch: &str) -> Result<String, String> {
    run_git(repo_root, &["checkout", branch])
}

pub fn init_repo(repo_root: &Path) -> Result<String, String> {
    run_git(repo_root, &["init", "-b", "main"])
        .or_else(|_| run_git(repo_root, &["init"]))
}

pub fn create_branch(repo_root: &Path, name: &str) -> Result<String, String> {
    let clean = name.trim().replace(' ', "-");
    if clean.is_empty() {
        return Err("Branch adı boş olamaz.".to_string());
    }
    run_git(repo_root, &["checkout", "-b", &clean])
}

pub fn set_remote_origin(repo_root: &Path, url: &str) -> Result<String, String> {
    let clean = url.trim();
    if clean.is_empty() {
        return Err("Remote URL boş olamaz.".to_string());
    }
    if run_git(repo_root, &["remote", "get-url", "origin"]).is_ok() {
        run_git(repo_root, &["remote", "set-url", "origin", clean])
    } else {
        run_git(repo_root, &["remote", "add", "origin", clean])
    }
}

pub fn create_github_repo(repo_root: &Path, name: &str, private: bool) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Repo adı boş olamaz.".to_string());
    }
    let vis = if private { "--private" } else { "--public" };
    let out = new_cmd("gh", repo_root)
        .args(["repo", "create", clean, vis, "--source=.", "--remote=origin"])
        .output()
        .map_err(|e| format!("gh çalıştırılamadı: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[derive(Deserialize)]
struct GhDefaultBranch {
    name: String,
}

#[derive(Deserialize)]
struct GhRepoItem {
    name: String,
    #[serde(rename = "nameWithOwner")]
    name_with_owner: String,
    #[serde(rename = "isPrivate")]
    is_private: bool,
    #[serde(rename = "defaultBranchRef")]
    default_branch_ref: Option<GhDefaultBranch>,
    url: String,
}

pub fn list_github_repos(repo_root: &Path) -> Vec<RemoteRepo> {
    let Ok(out) = new_cmd("gh", repo_root)
        .args([
            "repo",
            "list",
            "--limit",
            "50",
            "--json",
            "name,nameWithOwner,isPrivate,defaultBranchRef,url",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let items: Vec<GhRepoItem> = serde_json::from_slice(&out.stdout).unwrap_or_default();
    items
        .into_iter()
        .map(|r| RemoteRepo {
            name: r.name,
            full_name: r.name_with_owner,
            is_private: r.is_private,
            default_branch: r
                .default_branch_ref
                .map(|b| b.name)
                .unwrap_or_else(|| "main".to_string()),
            url: r.url,
        })
        .collect()
}

pub fn clone_repo(parent_dir: &Path, url: &str) -> Result<std::path::PathBuf, String> {
    let out = new_cmd("git", parent_dir)
        .args(["clone", url])
        .output()
        .map_err(|e| format!("git clone başarısız: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let name = url
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit('/')
        .next()
        .unwrap_or("repo");
    Ok(parent_dir.join(name))
}

#[derive(Deserialize)]
struct GhPrAuthor {
    login: String,
}

#[derive(Deserialize)]
struct GhPrItem {
    number: u64,
    title: String,
    state: String,
    #[serde(rename = "headRefName")]
    head_ref_name: String,
    author: Option<GhPrAuthor>,
    url: String,
}

pub fn list_prs(repo_root: &Path) -> (bool, bool, String, Vec<GitPullRequest>, Option<String>) {
    let auth_out = new_cmd("gh", repo_root)
        .args(["auth", "status"])
        .output();

    let Ok(auth_out) = auth_out else {
        return (
            false,
            false,
            String::new(),
            Vec::new(),
            Some("GitHub CLI (`gh`) kurulu değil".to_string()),
        );
    };

    let auth_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&auth_out.stdout),
        String::from_utf8_lossy(&auth_out.stderr)
    );
    let gh_authed = auth_out.status.success();
    let gh_user = auth_text
        .lines()
        .find_map(|l| {
            let idx = l.find("account ")?;
            let rest = &l[idx + 8..];
            Some(rest.split_whitespace().next()?.to_string())
        })
        .unwrap_or_default();

    if !gh_authed {
        return (
            true,
            false,
            String::new(),
            Vec::new(),
            Some("GitHub'a giriş yapılmamış (`GitHub Giriş` butonuna tıkla)".to_string()),
        );
    }

    let out = new_cmd("gh", repo_root)
        .args([
            "pr",
            "list",
            "--limit",
            "20",
            "--json",
            "number,title,state,headRefName,author,url",
        ])
        .output();

    let Ok(out) = out else {
        return (true, true, gh_user, Vec::new(), None);
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return (
            true,
            true,
            gh_user,
            Vec::new(),
            if stderr.is_empty() { None } else { Some(stderr) },
        );
    }
    let items: Vec<GhPrItem> = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let prs = items
        .into_iter()
        .map(|p| GitPullRequest {
            number: p.number,
            title: p.title,
            state: p.state,
            branch: p.head_ref_name,
            author: p.author.map(|a| a.login).unwrap_or_default(),
            url: p.url,
        })
        .collect();
    (true, true, gh_user, prs, None)
}

pub fn create_pr(repo_root: &Path, title: &str, body: &str) -> Result<String, String> {
    let out = new_cmd("gh", repo_root)
        .args(["pr", "create", "--title", title.trim(), "--body", body.trim()])
        .output()
        .map_err(|e| format!("gh çalıştırılamadı: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn merge_pr(repo_root: &Path, number: u64) -> Result<String, String> {
    let num = number.to_string();
    let out = new_cmd("gh", repo_root)
        .args(["pr", "merge", &num, "--merge"])
        .output()
        .map_err(|e| format!("gh çalıştırılamadı: {e}"))?;
    if out.status.success() {
        Ok(format!("PR #{number} merge edildi."))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
