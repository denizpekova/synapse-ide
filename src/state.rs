use crate::orchestrator::{run_approved_council, run_planner_turn, run_single_model_turn};
use crate::protocol::{
    AgentMessage, ChatSession, CouncilStep, CustomLlmProvider, EffortLevel, MessageKind,
    OrchestratorEvent, PermissionMode, PipelinePhase, ProposedPatch, ProviderMode, RunConfig,
    StreamingReply, UserAccount,
};
use crate::quota::{load_quotas, sync_quotas_from_local_clis, VendorQuota};
use crate::subscriptions::{
    check_subscription_status, user_home_dir, SubscriptionAccount, SubscriptionVendor,
};
use crate::updater::{check_github_release, UpdateInfo};
use crate::workflow::{run_workflow, NodeRunStatus, WorkflowGraph, WorkflowNode, WorkflowNodeKind};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, watch};

pub type SharedState = Arc<Mutex<AppState>>;

#[derive(Clone, Debug)]
pub struct ChatAttachment {
    pub name: String,
    pub path: String,
    pub is_image: bool,
}

impl ChatAttachment {
    pub fn from_path(path: PathBuf) -> Self {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("dosya")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_image = matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg"
        );
        Self {
            name,
            path: path.display().to_string(),
            is_image,
        }
    }
}

pub struct AppState {
    pub workspace_root: Option<PathBuf>,
    pub mode: ProviderMode,
    pub permission_mode: PermissionMode,
    pub council_mode: bool,
    pub effort: EffortLevel,
    pub direct_vendor: SubscriptionVendor,
    pub direct_custom_id: Option<String>,
    pub direct_model: String,
    pub max_rounds: u32,
    pub phase: PipelinePhase,
    pub planner_turns: u32,
    pub plan_draft: Option<String>,
    pub messages: Vec<AgentMessage>,
    pub streaming_reply: Option<StreamingReply>,
    pub latest_patch: Option<ProposedPatch>,
    pub pending_patches: Vec<ProposedPatch>,
    pub checkpoints: Vec<crate::checkpoint::Checkpoint>,
    pub next_checkpoint: u64,
    pub git: crate::git::GitSnapshot,
    pub git_loading: bool,
    pub gh_avatar_path: Option<PathBuf>,
    pub new_repo_dir: Option<PathBuf>,
    pub git_diff_text: String,
    pub selected_git_file: Option<String>,
    pub transparency_enabled: bool,
    pub theme_id: String,
    pub custom_accent: Option<u32>,
    pub ui_custom: crate::ui::theme::UiCustomization,
    pub lang: String,
    pub design_md: String,
    pub mcp_servers: Vec<crate::mcp::McpServer>,
    pub pending_attachments: Vec<ChatAttachment>,
    pub sessions: Vec<ChatSession>,
    pub current_session_id: Option<String>,
    pub accounts: Vec<SubscriptionAccount>,
    pub custom_providers: Vec<CustomLlmProvider>,
    pub quotas: Vec<VendorQuota>,
    pub model_catalog: HashMap<SubscriptionVendor, Vec<crate::models::ModelEntry>>,
    pub skills: Vec<crate::skills::Skill>,
    pub external_skills: Vec<crate::skills::Skill>,
    pub selected_skills: Vec<String>,
    pub models_fetched_at: Option<std::time::Instant>,
    pub council: Vec<CouncilStep>,
    pub active_template: String,
    pub workflow: WorkflowGraph,
    pub workflow_states: HashMap<String, NodeRunStatus>,
    pub user: UserAccount,
    pub update_info: UpdateInfo,
    pub status_toast: String,
    pub run_started_at: Option<std::time::Instant>,
    pub cancel_tx: Option<watch::Sender<bool>>,
    pub active_run_task: Option<tokio::task::JoinHandle<()>>,
    pub active_bridge_task: Option<tokio::task::JoinHandle<()>>,
}

