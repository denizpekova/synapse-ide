use crate::orchestrator::{run_approved_council, run_planner_turn, run_single_model_turn};
use crate::protocol::{
    AgentMessage, ChatSession, ChatSessionSummary, CouncilStep, CustomLlmProvider, EffortLevel,
    MessageKind, OrchestratorEvent, PipelinePhase, ProposedPatch, ProviderMode, RunConfig,
    StreamingReply, UserAccount,
};
use crate::providers::{fetch_custom_provider_models, test_custom_provider};
use crate::quota::{load_quotas, save_quotas, sync_quotas_from_local_clis, VendorQuota};
use crate::subscriptions::{
    check_subscription_status, launch_terminal_command, test_connection_ping, user_home_dir,
    ConnectionState, SubscriptionAccount, SubscriptionVendor,
};
use crate::updater::{check_github_release, download_and_launch_installer, UpdateInfo};
use crate::workflow::{run_workflow, NodeRunStatus, WorkflowGraph};
use axum::{
    extract::State,
    response::Html,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, watch};

const INDEX_HTML: &str = include_str!("../ui/index.html");

pub struct AppState {
    checkpoints: Vec<crate::checkpoint::Checkpoint>,
    next_checkpoint: u64,
    theme: String,
    pub workspace_root: Option<PathBuf>,
    pub files: Vec<String>,
    pub active_file: Option<String>,
    pub editor_content: String,
    pub mode: ProviderMode,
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
    pub sessions: Vec<ChatSession>,
    pub current_session_id: Option<String>,
    pub accounts: Vec<SubscriptionAccount>,
    pub custom_providers: Vec<CustomLlmProvider>,
    pub quotas: Vec<VendorQuota>,
    pub council: Vec<CouncilStep>,
    pub active_template: String,
    pub workflow: WorkflowGraph,
    pub workflow_states: HashMap<String, NodeRunStatus>,
    pub user: UserAccount,
    pub update_info: UpdateInfo,
    pub status_toast: String,
    pub cancel_tx: Option<watch::Sender<bool>>,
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
        let workflow = load_json_config("workflow.json").unwrap_or_else(WorkflowGraph::default_template);
        let quotas = load_quotas();

        Self {
            workspace_root: None,
            files: Vec::new(),
            active_file: None,
            editor_content: String::new(),
            mode: ProviderMode::DemoSimulation,
            council_mode: true,
            effort: EffortLevel::Medium,
            direct_vendor: SubscriptionVendor::ClaudeCode,
            direct_custom_id: None,
            direct_model: "claude-opus-5-5".to_string(),
            max_rounds: 3,
            phase: PipelinePhase::Idle,
            planner_turns: 0,
            plan_draft: None,
            messages: Vec::new(),
            streaming_reply: None,
            checkpoints: Vec::new(),
            next_checkpoint: 1,
            theme: load_json_config("theme.json").unwrap_or_else(|| "iris".into()),
            latest_patch: None,
            sessions,
            current_session_id: None,
            accounts,
            custom_providers,
            quotas,
            council,
            active_template: "default".to_string(),
            workflow,
            workflow_states: HashMap::new(),
            user,
            update_info: UpdateInfo::default(),
            status_toast: "Hazır".to_string(),
            cancel_tx: None,
        }
    }

    fn exec_cmds_map(&self) -> HashMap<SubscriptionVendor, String> {
        self.accounts
            .iter()
            .map(|a| (a.vendor, a.exec_cmd.clone()))
            .collect()
    }

    fn persist_current_session(&mut self) {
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

        let owner = if self.user.signed_in {
            Some(self.user.username.clone())
        } else {
            None
        };

        let snapshot = ChatSession {
            id: id.clone(),
            title,
            updated_at: now,
            owner,
            council_mode: self.council_mode,
            messages: self.messages.clone(),
            plan_draft: self.plan_draft.clone(),
            latest_patch: self.latest_patch.clone(),
        };

        self.sessions.retain(|s| s.id != id);
        self.sessions.insert(0, snapshot);
        if self.sessions.len() > 50 {
            self.sessions.truncate(50);
        }
        save_json_config("history.json", &self.sessions);
    }
}

pub type SharedState = Arc<Mutex<AppState>>;

#[derive(Serialize)]
struct StateSnapshot {
    theme: String,
    checkpoint: Option<(u64, String)>,
    workspace_root: Option<String>,
    workspace_name: Option<String>,
    files: Vec<String>,
    active_file: Option<String>,
    editor_content: String,
    mode: ProviderMode,
    council_mode: bool,
    effort: EffortLevel,
    direct_vendor: SubscriptionVendor,
    direct_custom_id: Option<String>,
    direct_model: String,
    max_rounds: u32,
    phase: PipelinePhase,
    phase_label: String,
    is_running: bool,
    can_approve_plan: bool,
    messages: Vec<AgentMessage>,
    streaming_reply: Option<StreamingReply>,
    latest_patch: Option<ProposedPatch>,
    sessions: Vec<ChatSessionSummary>,
    current_session_id: Option<String>,
    accounts: Vec<SubscriptionAccount>,
    custom_providers: Vec<CustomLlmProvider>,
    quotas: Vec<VendorQuota>,
    council: Vec<CouncilStep>,
    active_template: String,
    workflow: WorkflowGraph,
    workflow_states: HashMap<String, NodeRunStatus>,
    user: UserAccount,
    update_info: UpdateInfo,
    status_toast: String,
}

#[derive(Deserialize)]
struct OpenFileReq {
    rel_path: String,
}

#[derive(Deserialize)]
struct SaveFileReq {
    rel_path: String,
    content: String,
}

#[derive(Deserialize)]
struct SendMsgReq {
    goal: String,
    mode: ProviderMode,
    council_mode: bool,
    effort: EffortLevel,
    direct_vendor: SubscriptionVendor,
    direct_custom_id: Option<String>,
    direct_model: String,
    max_rounds: u32,
}

#[derive(Deserialize)]
struct ModeSetReq {
    council_mode: bool,
    effort: Option<EffortLevel>,
    direct_vendor: Option<SubscriptionVendor>,
    direct_custom_id: Option<String>,
    direct_model: Option<String>,
}

#[derive(Deserialize)]
struct AddCustomProviderReq {
    name: String,
    base_url: String,
    api_key: String,
    models_csv: String,
}

#[derive(Deserialize)]
struct IdReq {
    id: String,
}

#[derive(Deserialize)]
struct FetchModelsReq {
    base_url: String,
    api_key: String,
}