impl AppState {
    pub fn new() -> Self {
        let accounts = SubscriptionVendor::all()
            .into_iter()
            .map(SubscriptionAccount::new)
            .collect();
        let mut council: Vec<CouncilStep> =
            load_json_config("council.json").unwrap_or_else(CouncilStep::default_council);
        for step in &mut council {
            if step.model == "gpt-6.3-codex" {
                step.model = "default".to_string();
            } else if step.model == "gemini-neon" {
                step.model = "gemini-4-neon-medium".to_string();
            } else if step.model == "gemini-carbon" {
                step.model = "gemini-4-carbon-medium".to_string();
            } else if step.model == "gemini-helium" {
                step.model = "gemini-helium-medium".to_string();
            } else if step.model == "gemini-hydrogen" {
                step.model = "gemini-4-hydrogen-medium".to_string();
            }
        }
        let user = load_json_config("account.json").unwrap_or_default();
        let custom_providers = load_json_config("custom_providers.json").unwrap_or_default();
        let sessions = load_json_config("history.json").unwrap_or_default();
        let workflow =
            load_json_config("workflow.json").unwrap_or_else(WorkflowGraph::default_template);
        let quotas = load_quotas();
        let transparency_enabled = load_json_config("transparency.json").unwrap_or(true);
        let theme_id: String = load_json_config("theme.json").unwrap_or_else(|| "iris".to_string());
        let custom_accent: Option<u32> = load_json_config("custom_accent.json");
        let ui_custom =
            load_json_config::<crate::ui::theme::UiCustomization>("ui_custom.json")
                .unwrap_or_default();
        let lang: String = load_json_config("lang.json").unwrap_or_else(|| "tr".to_string());
        let design_md = fs::read_to_string(config_dir().join("DESIGN.md")).unwrap_or_default();
        let mcp_servers = crate::mcp::load_mcps();
        let skills = crate::skills::list_installed();
        let external_skills = crate::skills::discover_external(&skills);
        let mut selected_skills: Vec<String> =
            load_json_config("skills_selected.json").unwrap_or_default();
        selected_skills.retain(|n| skills.iter().any(|s| &s.name == n));

        Self {
            workspace_root: None,
            mode: ProviderMode::LiveCli,
            permission_mode: PermissionMode::FullAccess,
            council_mode: true,
            effort: EffortLevel::Medium,
            direct_vendor: SubscriptionVendor::Codex,
            direct_custom_id: None,
            direct_model: "default".to_string(),
            max_rounds: 0,
            phase: PipelinePhase::Idle,
            planner_turns: 0,
            plan_draft: None,
            messages: Vec::new(),
            streaming_reply: None,
            latest_patch: None,
            pending_patches: Vec::new(),
            checkpoints: Vec::new(),
            next_checkpoint: 1,
            git: crate::git::GitSnapshot::default(),
            git_loading: false,
            gh_avatar_path: None,
            new_repo_dir: None,
            git_diff_text: String::new(),
            selected_git_file: None,
            transparency_enabled,
            theme_id,
            custom_accent,
            ui_custom,
            lang,
            design_md,
            mcp_servers,
            pending_attachments: Vec::new(),
            sessions,
            current_session_id: None,
            accounts,
            custom_providers,
            quotas,
            model_catalog: crate::models::fallback_all(),
            skills,
            external_skills,
            selected_skills,
            models_fetched_at: None,
            council,
            active_template: "default".to_string(),
            workflow,
            workflow_states: HashMap::new(),
            user,
            update_info: UpdateInfo::default(),
            status_toast: "Hazır".to_string(),
            run_started_at: None,
            cancel_tx: None,
            active_run_task: None,
            active_bridge_task: None,
        }
    }

    pub fn exec_cmds_map(&self) -> HashMap<SubscriptionVendor, String> {
        self.accounts
            .iter()
            .map(|a| (a.vendor, a.exec_cmd.clone()))
            .collect()
    }

    pub fn persist_current_session(&mut self) {
        if self.messages.is_empty() {
            return;
        }
        let now = chrono::Local::now().format("%d.%m %H:%M").to_string();
        let id = self
            .current_session_id
            .clone()
            .unwrap_or_else(|| format!("chat-{}", chrono::Utc::now().timestamp_millis()));
        self.current_session_id = Some(id.clone());

        let first_user = self
            .messages
            .iter()
            .find(|m| m.from_label == "Sen")
            .map(|m| m.content.trim())
            .unwrap_or("Yeni Sohbet");
        let title: String = first_user
            .lines()
            .next()
            .unwrap_or("Yeni Sohbet")
            .chars()
            .take(44)
            .collect();

        let session = ChatSession {
            id: id.clone(),
            title: if title.is_empty() {
                "Yeni Sohbet".to_string()
            } else {
                title
            },
            updated_at: now,
            owner: None,
            council_mode: self.council_mode,
            messages: self.messages.clone(),
            plan_draft: self.plan_draft.clone(),
            latest_patch: self.latest_patch.clone(),
        };

        if let Some(pos) = self.sessions.iter().position(|s| s.id == id) {
            self.sessions[pos] = session;
        } else {
            self.sessions.insert(0, session);
        }
        if self.sessions.len() > 60 {
            self.sessions.truncate(60);
        }
        save_json_config("history.json", &self.sessions);
    }