#[derive(Serialize)]
struct FetchModelsResp {
    ok: bool,
    models: Vec<String>,
    message: String,
}

#[derive(Deserialize)]
struct ApproveReq {
    mode: ProviderMode,
    max_rounds: u32,
}

#[derive(Deserialize)]
struct VendorReq {
    vendor: SubscriptionVendor,
}

#[derive(Deserialize)]
struct UpdateCmdReq {
    vendor: SubscriptionVendor,
    exec_cmd: String,
    login_cmd: String,
}

#[derive(Deserialize)]
struct AuthReq {
    username: String,
    email: String,
}

#[derive(Deserialize)]
struct QuotaCalibrateReq {
    vendor: SubscriptionVendor,
    window_5h_used_pct: f32,
    weekly_used_pct: f32,
    plan_tier: Option<String>,
}

#[derive(Serialize)]
struct OkResp {
    ok: bool,
    message: String,
}

pub async fn start_local_server(shared: SharedState) -> u16 {
    trigger_refresh_all(shared.clone());
    trigger_update_check(shared.clone());

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/api/state", get(get_state))
        .route("/api/workspace/pick", post(pick_workspace))
        .route("/api/workspace/close", post(close_workspace))
        .route("/api/file/open", post(open_file))
        .route("/api/file/save", post(save_file))
        .route("/api/file/attach", post(attach_files))
        .route("/api/pipeline/start", post(send_planner_message))
        .route("/api/pipeline/approve", post(approve_and_dispatch))
        .route("/api/mode/set", post(set_chat_mode))
        .route("/api/pipeline/stop", post(stop_pipeline))
        .route("/api/pipeline/clear", post(clear_pipeline))
        .route("/api/history/load", post(load_history_session))
        .route("/api/history/delete", post(delete_history_session))
        .route("/api/patch/undo", post(undo_patch))
        .route("/api/theme", post(set_theme))
        .route("/api/patch/apply", post(apply_patch))
        .route("/api/council/update", post(update_council))
        .route("/api/council/reset", post(reset_council))
        .route("/api/council/template", post(apply_council_template))
        .route("/api/account/signin", post(account_signin))
        .route("/api/account/signout", post(account_signout))
        .route("/api/subscriptions/refresh", post(refresh_subscriptions))
        .route("/api/subscriptions/login", post(login_subscription))
        .route("/api/subscriptions/logout", post(logout_subscription))
        .route("/api/subscriptions/install", post(install_subscription))
        .route("/api/subscriptions/ping", post(ping_subscription))
        .route("/api/subscriptions/update", post(update_subscription_cmds))
        .route("/api/quota/calibrate", post(calibrate_quota))
        .route("/api/quota/reset", post(reset_quota))
        .route("/api/quota/sync", post(sync_quota_api))
        .route("/api/custom-providers/add", post(add_custom_provider))
        .route("/api/custom-providers/delete", post(delete_custom_provider))
        .route("/api/custom-providers/test", post(test_custom_provider_api))
        .route("/api/custom-providers/fetch-models", post(fetch_models_api))
        .route("/api/update/check", post(check_update_api))
        .route("/api/update/install", post(install_update_api))
        .route("/api/workflow/save", post(save_workflow_api))
        .route("/api/workflow/reset", post(reset_workflow_api))
        .route("/api/workflow/template", post(apply_workflow_template_api))
        .route("/api/workflow/run", post(run_workflow_api))
        .route("/api/skill/load", post(load_skill_api))
        .route("/api/skill/pick", post(pick_skill_file_api))
        .with_state(shared);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Yerel sunucu port bağlanamadı");
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    port
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn get_state(State(shared): State<SharedState>) -> Json<StateSnapshot> {
    let s = shared.lock().unwrap();
    let workspace_name = s
        .workspace_root
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string());

    Json(StateSnapshot {
        workspace_root: s.workspace_root.as_ref().map(|p| p.display().to_string()),
        workspace_name,
        files: s.files.clone(),
        active_file: s.active_file.clone(),
        editor_content: s.editor_content.clone(),
        mode: s.mode,
        council_mode: s.council_mode,
        effort: s.effort,
        direct_vendor: s.direct_vendor,
        direct_custom_id: s.direct_custom_id.clone(),
        direct_model: s.direct_model.clone(),
        max_rounds: s.max_rounds,
        phase: s.phase,
        phase_label: s.phase.label().to_string(),
        is_running: s.phase.is_running(),
        can_approve_plan: s.council_mode
            && s.phase == PipelinePhase::AwaitingPlanApproval
            && s.plan_draft.is_some(),
        messages: s.messages.clone(),
        streaming_reply: s.streaming_reply.clone(),
        theme: s.theme.clone(),
        checkpoint: s.checkpoints.last().map(|c| (c.id, c.file.clone())),
        latest_patch: s.latest_patch.clone(),
        sessions: s
            .sessions
            .iter()
            .map(|c| ChatSessionSummary {
                id: c.id.clone(),
                title: c.title.clone(),
                updated_at: c.updated_at.clone(),
                message_count: c.messages.len(),
            })
            .collect(),
        current_session_id: s.current_session_id.clone(),
        accounts: s.accounts.clone(),
        custom_providers: s.custom_providers.clone(),
        quotas: s.quotas.clone(),
        council: s.council.clone(),
        active_template: s.active_template.clone(),
        workflow: s.workflow.clone(),
        workflow_states: s.workflow_states.clone(),
        user: s.user.clone(),
        update_info: s.update_info.clone(),
        status_toast: s.status_toast.clone(),
    })
}

async fn pick_workspace(State(shared): State<SharedState>) -> Json<OkResp> {
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Çalışma Alanı Klasörü Seç")
            .pick_folder()
    })
    .await
    .ok()
    .flatten();

    let Some(folder) = picked else {
        return Json(OkResp {
            ok: false,
            message: "Klasör seçilmedi.".to_string(),
        });
    };

    let files = scan_workspace_rel(&folder, 3);
    let mut s = shared.lock().unwrap();
    if s.workspace_root.as_ref() != Some(&folder) {
        s.checkpoints.clear();
        s.latest_patch = None;
    }
    s.workspace_root = Some(folder.clone());
    s.files = files;
    s.active_file = None;
    s.editor_content.clear();
    s.status_toast = format!("Çalışma alanı açıldı: {}", folder.display());
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn close_workspace(State(shared): State<SharedState>) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    s.workspace_root = None;
    s.checkpoints.clear();
    s.latest_patch = None;
    s.files.clear();
    s.active_file = None;
    s.editor_content.clear();
    s.status_toast = "Çalışma alanı kapatıldı.".to_string();
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn open_file(
    State(shared): State<SharedState>,
    Json(req): Json<OpenFileReq>,
) -> Json<OkResp> {
    let full = {
        let s = shared.lock().unwrap();
        let Some(root) = &s.workspace_root else {
            return Json(OkResp {
                ok: false,
                message: "Önce bir çalışma alanı seç.".to_string(),
            });
        };
        root.join(&req.rel_path)
    };
    match fs::read_to_string(&full) {
        Ok(content) => {
            let mut s = shared.lock().unwrap();
            s.active_file = Some(req.rel_path.clone());
            s.editor_content = content;
            s.status_toast = format!("Açıldı: {}", req.rel_path);
            Json(OkResp {
                ok: true,
                message: s.status_toast.clone(),
            })
        }
        Err(e) => Json(OkResp {
            ok: false,
            message: format!("Dosya okunamadı: {e}"),
        }),
    }
}

#[derive(Serialize)]
struct AttachedFile {
    name: String,
    path: String,
    content: String,
}

#[derive(Serialize)]
struct AttachResp {
    ok: bool,
    files: Vec<AttachedFile>,
    message: String,
}

async fn attach_files() -> Json<AttachResp> {
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Mesaja Dosya Ekle (.md, .txt, kod...)")
            .add_filter(
                "Metin & Kod",
                &[
                    "md", "txt", "rs", "js", "ts", "tsx", "jsx", "json", "toml", "yaml", "yml",
                    "py", "lua", "html", "css", "sql", "xml", "csv",
                ],
            )
            .add_filter("Tüm Dosyalar", &["*"])
            .pick_files()
    })
    .await
    .ok()
    .flatten();

    let Some(paths) = picked else {
        return Json(AttachResp {
            ok: false,
            files: Vec::new(),
            message: "Dosya seçilmedi.".to_string(),
        });
    };

    let mut files = Vec::new();
    for p in paths {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "dosya".to_string());
        match fs::read_to_string(&p) {
            Ok(raw) => {
                let content = if raw.len() > 60_000 {
                    let mut cut: String = raw.chars().take(60_000).collect();
                    cut.push_str("\n... [kısaltıldı]");
                    cut
                } else {
                    raw
                };
                files.push(AttachedFile {
                    name,
                    path: p.display().to_string(),
                    content,
                });
            }
            Err(_) => {
                files.push(AttachedFile {
                    name,
                    path: p.display().to_string(),
                    content: "[Okunamayan veya ikili dosya]".to_string(),
                });
            }
        }
    }

    let count = files.len();
    Json(AttachResp {
        ok: true,
        files,
        message: format!("{count} dosya eklendi."),
    })
}

async fn save_file(
    State(shared): State<SharedState>,
    Json(req): Json<SaveFileReq>,
) -> Json<OkResp> {
    let full = {
        let s = shared.lock().unwrap();
        let Some(root) = &s.workspace_root else {
            return Json(OkResp {
                ok: false,
                message: "Önce bir çalışma alanı seç.".to_string(),
            });
        };
        root.join(&req.rel_path)
    };
    match fs::write(&full, &req.content) {
        Ok(()) => {
            let mut s = shared.lock().unwrap();
            s.editor_content = req.content;
            s.status_toast = format!("Kaydedildi: {}", req.rel_path);
            Json(OkResp {
                ok: true,
                message: s.status_toast.clone(),
            })
        }
        Err(e) => Json(OkResp {
            ok: false,
            message: format!("Kaydedilemedi: {e}"),
        }),
    }
}

fn spawn_event_bridge(shared: SharedState, mut rx: mpsc::UnboundedReceiver<OrchestratorEvent>) {
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let mut s = shared.lock().unwrap();
            match ev {
                OrchestratorEvent::PhaseChanged(p) => {
                    s.phase = p;
                    if !p.is_running() {
                        s.cancel_tx = None;
                        s.streaming_reply = None;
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
                            if sr.activities.len() > 10 {
                                sr.activities.remove(0);
                            }
                        }
                    }
                }
                OrchestratorEvent::StreamClear => {
                    s.streaming_reply = None;
                }
                OrchestratorEvent::Message(msg) => {
                    if let Some(vendor) = msg.from_vendor {
                        let resp_len = msg.content.len();
                        let prev_len = s.messages.last().map(|m| m.content.len()).unwrap_or(200);
                        if let Some(q) = s.quotas.iter_mut().find(|q| q.vendor == vendor) {
                            q.record_usage(prev_len, resp_len);
                        }
                        save_quotas(&s.quotas);
                    }
                    s.messages.push(msg);
                    s.persist_current_session();
                }
                OrchestratorEvent::PatchReady(patch) => {
                    s.status_toast = format!("Yeni kod hazır: {}", patch.target_file);
                    s.latest_patch = Some(patch);
                    s.persist_current_session();
                }
                OrchestratorEvent::PlanDraftUpdated(draft) => {
                    s.plan_draft = Some(draft);
                    s.persist_current_session();
                }
                OrchestratorEvent::Error(err) => {
                    s.status_toast = err.clone();
                    s.messages.push(AgentMessage::new(
                        "Sistem",
                        None,
                        None,
                        "Kullanıcı",
                        MessageKind::SystemNotice,
                        0,
                        err,
                    ));
                }
            }
        }
    });
}

async fn set_chat_mode(
    State(shared): State<SharedState>,
    Json(req): Json<ModeSetReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    s.council_mode = req.council_mode;
    if let Some(e) = req.effort {
        s.effort = e;
    }
    if let Some(v) = req.direct_vendor {
        s.direct_vendor = v;
    }
    s.direct_custom_id = req.direct_custom_id;
    if let Some(m) = req.direct_model {
        if !m.trim().is_empty() {
            s.direct_model = m.trim().to_string();
        }
    }
    Json(OkResp {
        ok: true,
        message: if s.council_mode {
            format!("Konsey modu ({})", s.effort.as_flag())
        } else {
            format!("{} ({})", s.direct_model, s.effort.as_flag())
        },
    })
}