    pub fn new_chat(&mut self) {
        self.persist_current_session();
        self.messages.clear();
        self.streaming_reply = None;
        self.current_session_id = None;
        self.plan_draft = None;
        self.planner_turns = 0;
        self.phase = PipelinePhase::Idle;
        self.status_toast = "Yeni sohbet açıldı.".to_string();
    }

    pub fn load_session(&mut self, id: &str) {
        if self.current_session_id.as_deref() == Some(id) {
            return;
        }
        if let Some(sess) = self.sessions.iter().find(|s| s.id == id).cloned() {
            let running = self.phase.is_running();
            self.current_session_id = Some(sess.id);
            self.council_mode = sess.council_mode;
            self.messages = sess.messages;
            self.plan_draft = sess.plan_draft;
            self.latest_patch = sess.latest_patch;
            if !running {
                self.phase = PipelinePhase::Idle;
                self.streaming_reply = None;
            }
            self.status_toast = format!("Yüklendi: {}", sess.title);
        }
    }

    pub fn delete_session(&mut self, id: &str) {
        self.sessions.retain(|s| s.id != id);
        save_json_config("sessions.json", &self.sessions);
        if self.current_session_id.as_deref() == Some(id) {
            self.new_chat();
        }
        self.status_toast = "Sohbet silindi.".to_string();
    }

    pub fn apply_template(&mut self, id: &str) {
        self.active_template = id.to_string();
        self.council = CouncilStep::template_by_id(id);
        save_json_config("council.json", &self.council);
        self.workflow = match id {
            "security-audit" => WorkflowGraph::security_audit_template(),
            _ => WorkflowGraph::default_template(),
        };
        save_json_config("workflow.json", &self.workflow);
        self.status_toast = format!("Şablon uygulandı: {id}");
    }

    pub fn add_skill_node(&mut self, title: String, source: String, content: String) {
        let id = format!("skill-{}", chrono::Utc::now().timestamp_millis());
        let offset = (self.workflow.nodes.len() % 5) as f32 * 36.0;
        self.workflow.nodes.push(WorkflowNode {
            id,
            title,
            kind: WorkflowNodeKind::Skill,
            x: 560.0 + offset,
            y: 220.0 + offset,
            vendor: None,
            custom_provider_id: None,
            model: String::new(),
            effort: EffortLevel::Medium,
            system_prompt: content,
            skill_source: source,
        });
        save_json_config("workflow.json", &self.workflow);
        self.status_toast = "Skill düğümü eklendi.".to_string();
    }

    pub fn save_workflow(&mut self) {
        save_json_config("workflow.json", &self.workflow);
        self.status_toast = "Otomasyon kaydedildi.".to_string();
    }

    pub fn save_design_md(&mut self, text: String) {
        self.design_md = text;
        let dir = config_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("DESIGN.md"), &self.design_md);
        if let Some(root) = &self.workspace_root {
            let _ = fs::write(root.join("DESIGN.md"), &self.design_md);
        }
        self.status_toast = if self.design_md.trim().is_empty() {
            "DESIGN.md temizlendi.".to_string()
        } else {
            "DESIGN.md kaydedildi ve tüm ajanlara uygulanacak.".to_string()
        };
    }

    /// Extra system-prompt text: DESIGN.md rules plus the skills the user ticked.
    pub fn design_prompt_block(&self) -> Option<String> {
        let mut out = String::new();
        let trimmed = self.design_md.trim();
        if !trimmed.is_empty() {
            out.push_str(&format!(
                "\n\n[DESIGN.md — ZORUNLU TASARIM KURALLARI]\nTüm arayüz ve tasarım çıktılarında aşağıdaki kurallara birebir uy:\n{trimmed}\n[/DESIGN.md]"
            ));
        }
        if let Some(sk) = crate::skills::prompt_block(&self.skills, &self.selected_skills) {
            out.push_str(&sk);
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    pub fn reload_skills(&mut self) {
        self.skills = crate::skills::list_installed();
        self.external_skills = crate::skills::discover_external(&self.skills);
        let known = self.skills.clone();
        self.selected_skills
            .retain(|n| known.iter().any(|s| &s.name == n));
    }

    pub fn toggle_skill(&mut self, name: &str) {
        if let Some(i) = self.selected_skills.iter().position(|n| n == name) {
            self.selected_skills.remove(i);
        } else {
            self.selected_skills.push(name.to_string());
        }
        save_json_config("skills_selected.json", &self.selected_skills);
    }

    /// Import a skill folder or SKILL.md and select it.
    pub fn import_skill(&mut self, path: &std::path::Path) {
        match crate::skills::import(path) {
            Ok(skill) => {
                self.reload_skills();
                if !self.selected_skills.contains(&skill.name) {
                    self.selected_skills.push(skill.name.clone());
                    save_json_config("skills_selected.json", &self.selected_skills);
                }
                self.status_toast = format!("Skill eklendi: {}", skill.name);
            }
            Err(e) => self.status_toast = format!("Skill eklenemedi: {e}"),
        }
    }

    pub fn set_theme(&mut self, id: &str) {
        self.theme_id = id.to_string();
        self.custom_accent = None;
        self.ui_custom.custom_window = None;
        self.ui_custom.custom_sidebar = None;
        self.ui_custom.custom_pane = None;
        save_json_config("theme.json", &self.theme_id);
        save_json_config("ui_custom.json", &self.ui_custom);
        self.status_toast = format!("Tema: {id}");
    }

    pub fn set_custom_accent(&mut self, hex: u32) {
        self.custom_accent = Some(hex);
        save_json_config("custom_accent.json", &hex);
        self.status_toast = format!("Özel vurgu rengi: #{hex:06x}");
    }

    pub fn save_ui_custom(&mut self) {
        save_json_config("ui_custom.json", &self.ui_custom);
        self.status_toast = "Arayüz tasarımı kaydedildi.".to_string();
    }

    pub fn reset_ui_custom(&mut self) {
        self.ui_custom = crate::ui::theme::UiCustomization::default();
        self.custom_accent = None;
        save_json_config("ui_custom.json", &self.ui_custom);
        let _ = fs::remove_file(config_dir().join("custom_accent.json"));
        self.status_toast = "Arayüz tasarımı sıfırlandı.".to_string();
    }

    pub fn set_lang(&mut self, lang: &str) {
        self.lang = if lang == "en" {
            "en".to_string()
        } else {
            "tr".to_string()
        };
        save_json_config("lang.json", &self.lang);
        self.status_toast = if self.lang == "en" {
            "Language: English".to_string()
        } else {
            "Dil: Türkçe".to_string()
        };
    }

    pub fn toggle_transparency(&mut self) -> bool {
        self.transparency_enabled = !self.transparency_enabled;
        save_json_config("transparency.json", &self.transparency_enabled);
        self.status_toast = if self.transparency_enabled {
            "Saydamlık açıldı.".to_string()
        } else {
            "Saydamlık kapatıldı.".to_string()
        };
        self.transparency_enabled
    }

    pub fn refresh_git(&mut self) {
        let root = self
            .workspace_root
            .clone()
            .or_else(|| std::env::current_dir().ok());
        if let Some(dir) = root {
            self.git = crate::git::read_snapshot(&dir);
            if let Some(sel) = &self.selected_git_file {
                if let Some(ch) = self.git.changes.iter().find(|c| &c.path == sel) {
                    self.git_diff_text = crate::git::git_diff(&dir, &ch.path, ch.staged);
                } else {
                    self.git_diff_text.clear();
                }
            } else if let Some(first) = self.git.changes.first() {
                self.selected_git_file = Some(first.path.clone());
                self.git_diff_text = crate::git::git_diff(&dir, &first.path, first.staged);
            }
        }
    }

    pub fn git_root(&self) -> Option<PathBuf> {
        self.workspace_root
            .clone()
            .or_else(|| std::env::current_dir().ok())
    }

    pub fn stop_run(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(h) = self.active_run_task.take() {
            h.abort();
        }
        if let Some(h) = self.active_bridge_task.take() {
            h.abort();
        }
        self.streaming_reply = None;
        self.run_started_at = None;
        self.phase = PipelinePhase::Cancelled;
        self.status_toast = "Durduruldu.".to_string();
    }

    pub fn apply_all_patches(&mut self) {
        let Some(root) = self.workspace_root.clone() else {
            self.status_toast = "Önce çalışma alanı klasörü seç.".to_string();
            return;
        };
        if self.pending_patches.is_empty() {
            self.status_toast = "Uygulanacak değişiklik yok.".to_string();
            return;
        }
        let mut applied = 0usize;
        let mut errors: Vec<String> = Vec::new();
        let patches = std::mem::take(&mut self.pending_patches);
        for patch in patches {
            let id = self.next_checkpoint;
            self.next_checkpoint += 1;
            match crate::checkpoint::Checkpoint::apply(&root, &patch.target_file, &patch.content, id)
            {
                Ok(cp) => {
                    self.checkpoints.push(cp);
                    applied += 1;
                }
                Err(e) => errors.push(format!("{}: {e}", patch.target_file)),
            }
        }
        if errors.is_empty() {
            self.status_toast = format!("{applied} dosya diske uygulandı.");
        } else {
            self.status_toast = format!("{applied} uygulandı, {} hata.", errors.len());
            self.messages.push(AgentMessage::new(
                "Sistem",
                None,
                None,
                "Kullanıcı",
                MessageKind::SystemNotice,
                0,
                format!("Uygulama hataları:\n{}", errors.join("\n")),
            ));
        }
    }
}

pub fn config_dir() -> PathBuf {
    let base = user_home_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(".synapse-ide")
}

pub fn load_json_config<T: DeserializeOwned>(name: &str) -> Option<T> {
    let path = config_dir().join(name);
    let data = fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

pub fn save_json_config<T: Serialize>(name: &str, value: &T) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(value) {
        let _ = fs::write(dir.join(name), json);
    }
}

pub fn refresh_git_bg(shared: SharedState, rt: &tokio::runtime::Handle) {
    let root = {
        let Ok(mut s) = shared.lock() else { return };
        s.git_loading = true;
        s.git_root()
    };
    let Some(dir) = root else {
        if let Ok(mut s) = shared.lock() {
            s.git_loading = false;
        }
        return;
    };
    rt.spawn_blocking(move || {
        let snap = crate::git::read_snapshot(&dir);
        let sel = {
            let Ok(s) = shared.lock() else { return };
            s.selected_git_file.clone()
        };
        let (next_sel, diff_text) = if let Some(sel_path) = sel {
            if let Some(ch) = snap.changes.iter().find(|c| c.path == sel_path) {
                (Some(sel_path), crate::git::git_diff(&dir, &ch.path, ch.staged))
            } else if let Some(first) = snap.changes.first() {
                (
                    Some(first.path.clone()),
                    crate::git::git_diff(&dir, &first.path, first.staged),
                )
            } else {
                (None, String::new())
            }
        } else if let Some(first) = snap.changes.first() {
            (
                Some(first.path.clone()),
                crate::git::git_diff(&dir, &first.path, first.staged),
            )
        } else {
            (None, String::new())
        };
        let gh_user_for_avatar = if snap.gh_authed && !snap.gh_user.is_empty() {
            Some(snap.gh_user.clone())
        } else {
            None
        };
        if let Ok(mut s) = shared.lock() {
            s.git = snap;
            s.git_loading = false;
            s.selected_git_file = next_sel;
            s.git_diff_text = diff_text;
        }
        if let Some(user) = gh_user_for_avatar {
            let cached = config_dir().join(format!("gh_avatar_{user}.png"));
            if cached.is_file() {
                if let Ok(mut s) = shared.lock() {
                    s.gh_avatar_path = Some(cached);
                }
            } else {
                let shared_av = shared.clone();
                tokio::spawn(async move {
                    let url = format!("https://github.com/{user}.png?size=64");
                    if let Ok(resp) = reqwest::get(&url).await {
                        if resp.status().is_success() {
                            if let Ok(bytes) = resp.bytes().await {
                                let _ = fs::create_dir_all(config_dir());
                                if fs::write(&cached, &bytes).is_ok() {
                                    if let Ok(mut s) = shared_av.lock() {
                                        s.gh_avatar_path = Some(cached);
                                    }
                                }
                            }
                        }
                    }
                });
            }
        }
    });
}

/// Re-read each CLI's current model list in the background (at most once per 60 s).
pub fn refresh_models_bg(shared: SharedState, rt: &tokio::runtime::Handle) {
    {
        let mut s = shared.lock().unwrap();
        if matches!(s.models_fetched_at, Some(t) if t.elapsed() < std::time::Duration::from_secs(60)) {
            return;
        }
        s.models_fetched_at = Some(std::time::Instant::now());
    }
    rt.spawn(async move {
        let catalog = crate::models::fetch_all().await;
        if let Ok(mut s) = shared.lock() {
            s.model_catalog = catalog;
        }
    });
}

pub fn refresh_subscriptions_bg(shared: SharedState, rt: &tokio::runtime::Handle) {
    rt.spawn(async move {
        let accounts_snapshot = shared.lock().unwrap().accounts.clone();
        let mut updated = Vec::with_capacity(accounts_snapshot.len());
        for acc in accounts_snapshot {
            let state = check_subscription_status(acc.vendor).await;
            let mut next = acc;
            next.state = state;
            updated.push(next);
        }
        let update = check_github_release().await;
        if let Ok(mut s) = shared.lock() {
            s.accounts = updated;
            sync_quotas_from_local_clis(&mut s.quotas);
            s.update_info = update;
        }
    });
}

/// After a terminal login/install/logout was launched, re-check one vendor every 5 s
/// (up to 2 minutes) until it reaches the wanted state.
pub fn watch_vendor_auth_bg(
    shared: SharedState,
    rt: &tokio::runtime::Handle,
    vendor: SubscriptionVendor,
    reached: fn(&crate::subscriptions::ConnectionState) -> bool,
) {
    rt.spawn(async move {
        for _ in 0..24 {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let state = check_subscription_status(vendor).await;
            let done = reached(&state);
            if let Ok(mut s) = shared.lock() {
                if let Some(acc) = s.accounts.iter_mut().find(|a| a.vendor == vendor) {
                    acc.state = state;
                }
            }
            if done {
                break;
            }
        }
    });
}

fn spawn_event_bridge(
    shared: SharedState,
    mut rx: mpsc::UnboundedReceiver<OrchestratorEvent>,
    rt: &tokio::runtime::Handle,
) -> tokio::task::JoinHandle<()> {
    rt.spawn(async move {
        while let Some(ev) = rx.recv().await {
            let Ok(mut s) = shared.lock() else { break };
            match ev {
                OrchestratorEvent::PhaseChanged(p) => {
                    s.phase = p;
                    if !p.is_running() {
                        s.streaming_reply = None;
                        s.run_started_at = None;
                        s.cancel_tx = None;
                    }
                }
                OrchestratorEvent::Message(mut m) => {
                    let prev_acts = s
                        .streaming_reply
                        .take()
                        .map(|sr| sr.activities)
                        .unwrap_or_default();
                    if m.activities.is_empty() && m.kind != MessageKind::Goal {
                        m.activities = prev_acts;
                    }
                    let is_dup_goal = m.kind == MessageKind::Goal
                        && s.messages
                            .last()
                            .is_some_and(|prev| prev.kind == MessageKind::Goal && prev.content == m.content);
                    if !is_dup_goal {
                        s.messages.push(m);
                        s.persist_current_session();
                    }
                }
                OrchestratorEvent::StreamStart {
                    from_label,
                    from_vendor,
                    model,
                } => {
                    s.streaming_reply = Some(StreamingReply {
                        from_label,
                        from_vendor,
                        model,
                        content: String::new(),
                        activities: Vec::new(),
                    });
                }
                OrchestratorEvent::StreamChunk(chunk) => {
                    if let Some(sr) = &mut s.streaming_reply {
                        sr.content.push_str(&chunk);
                    }
                }
                OrchestratorEvent::StreamActivity(line) => {
                    if let Some(sr) = &mut s.streaming_reply {
                        if sr.activities.last().map(String::as_str) != Some(line.as_str()) {
                            sr.activities.push(line);
                            if sr.activities.len() > 24 {
                                let drain = sr.activities.len() - 24;
                                sr.activities.drain(0..drain);
                            }
                        }
                    }
                }
                OrchestratorEvent::StreamResetText => {
                    if let Some(sr) = &mut s.streaming_reply {
                        sr.content.clear();
                    }
                }
                OrchestratorEvent::StreamClear => s.streaming_reply = None,
                OrchestratorEvent::PlanDraftUpdated(draft) => {
                    s.plan_draft = Some(draft);
                    s.phase = PipelinePhase::AwaitingPlanApproval;
                }
                OrchestratorEvent::PatchReady(patch) => {
                    if let Some(pos) = s
                        .pending_patches
                        .iter()
                        .position(|p| p.target_file == patch.target_file)
                    {
                        s.pending_patches[pos] = patch.clone();
                    } else {
                        s.pending_patches.push(patch.clone());
                    }
                    s.latest_patch = Some(patch);
                }
                OrchestratorEvent::Error(err) => {
                    s.streaming_reply = None;
                    s.messages.push(AgentMessage::new(
                        "Sistem",
                        None,
                        None,
                        "Kullanıcı",
                        MessageKind::SystemNotice,
                        0,
                        err,
                    ));
                    s.phase = PipelinePhase::Failed;
                    s.cancel_tx = None;
                    s.persist_current_session();
                }
            }
        }
    })
}

pub fn dispatch_chat_prompt(shared: SharedState, prompt: String, rt: &tokio::runtime::Handle) {
    let mut prompt = prompt.trim().to_string();
    let drained_attachments: Vec<ChatAttachment> = {
        let Ok(mut s) = shared.lock() else { return };
        std::mem::take(&mut s.pending_attachments)
    };
    if prompt.is_empty() && drained_attachments.is_empty() {
        return;
    }
    if prompt.is_empty() {
        prompt = "Ekli görsel/dosyayı incele.".to_string();
    }
    if !drained_attachments.is_empty() {
        let mut attach_block = String::from("\n\n---\nEkli Dosyalar / Görseller:\n");
        for att in &drained_attachments {
            if att.is_image {
                attach_block.push_str(&format!("- [Görsel] `{}` → `{}`\n", att.name, att.path));
            } else {
                attach_block.push_str(&format!("- [Dosya] `{}` → `{}`\n", att.name, att.path));
                if let Ok(raw) = fs::read_to_string(&att.path) {
                    let snippet = if raw.chars().count() > 20_000 {
                        let mut cut: String = raw.chars().take(20_000).collect();
                        cut.push_str("\n... [kısaltıldı]");
                        cut
                    } else {
                        raw
                    };
                    attach_block.push_str(&format!("```\n{}\n```\n", snippet));
                }
            }
        }
        prompt.push_str(&attach_block);
    }

    let (
        council_mode,
        mode,
        permission_mode,
        effort,
        direct_vendor,
        direct_custom_id,
        direct_model,
        max_rounds,
        council,
        custom_providers,
        exec_cmds,
        workspace_root,
        history,
        active_template,
        planner_turns,
        design_block,
        cancel_rx,
    ) = {
        let Ok(mut s) = shared.lock() else { return };
        if s.phase.is_running() {
            return;
        }
        let target_label = if s.council_mode {
            s.council
                .first()
                .map(|c| c.role_title.clone())
                .unwrap_or_else(|| "Konsey".to_string())
        } else {
            format!("{} ({})", s.direct_vendor.title(), s.direct_model)
        };
        let turn = s.planner_turns + 1;
        s.messages.push(AgentMessage::new(
            "Sen",
            None,
            None,
            &target_label,
            MessageKind::Goal,
            turn,
            prompt.clone(),
        ));
        s.persist_current_session();
        let (ctx, crx) = watch::channel(false);
        s.cancel_tx = Some(ctx);
        s.run_started_at = Some(std::time::Instant::now());
        if s.council_mode {
            s.planner_turns += 1;
        }
        let history = s.messages.clone();
        let design_block = s.design_prompt_block();
        (
            s.council_mode,
            s.mode,
            s.permission_mode,
            s.effort,
            s.direct_vendor,
            s.direct_custom_id.clone(),
            s.direct_model.clone(),
            s.max_rounds,
            s.council.clone(),
            s.custom_providers.clone(),
            s.exec_cmds_map(),
            s.workspace_root.clone(),
            history,
            s.active_template.clone(),
            s.planner_turns,
            design_block,
            crx,
        )
    };

    let (tx, rx) = mpsc::unbounded_channel();
    let bridge_h = spawn_event_bridge(shared.clone(), rx, rt);
    let run_h = rt.spawn(async move {
        let cfg = RunConfig {
            workspace_root,
            active_file_rel: None,
            active_file_content: String::new(),
            max_rounds,
            mode,
            permission_mode,
            effort,
            council: council.clone(),
            exec_cmds,
            custom_providers: custom_providers.clone(),
        };
        if council_mode {
            let full_prompt = match design_block {
                Some(ref d) => format!("{prompt}{d}"),
                None => prompt,
            };
            run_planner_turn(full_prompt, history, planner_turns, cfg, tx, cancel_rx).await;
        } else {
            let mut system_prompt = if active_template != "default" {
                council
                    .first()
                    .map(|c| c.system_prompt.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            if let Some(d) = design_block {
                system_prompt.push_str(&d);
            }
            run_single_model_turn(
                prompt,
                direct_vendor,
                direct_custom_id,
                direct_model,
                system_prompt,
                history,
                cfg,
                tx,
                cancel_rx,
            )
            .await;
        }
    });
    if let Ok(mut s) = shared.lock() {
        if let Some(prev) = s.active_run_task.replace(run_h) {
            prev.abort();
        }
        if let Some(prev) = s.active_bridge_task.replace(bridge_h) {
            prev.abort();
        }
    }
}

pub fn dispatch_approve_council(shared: SharedState, rt: &tokio::runtime::Handle) {
    let (mode, permission_mode, effort, max_rounds, council, custom_providers, exec_cmds, workspace_root, plan, cancel_rx) = {
        let Ok(mut s) = shared.lock() else { return };
        let Some(plan) = s.plan_draft.clone() else {
            return;
        };
        let (ctx, crx) = watch::channel(false);
        s.cancel_tx = Some(ctx);
        s.run_started_at = Some(std::time::Instant::now());
        (
            s.mode,
            s.permission_mode,
            s.effort,
            s.max_rounds,
            s.council.clone(),
            s.custom_providers.clone(),
            s.exec_cmds_map(),
            s.workspace_root.clone(),
            plan,
            crx,
        )
    };

    let (tx, rx) = mpsc::unbounded_channel();
    let bridge_h = spawn_event_bridge(shared.clone(), rx, rt);
    let run_h = rt.spawn(async move {
        let cfg = RunConfig {
            workspace_root,
            active_file_rel: None,
            active_file_content: String::new(),
            max_rounds,
            mode,
            permission_mode,
            effort,
            council,
            exec_cmds,
            custom_providers,
        };
        run_approved_council(plan, cfg, tx, cancel_rx).await;
    });
    if let Ok(mut s) = shared.lock() {
        if let Some(prev) = s.active_run_task.replace(run_h) {
            prev.abort();
        }
        if let Some(prev) = s.active_bridge_task.replace(bridge_h) {
            prev.abort();
        }
    }
}

pub fn dispatch_run_workflow(shared: SharedState, prompt: String, rt: &tokio::runtime::Handle) {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return;
    }
    let (graph, cfg, cancel_rx) = {
        let Ok(mut s) = shared.lock() else { return };
        let (ctx, crx) = watch::channel(false);
        s.cancel_tx = Some(ctx);
        s.run_started_at = Some(std::time::Instant::now());
        s.workflow_states.clear();
        let cfg = RunConfig {
            workspace_root: s.workspace_root.clone(),
            active_file_rel: None,
            active_file_content: String::new(),
            max_rounds: s.max_rounds,
            mode: s.mode,
            permission_mode: s.permission_mode,
            effort: s.effort,
            council: s.council.clone(),
            exec_cmds: s.exec_cmds_map(),
            custom_providers: s.custom_providers.clone(),
        };
        (s.workflow.clone(), cfg, crx)
    };

    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    let (node_tx, mut node_rx) = mpsc::unbounded_channel::<NodeRunStatus>();
    let shared_nodes = shared.clone();
    rt.spawn(async move {
        while let Some(st) = node_rx.recv().await {
            if let Ok(mut s) = shared_nodes.lock() {
                s.workflow_states.insert(st.node_id.clone(), st);
            }
        }
    });
    let bridge_h = spawn_event_bridge(shared.clone(), ev_rx, rt);
    let run_h = rt.spawn(async move {
        run_workflow(graph, prompt, cfg, ev_tx, node_tx, cancel_rx).await;
    });
    if let Ok(mut s) = shared.lock() {
        if let Some(prev) = s.active_run_task.replace(run_h) {
            prev.abort();
        }
        if let Some(prev) = s.active_bridge_task.replace(bridge_h) {
            prev.abort();
        }
    }
}