async fn send_planner_message(
    State(shared): State<SharedState>,
    Json(req): Json<SendMsgReq>,
) -> Json<OkResp> {
    let goal = req.goal.trim().to_string();
    if goal.is_empty() {
        return Json(OkResp {
            ok: false,
            message: "Bir mesaj yaz.".to_string(),
        });
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let (cancel_tx, cancel_rx) = watch::channel(false);

    let (cfg, history, turn_num, use_council, dv, dc, dm, single_sys) = {
        let mut s = shared.lock().unwrap();
        if s.phase.is_running() {
            return Json(OkResp {
                ok: false,
                message: "Ajan şu an yanıtlıyor...".to_string(),
            });
        }
        s.mode = req.mode;
        s.council_mode = req.council_mode;
        s.effort = req.effort;
        s.direct_vendor = req.direct_vendor;
        s.direct_custom_id = req.direct_custom_id.clone();
        s.direct_model = req.direct_model.clone();
        s.max_rounds = req.max_rounds.clamp(1, 8);
        if req.council_mode {
            s.planner_turns += 1;
            s.phase = PipelinePhase::Consulting;
        } else {
            s.phase = PipelinePhase::Responding;
        }
        s.cancel_tx = Some(cancel_tx);

        let single_sys = match s.active_template.as_str() {
            "security-audit" => "Sen kıdemli bir güvenlik denetçisisin (source-first). Mimariyi ve güven sınırlarını analiz et; injection, auth/authz, SSRF, path traversal, race condition ve secret sızıntısı açıklarını satır kanıtıyla raporla ve yanlış pozitifleri ele.",
            "quick-review" => "Sen kıdemli bir kod inceleyicisin. Değişiklikleri özetle, riskli noktaları işaretle ve minimum değişiklikle temiz refaktör öner.",
            "game-design" => "Sen kıdemli bir oyun tasarımcısısın. Temel oyun döngüsü, mekanikler, ekonomi ve MVP kapsamı üzerine net sorular sorup uygulanabilir GDD çıkar.",
            _ => "Kullanıcının mesajına doğrudan, net ve yardımcı şekilde yanıt ver. Kod yazman istenirse temiz ve çalışır kod üret.",
        }
        .to_string();

        let cfg = RunConfig {
            workspace_root: s.workspace_root.clone(),
            active_file_rel: s.active_file.clone(),
            active_file_content: s.editor_content.clone(),
            max_rounds: s.max_rounds,
            mode: s.mode,
            effort: s.effort,
            council: s.council.clone(),
            exec_cmds: s.exec_cmds_map(),
            custom_providers: s.custom_providers.clone(),
        };
        (
            cfg,
            s.messages.clone(),
            s.planner_turns,
            req.council_mode,
            req.direct_vendor,
            req.direct_custom_id,
            req.direct_model,
            single_sys,
        )
    };

    spawn_event_bridge(shared.clone(), rx);
    if use_council {
        tokio::spawn(async move {
            run_planner_turn(goal, history, turn_num, cfg, tx, cancel_rx).await;
        });
    } else {
        tokio::spawn(async move {
            run_single_model_turn(goal, dv, dc, dm, single_sys, history, cfg, tx, cancel_rx).await;
        });
    }

    Json(OkResp {
        ok: true,
        message: "Gönderildi".to_string(),
    })
}

async fn approve_and_dispatch(
    State(shared): State<SharedState>,
    Json(req): Json<ApproveReq>,
) -> Json<OkResp> {
    let (tx, rx) = mpsc::unbounded_channel();
    let (cancel_tx, cancel_rx) = watch::channel(false);

    let (cfg, approved_plan) = {
        let mut s = shared.lock().unwrap();
        if s.phase.is_running() {
            return Json(OkResp {
                ok: false,
                message: "Konsey zaten çalışıyor.".to_string(),
            });
        }
        let Some(plan) = s.plan_draft.clone() else {
            return Json(OkResp {
                ok: false,
                message: "Onaylanacak bir plan yok.".to_string(),
            });
        };
        s.mode = req.mode;
        s.max_rounds = req.max_rounds.clamp(1, 8);
        s.phase = PipelinePhase::Implementing;
        s.cancel_tx = Some(cancel_tx);
        s.status_toast = "Plan onaylandı — diğer ajanlar çalışıyor...".to_string();

        let cfg = RunConfig {
            workspace_root: s.workspace_root.clone(),
            active_file_rel: s.active_file.clone(),
            active_file_content: s.editor_content.clone(),
            max_rounds: s.max_rounds,
            mode: s.mode,
            effort: s.effort,
            council: s.council.clone(),
            exec_cmds: s.exec_cmds_map(),
            custom_providers: s.custom_providers.clone(),
        };
        (cfg, plan)
    };

    spawn_event_bridge(shared.clone(), rx);
    tokio::spawn(async move {
        run_approved_council(approved_plan, cfg, tx, cancel_rx).await;
    });

    Json(OkResp {
        ok: true,
        message: "Konseye devredildi".to_string(),
    })
}

async fn stop_pipeline(State(shared): State<SharedState>) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    if let Some(cancel) = &s.cancel_tx {
        let _ = cancel.send(true);
        s.status_toast = "Durduruluyor...".to_string();
    }
    Json(OkResp {
        ok: true,
        message: "Durduruluyor".to_string(),
    })
}

async fn clear_pipeline(State(shared): State<SharedState>) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    if !s.phase.is_running() {
        s.messages.clear();
        s.latest_patch = None;
        s.plan_draft = None;
        s.current_session_id = None;
        s.planner_turns = 0;
        s.phase = PipelinePhase::Idle;
        s.status_toast = "Yeni oturum hazır.".to_string();
    }
    Json(OkResp {
        ok: true,
        message: "Temizlendi".to_string(),
    })
}

async fn load_history_session(
    State(shared): State<SharedState>,
    Json(req): Json<IdReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    if s.phase.is_running() {
        return Json(OkResp {
            ok: false,
            message: "Önce çalışan ajanı durdur.".to_string(),
        });
    }
    let Some(found) = s.sessions.iter().find(|c| c.id == req.id).cloned() else {
        return Json(OkResp {
            ok: false,
            message: "Sohbet bulunamadı.".to_string(),
        });
    };
    s.current_session_id = Some(found.id);
    s.messages = found.messages;
    s.plan_draft = found.plan_draft;
    s.latest_patch = found.latest_patch;
    s.council_mode = found.council_mode;
    s.phase = if s.council_mode && s.plan_draft.is_some() {
        PipelinePhase::AwaitingPlanApproval
    } else {
        PipelinePhase::Idle
    };
    s.status_toast = format!("Sohbet yüklendi: {}", found.title);
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn delete_history_session(
    State(shared): State<SharedState>,
    Json(req): Json<IdReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    s.sessions.retain(|c| c.id != req.id);
    if s.current_session_id.as_deref() == Some(req.id.as_str()) {
        s.current_session_id = None;
        s.messages.clear();
        s.plan_draft = None;
        s.latest_patch = None;
        s.phase = PipelinePhase::Idle;
    }
    save_json_config("history.json", &s.sessions);
    Json(OkResp {
        ok: true,
        message: "Sohbet silindi.".to_string(),
    })
}

fn reply(ok: bool, message: impl Into<String>) -> Json<OkResp> {
    Json(OkResp {
        ok,
        message: message.into(),
    })
}

async fn set_theme(State(shared): State<SharedState>, Json(req): Json<IdReq>) -> Json<OkResp> {
    if !matches!(
        req.id.as_str(),
        "iris" | "obsidian" | "midnight" | "graphite" | "aurora"
    ) {
        return reply(false, "Tema bulunamadı.");
    }
    let mut s = shared.lock().unwrap();
    save_json_config("theme.json", &req.id);
    s.theme = req.id;
    reply(true, "Tema değişti.")
}

async fn apply_patch(
    State(shared): State<SharedState>,
    Json(_): Json<serde_json::Value>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    let Some(root) = s.workspace_root.clone() else {
        return reply(false, "Önce proje klasörünü seç.");
    };
    let Some(patch) = s.latest_patch.clone() else {
        return reply(false, "Uygulanacak değişiklik yok.");
    };
    match crate::checkpoint::Checkpoint::apply(
        &root,
        &patch.target_file,
        &patch.content,
        s.next_checkpoint,
    ) {
        Ok(point) => {
            s.next_checkpoint += 1;
            if s.checkpoints.len() >= 20 {
                s.checkpoints.remove(0);
            }
            s.checkpoints.push(point);
            s.files = scan_workspace_rel(&root, 3);
            s.active_file = Some(patch.target_file.clone());
            s.editor_content = patch.content;
            reply(true, format!("Kaydedildi · {}", patch.target_file))
        }
        Err(e) => reply(false, e.to_string()),
    }
}

async fn undo_patch(State(shared): State<SharedState>, Json(req): Json<IdReq>) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    let Some(root) = s.workspace_root.clone() else {
        return reply(false, "Önce proje klasörünü seç.");
    };
    let Some(point) = s.checkpoints.last().filter(|c| c.id.to_string() == req.id) else {
        return reply(false, "Geri alma noktası değişti.");
    };
    let file = point.file.clone();
    match point.restore(&root) {
        Ok(previous) => {
            s.checkpoints.pop();
            s.files = scan_workspace_rel(&root, 3);
            s.active_file = previous.as_ref().map(|_| file.clone());
            s.editor_content = previous.unwrap_or_default();
            reply(true, format!("Geri alındı · {file}"))
        }
        Err(e) => reply(false, e.to_string()),
    }
}

async fn update_council(
    State(shared): State<SharedState>,
    Json(steps): Json<Vec<CouncilStep>>,
) -> Json<OkResp> {
    save_json_config("council.json", &steps);
    let mut s = shared.lock().unwrap();
    s.council = steps;
    s.status_toast = "Konsey, roller ve modeller kaydedildi.".to_string();
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn reset_council(State(shared): State<SharedState>) -> Json<OkResp> {
    let def = CouncilStep::default_council();
    save_json_config("council.json", &def);
    let mut s = shared.lock().unwrap();
    s.council = def;
    s.status_toast = "Varsayılan konsey rolleri yüklendi.".to_string();
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn apply_council_template(
    State(shared): State<SharedState>,
    Json(req): Json<IdReq>,
) -> Json<OkResp> {
    let steps = CouncilStep::template_by_id(&req.id);
    save_json_config("council.json", &steps);
    let label = match req.id.as_str() {
        "security-audit" => "Güvenlik Denetimi (Cloudflare Skill)",
        "quick-review" => "Hızlı Kod İnceleme",
        "game-design" => "Oyun / Tasarım Planlama",
        _ => "Yazılım Geliştirme (Varsayılan)",
    };
    let mut s = shared.lock().unwrap();
    s.active_template = req.id.clone();
    s.council = steps;
    s.status_toast = format!("Konsey şablonu uygulandı: {label}");
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn account_signin(
    State(shared): State<SharedState>,
    Json(req): Json<AuthReq>,
) -> Json<OkResp> {
    let username = req.username.trim();
    let email = req.email.trim();
    if username.is_empty() || email.is_empty() {
        return Json(OkResp {
            ok: false,
            message: "Kullanıcı adı ve e-posta zorunlu.".to_string(),
        });
    }
    let acc = UserAccount {
        username: username.to_string(),
        email: email.to_string(),
        signed_in: true,
    };
    save_json_config("account.json", &acc);
    let mut s = shared.lock().unwrap();
    s.user = acc;
    s.status_toast = format!("Hoş geldin, {username}!");
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn account_signout(State(shared): State<SharedState>) -> Json<OkResp> {
    let acc = UserAccount::default();
    save_json_config("account.json", &acc);
    let mut s = shared.lock().unwrap();
    s.user = acc;
    s.status_toast = "Hesaptan çıkış yapıldı.".to_string();
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn refresh_subscriptions(State(shared): State<SharedState>) -> Json<OkResp> {
    trigger_refresh_all(shared);
    Json(OkResp {
        ok: true,
        message: "CLI abonelikleri taranıyor...".to_string(),
    })
}

async fn login_subscription(
    State(shared): State<SharedState>,
    Json(req): Json<VendorReq>,
) -> Json<OkResp> {
    let login_cmd = {
        let s = shared.lock().unwrap();
        s.accounts
            .iter()
            .find(|a| a.vendor == req.vendor)
            .map(|a| a.login_cmd.clone())
            .unwrap_or_else(|| req.vendor.default_login_cmd().to_string())
    };
    match launch_terminal_command("Synapse — Resmi Oturum Girişi", &login_cmd) {
        Ok(()) => {
            let mut s = shared.lock().unwrap();
            s.status_toast = format!(
                "{} için giriş terminali açıldı. Bitince 'Tümünü Tara'ya bas.",
                req.vendor.title()
            );
            Json(OkResp {
                ok: true,
                message: s.status_toast.clone(),
            })
        }
        Err(e) => Json(OkResp {
            ok: false,
            message: e,
        }),
    }
}

async fn logout_subscription(
    State(shared): State<SharedState>,
    Json(req): Json<VendorReq>,
) -> Json<OkResp> {
    let logout_cmd = req.vendor.default_logout_cmd();
    match launch_terminal_command("Synapse — Oturum Kapatma", logout_cmd) {
        Ok(()) => {
            let mut s = shared.lock().unwrap();
            s.status_toast = format!(
                "{} oturum kapatma terminali açıldı. Bitince 'Tümünü Tara'ya bas.",
                req.vendor.title()
            );
            Json(OkResp {
                ok: true,
                message: s.status_toast.clone(),
            })
        }
        Err(e) => Json(OkResp {
            ok: false,
            message: e,
        }),
    }
}

async fn install_subscription(
    State(shared): State<SharedState>,
    Json(req): Json<VendorReq>,
) -> Json<OkResp> {
    let install_cmd = req.vendor.install_cmd();
    match launch_terminal_command("Synapse — CLI Kurulumu", install_cmd) {
        Ok(()) => {
            let mut s = shared.lock().unwrap();
            s.status_toast = format!(
                "{} kurulumu terminalde başlatıldı. Bitince 'Tümünü Tara'ya bas.",
                req.vendor.title()
            );
            Json(OkResp {
                ok: true,
                message: s.status_toast.clone(),
            })
        }
        Err(e) => Json(OkResp {
            ok: false,
            message: e,
        }),
    }
}

async fn ping_subscription(
    State(shared): State<SharedState>,
    Json(req): Json<VendorReq>,
) -> Json<OkResp> {
    let exec_cmd = {
        let mut s = shared.lock().unwrap();
        if let Some(acc) = s.accounts.iter_mut().find(|a| a.vendor == req.vendor) {
            acc.last_ping = Some("Test ediliyor...".to_string());
            acc.exec_cmd.clone()
        } else {
            req.vendor.default_exec_cmd().to_string()
        }
    };

    let shared_clone = shared.clone();
    tokio::spawn(async move {
        let (ok, msg) = test_connection_ping(req.vendor, &exec_cmd).await;
        let mut s = shared_clone.lock().unwrap();
        if let Some(acc) = s.accounts.iter_mut().find(|a| a.vendor == req.vendor) {
            acc.last_ping = Some(msg.clone());
            if ok && !acc.state.is_ready() {
                acc.state = ConnectionState::Connected {
                    version: "doğrulandı".to_string(),
                };
            }
        }
        s.status_toast = format!("{}: {msg}", req.vendor.title());
    });

    Json(OkResp {
        ok: true,
        message: "Ping başlatıldı".to_string(),
    })
}

async fn update_subscription_cmds(
    State(shared): State<SharedState>,
    Json(req): Json<UpdateCmdReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    if let Some(acc) = s.accounts.iter_mut().find(|a| a.vendor == req.vendor) {
        acc.exec_cmd = req.exec_cmd;
        acc.login_cmd = req.login_cmd;
    }
    Json(OkResp {
        ok: true,
        message: "Komutlar güncellendi".to_string(),
    })
}

async fn calibrate_quota(
    State(shared): State<SharedState>,
    Json(req): Json<QuotaCalibrateReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    if let Some(q) = s.quotas.iter_mut().find(|q| q.vendor == req.vendor) {
        q.has_live_pct = true;
        q.source = "Manuel Kalibre".to_string();
        q.window_5h_used_pct = req.window_5h_used_pct.clamp(0.0, 100.0);
        q.weekly_used_pct = req.weekly_used_pct.clamp(0.0, 100.0);
        if let Some(tier) = req.plan_tier {
            if !tier.trim().is_empty() {
                q.plan_tier = tier.trim().to_string();
            }
        }
        q.last_updated = chrono::Utc::now().format("%H:%M:%S").to_string();
    }
    save_quotas(&s.quotas);
    Json(OkResp {
        ok: true,
        message: format!("{} kotası güncellendi.", req.vendor.title()),
    })
}

async fn reset_quota(
    State(shared): State<SharedState>,
    Json(req): Json<VendorReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    if let Some(q) = s.quotas.iter_mut().find(|q| q.vendor == req.vendor) {
        *q = VendorQuota::default_for(req.vendor);
    }
    save_quotas(&s.quotas);
    Json(OkResp {
        ok: true,
        message: format!("{} kotası sıfırlandı.", req.vendor.title()),
    })
}

async fn add_custom_provider(
    State(shared): State<SharedState>,
    Json(req): Json<AddCustomProviderReq>,
) -> Json<OkResp> {
    let name = req.name.trim();
    let base_url = req.base_url.trim();
    if name.is_empty() || base_url.is_empty() {
        return Json(OkResp {
            ok: false,
            message: "Sağlayıcı adı ve API URL zorunlu.".to_string(),
        });
    }
    let models: Vec<String> = req
        .models_csv
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if models.is_empty() {
        return Json(OkResp {
            ok: false,
            message: "En az bir model adı gir (virgülle ayırabilirsin).".to_string(),
        });
    }
    let id = format!("custom-{}", chrono::Utc::now().timestamp_millis());
    let prov = CustomLlmProvider {
        id,
        name: name.to_string(),
        base_url: base_url.to_string(),
        api_key: req.api_key.trim().to_string(),
        models,
    };
    let mut s = shared.lock().unwrap();
    s.custom_providers.push(prov);
    save_json_config("custom_providers.json", &s.custom_providers);
    Json(OkResp {
        ok: true,
        message: format!("{name} sağlayıcısı eklendi."),
    })
}

async fn delete_custom_provider(
    State(shared): State<SharedState>,
    Json(req): Json<IdReq>,
) -> Json<OkResp> {
    let mut s = shared.lock().unwrap();
    s.custom_providers.retain(|p| p.id != req.id);
    if s.direct_custom_id.as_deref() == Some(req.id.as_str()) {
        s.direct_custom_id = None;
    }
    save_json_config("custom_providers.json", &s.custom_providers);
    Json(OkResp {
        ok: true,
        message: "Sağlayıcı silindi.".to_string(),
    })
}

async fn test_custom_provider_api(
    State(shared): State<SharedState>,
    Json(req): Json<IdReq>,
) -> Json<OkResp> {
    let prov = {
        let s = shared.lock().unwrap();
        s.custom_providers.iter().find(|p| p.id == req.id).cloned()
    };
    let Some(p) = prov else {
        return Json(OkResp {
            ok: false,
            message: "Sağlayıcı bulunamadı.".to_string(),
        });
    };
    let (ok, msg) = test_custom_provider(&p).await;
    Json(OkResp { ok, message: msg })
}

async fn fetch_models_api(Json(req): Json<FetchModelsReq>) -> Json<FetchModelsResp> {
    match fetch_custom_provider_models(&req.base_url, &req.api_key).await {
        Ok(models) => {
            let count = models.len();
            Json(FetchModelsResp {
                ok: true,
                models,
                message: format!("{count} model çekildi."),
            })
        }
        Err(e) => Json(FetchModelsResp {
            ok: false,
            models: Vec::new(),
            message: e,
        }),
    }
}

async fn sync_quota_api(State(shared): State<SharedState>) -> Json<OkResp> {
    let shared_clone = shared.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let mut s = shared_clone.lock().unwrap();
        sync_quotas_from_local_clis(&mut s.quotas);
        save_quotas(&s.quotas);
    })
    .await;

    Json(OkResp {
        ok: true,
        message: "Yerel CLI oturum loglarından kotalar güncellendi.".to_string(),
    })
}

#[derive(Deserialize)]
struct RunWorkflowReq {
    prompt: String,
    mode: ProviderMode,
    max_rounds: u32,
}

async fn save_workflow_api(
    State(shared): State<SharedState>,
    Json(graph): Json<WorkflowGraph>,
) -> Json<OkResp> {
    save_json_config("workflow.json", &graph);
    let mut s = shared.lock().unwrap();
    s.workflow = graph;
    s.status_toast = "Otomasyon akışı kaydedildi.".to_string();
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn reset_workflow_api(State(shared): State<SharedState>) -> Json<OkResp> {
    let graph = WorkflowGraph::default_template();
    save_json_config("workflow.json", &graph);
    let mut s = shared.lock().unwrap();
    s.workflow = graph;
    s.workflow_states.clear();
    s.status_toast = "Varsayılan yönetici şablonu yüklendi.".to_string();
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn apply_workflow_template_api(
    State(shared): State<SharedState>,
    Json(req): Json<IdReq>,
) -> Json<OkResp> {
    let graph = if req.id == "security-audit" {
        WorkflowGraph::security_audit_template()
    } else {
        WorkflowGraph::default_template()
    };
    save_json_config("workflow.json", &graph);
    let mut s = shared.lock().unwrap();
    let name = graph.name.clone();
    s.workflow = graph;
    s.workflow_states.clear();
    s.status_toast = format!("Otomasyon şablonu yüklendi: {name}");
    Json(OkResp {
        ok: true,
        message: s.status_toast.clone(),
    })
}

async fn run_workflow_api(
    State(shared): State<SharedState>,
    Json(req): Json<RunWorkflowReq>,
) -> Json<OkResp> {
    let prompt = req.prompt.trim().to_string();
    if prompt.is_empty() {
        return Json(OkResp {
            ok: false,
            message: "Akışı çalıştırmak için bir görev yaz.".to_string(),
        });
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let (wf_tx, mut wf_rx) = mpsc::unbounded_channel::<NodeRunStatus>();
    let (cancel_tx, cancel_rx) = watch::channel(false);

    let (graph, cfg) = {
        let mut s = shared.lock().unwrap();
        if s.phase.is_running() {
            return Json(OkResp {
                ok: false,
                message: "Başka bir ajan veya akış çalışıyor.".to_string(),
            });
        }
        s.mode = req.mode;
        s.max_rounds = req.max_rounds.clamp(1, 8);
        s.phase = PipelinePhase::Implementing;
        s.workflow_states.clear();
        s.cancel_tx = Some(cancel_tx);
        s.status_toast = "Otomasyon akışı başlatıldı...".to_string();

        let cfg = RunConfig {
            workspace_root: s.workspace_root.clone(),
            active_file_rel: s.active_file.clone(),
            active_file_content: s.editor_content.clone(),
            max_rounds: s.max_rounds,
            mode: s.mode,
            effort: s.effort,
            council: s.council.clone(),
            exec_cmds: s.exec_cmds_map(),
            custom_providers: s.custom_providers.clone(),
        };
        (s.workflow.clone(), cfg)
    };

    spawn_event_bridge(shared.clone(), rx);
    let wf_shared = shared.clone();
    tokio::spawn(async move {
        while let Some(st) = wf_rx.recv().await {
            let mut s = wf_shared.lock().unwrap();
            s.workflow_states.insert(st.node_id.clone(), st);
        }
    });

    tokio::spawn(async move {
        run_workflow(graph, prompt, cfg, tx, wf_tx, cancel_rx).await;
    });

    Json(OkResp {
        ok: true,
        message: "Otomasyon akışı çalışıyor.".to_string(),
    })
}

#[derive(Deserialize)]
struct SkillLoadReq {
    source: String,
}

#[derive(Serialize)]
struct SkillLoadResp {
    ok: bool,
    title: String,
    source: String,
    content: String,
    message: String,
}

async fn pick_skill_file_api() -> Json<SkillLoadResp> {
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Skill Dosyası Seç (SKILL.md / .md)")
            .add_filter("Markdown & Metin", &["md", "txt"])
            .add_filter("Tüm Dosyalar", &["*"])
            .pick_file()
    })
    .await
    .ok()
    .flatten();

    let Some(path) = picked else {
        return Json(SkillLoadResp {
            ok: false,
            title: String::new(),
            source: String::new(),
            content: String::new(),
            message: "Skill dosyası seçilmedi.".to_string(),
        });
    };

    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Skill".to_string());
    match fs::read_to_string(&path) {
        Ok(raw) => {
            let content = truncate_skill(&raw);
            Json(SkillLoadResp {
                ok: true,
                title,
                source: path.display().to_string(),
                content,
                message: "Skill dosyası yüklendi.".to_string(),
            })
        }
        Err(e) => Json(SkillLoadResp {
            ok: false,
            title: String::new(),
            source: path.display().to_string(),
            content: String::new(),
            message: format!("Dosya okunamadı: {e}"),
        }),
    }
}

async fn load_skill_api(Json(req): Json<SkillLoadReq>) -> Json<SkillLoadResp> {
    let src = req.source.trim().to_string();
    if src.is_empty() {
        return Json(SkillLoadResp {
            ok: false,
            title: String::new(),
            source: src,
            content: String::new(),
            message: "Bir GitHub URL veya dosya yolu gir.".to_string(),
        });
    }

    let local_path = PathBuf::from(&src);
    if local_path.is_file() {
        return match fs::read_to_string(&local_path) {
            Ok(raw) => {
                let title = local_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Skill".to_string());
                Json(SkillLoadResp {
                    ok: true,
                    title,
                    source: src,
                    content: truncate_skill(&raw),
                    message: "Yerel skill yüklendi.".to_string(),
                })
            }
            Err(e) => Json(SkillLoadResp {
                ok: false,
                title: String::new(),
                source: src,
                content: String::new(),
                message: format!("Okuma hatası: {e}"),
            }),
        };
    }

    let candidates = github_skill_raw_urls(&src);
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("synapse-ide")
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return Json(SkillLoadResp {
                ok: false,
                title: String::new(),
                source: src,
                content: String::new(),
                message: format!("HTTP hatası: {e}"),
            });
        }
    };

    for url in candidates {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(text) = resp.text().await {
                    if !text.trim().is_empty() {
                        let title = src
                            .trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .unwrap_or("Skill")
                            .trim_end_matches(".md")
                            .to_string();
                        return Json(SkillLoadResp {
                            ok: true,
                            title,
                            source: url,
                            content: truncate_skill(&text),
                            message: "Skill içeriği GitHub'dan çekildi.".to_string(),
                        });
                    }
                }
            }
        }
    }

    Json(SkillLoadResp {
        ok: false,
        title: String::new(),
        source: src,
        content: String::new(),
        message: "Bu URL'den SKILL.md bulunamadı. Doğrudan raw .md linki veya dosya seçmeyi dene."
            .to_string(),
    })
}

fn github_skill_raw_urls(src: &str) -> Vec<String> {
    if src.contains("raw.githubusercontent.com") {
        return vec![src.to_string()];
    }
    if let Some(rest) = src
        .strip_prefix("https://github.com/")
        .or_else(|| src.strip_prefix("http://github.com/"))
    {
        let clean = rest.trim_end_matches('/').trim_end_matches(".git");
        if clean.contains("/blob/") {
            let raw = format!(
                "https://raw.githubusercontent.com/{}",
                clean.replace("/blob/", "/")
            );
            return vec![raw];
        }
        let parts: Vec<&str> = clean.split('/').collect();
        if parts.len() >= 2 {
            let owner = parts[0];
            let repo = parts[1];
            let slug = repo.trim_end_matches("-skill");
            return vec![
                format!("https://raw.githubusercontent.com/{owner}/{repo}/main/SKILL.md"),
                format!("https://raw.githubusercontent.com/{owner}/{repo}/main/skills/{slug}/SKILL.md"),
                format!("https://raw.githubusercontent.com/{owner}/{repo}/main/README.md"),
                format!("https://raw.githubusercontent.com/{owner}/{repo}/master/SKILL.md"),
            ];
        }
    }
    vec![src.to_string()]
}

fn truncate_skill(raw: &str) -> String {
    if raw.chars().count() <= 18_000 {
        raw.to_string()
    } else {
        let mut out: String = raw.chars().take(18_000).collect();
        out.push_str("\n\n... [skill metni kısaltıldı]");
        out
    }
}

fn trigger_update_check(shared: SharedState) {
    {
        let mut s = shared.lock().unwrap();
        s.update_info.checking = true;
    }
    tokio::spawn(async move {
        let info = check_github_release().await;
        let mut s = shared.lock().unwrap();
        s.update_info = info;
    });
}

async fn check_update_api(State(shared): State<SharedState>) -> Json<OkResp> {
    trigger_update_check(shared);
    Json(OkResp {
        ok: true,
        message: "Güncellemeler kontrol ediliyor...".to_string(),
    })
}

async fn install_update_api(State(shared): State<SharedState>) -> Json<OkResp> {
    let (dl_url, asset_name) = {
        let mut s = shared.lock().unwrap();
        if s.update_info.installing {
            return Json(OkResp {
                ok: false,
                message: "Güncelleme zaten indiriliyor.".to_string(),
            });
        }
        let Some(url) = s.update_info.download_url.clone() else {
            return Json(OkResp {
                ok: false,
                message: "İndirilebilir kurulum dosyası bulunamadı.".to_string(),
            });
        };
        let name = s
            .update_info
            .asset_name
            .clone()
            .unwrap_or_else(|| "Synapse-IDE-Setup-x64.exe".to_string());
        s.update_info.installing = true;
        s.update_info.status_text = format!("{name} indiriliyor...");
        (url, name)
    };

    let shared_clone = shared.clone();
    tokio::spawn(async move {
        match download_and_launch_installer(&dl_url, &asset_name).await {
            Ok(msg) => {
                {
                    let mut s = shared_clone.lock().unwrap();
                    s.update_info.installing = false;
                    s.update_info.status_text = msg.clone();
                    s.status_toast = msg;
                }
                #[cfg(target_os = "windows")]
                {
                    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                    std::process::exit(0);
                }
            }
            Err(err) => {
                let mut s = shared_clone.lock().unwrap();
                s.update_info.installing = false;
                s.update_info.status_text = err.clone();
                s.status_toast = err;
            }
        }
    });

    Json(OkResp {
        ok: true,
        message: "Güncelleme indiriliyor, bitince otomatik kurulup yeniden başlayacak.".to_string(),
    })
}

fn trigger_refresh_all(shared: SharedState) {
    for vendor in SubscriptionVendor::all() {
        {
            let mut s = shared.lock().unwrap();
            if let Some(acc) = s.accounts.iter_mut().find(|a| a.vendor == vendor) {
                acc.state = ConnectionState::Checking;
            }
        }
        let cloned = shared.clone();
        tokio::spawn(async move {
            let state = check_subscription_status(vendor).await;
            let mut s = cloned.lock().unwrap();
            if let Some(acc) = s.accounts.iter_mut().find(|a| a.vendor == vendor) {
                acc.state = state;
            }
        });
    }
}

fn config_dir() -> Option<PathBuf> {
    let dir = user_home_dir()?.join(".synapse-ide");
    let _ = fs::create_dir_all(&dir);
    Some(dir)
}

fn load_json_config<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let path = config_dir()?.join(name);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_json_config<T: Serialize>(name: &str, value: &T) {
    if let Some(path) = config_dir().map(|d| d.join(name)) {
        if let Ok(json) = serde_json::to_string_pretty(value) {
            let _ = fs::write(path, json);
        }
    }
}

fn scan_workspace_rel(root: &Path, max_depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    collect_rel(root, root, 0, max_depth, &mut out);
    out.sort();
    out
}

fn collect_rel(root: &Path, dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<String>) {
    if depth > max_depth || out.len() >= 180 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str == "target" || name_str == "node_modules" {
            continue;
        }
        if path.is_dir() {
            collect_rel(root, &path, depth + 1, max_depth, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.display().to_string().replace('\\', "/"));
        }
    }
}
