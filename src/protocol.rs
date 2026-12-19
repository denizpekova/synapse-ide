use crate::subscriptions::SubscriptionVendor;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffortLevel {
    Low,
    Medium,
    High,
    Max,
}

impl Default for EffortLevel {
    fn default() -> Self {
        Self::Medium
    }
}

impl EffortLevel {
    pub fn as_flag(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomLlmProvider {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepKind {
    Planner,
    Implementer,
    Auditor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CouncilStep {
    pub id: String,
    pub kind: StepKind,
    pub role_title: String,
    pub vendor: SubscriptionVendor,
    pub model: String,
    pub system_prompt: String,
    pub enabled: bool,
}

impl CouncilStep {
    pub fn default_council() -> Vec<Self> {
        vec![
            Self {
                id: "planner".to_string(),
                kind: StepKind::Planner,
                role_title: "Danışman & Planlayıcı".to_string(),
                vendor: SubscriptionVendor::Codex,
                model: "default".to_string(),
                system_prompt: "Sen proje danışmanı ve mimarsın. Kullanıcı henüz fikrini yeni anlatıyorsa hemen kodlama veya dağıtım başlatma; önce eksik detayları (hedef kitle, teknoloji yığını, kapsam, öncelikli özellikler) kısa ve net sorularla netleştir. Yeterli detay toplandığında yapılandırılmış bir mimari plan sun ve kullanıcının onayını bekle.".to_string(),
                enabled: true,
            },
            Self {
                id: "implementer".to_string(),
                kind: StepKind::Implementer,
                role_title: "Dağıtıcı & Uygulayıcı".to_string(),
                vendor: SubscriptionVendor::ClaudeCode,
                model: "claude-opus-5-5".to_string(),
                system_prompt: "Onaylanan mimari planı veya denetleyici revizyon notlarını al, temiz ve eksiksiz kodu üret. Çıktında hedef dosyayı `TARGET_FILE: <dosya_yolu>` satırıyla ve tam kodu üçlü tırnak bloğunda ver.".to_string(),
                enabled: true,
            },
            Self {
                id: "auditor".to_string(),
                kind: StepKind::Auditor,
                role_title: "Denetleyici & Onay".to_string(),
                vendor: SubscriptionVendor::AntigravityCli,
                model: "gemini-4-neon-medium".to_string(),
                system_prompt: "Onaylanan plan ile üretilen kodu denetle. Hata, panic riski, eksik test veya plan ihlali varsa ilk satırda `VERDICT: REVISE` yaz ve somut düzeltme listesi ver. Her şey temizse ilk satırda `VERDICT: APPROVED` yaz.".to_string(),
                enabled: true,
            },
        ]
    }

    pub fn template_by_id(id: &str) -> Vec<Self> {
        match id {
            "security-audit" => vec![
                Self {
                    id: "planner".to_string(),
                    kind: StepKind::Planner,
                    role_title: "Keşif & Tehdit Sınırı (Recon)".to_string(),
                    vendor: SubscriptionVendor::Codex,
                    model: "default".to_string(),
                    system_prompt: "Cloudflare security-audit-skill Faz 1 (Reconnaissance): Mimariyi, giriş noktalarını, güven sınırlarını (trust boundaries) ve denetim kapsam listesini (coverage ledger) çıkar. Henüz bulgu iddia etme; keşif planını sunup onay bekle.".to_string(),
                    enabled: true,
                },
                Self {
                    id: "implementer".to_string(),
                    kind: StepKind::Implementer,
                    role_title: "Zafiyet Avcısı (Hunting)".to_string(),
                    vendor: SubscriptionVendor::ClaudeCode,
                    model: "opus".to_string(),
                    system_prompt: "Cloudflare security-audit-skill Faz 2 (Coverage-Led Hunting): Her birimi tek tek inceleyip injection, auth/authz bypass, SSRF, path traversal, race condition ve secret sızıntısı gibi aday bulguları kaynak satır kanıtıyla listele.".to_string(),
                    enabled: true,
                },
                Self {
                    id: "auditor".to_string(),
                    kind: StepKind::Auditor,
                    role_title: "Bağımsız Doğrulayıcı & Rapor".to_string(),
                    vendor: SubscriptionVendor::AntigravityCli,
                    model: "gemini-4-neon-medium".to_string(),
                    system_prompt: "Cloudflare security-audit-skill Faz 3-6 (Candidate Validation & Reporting): Her adayı kaynak koddan bağımsız doğrula ve yanlış pozitifleri çürütmeye çalış. Kanıt eksikse ilk satırda `VERDICT: REVISE` yaz; tüm bulgular kanıtlandıysa `VERDICT: APPROVED` yazıp özet güvenlik raporunu sun.".to_string(),
                    enabled: true,
                },
            ],
            "quick-review" => vec![
                Self {
                    id: "planner".to_string(),
                    kind: StepKind::Planner,
                    role_title: "Risk & Özet".to_string(),
                    vendor: SubscriptionVendor::Codex,
                    model: "default".to_string(),
                    system_prompt: "Değişiklikleri hızlıca özetle, riskli noktaları ve kontrol edilmesi gereken 3 ana başlığı çıkar.".to_string(),
                    enabled: true,
                },
                Self {
                    id: "implementer".to_string(),
                    kind: StepKind::Implementer,
                    role_title: "Hızlı Refaktör".to_string(),
                    vendor: SubscriptionVendor::ClaudeCode,
                    model: "sonnet".to_string(),
                    system_prompt: "Minimum değişiklikle kodu temizle, gereksiz karmaşıklığı azalt ve patch olarak ver (`TARGET_FILE:`).".to_string(),
                    enabled: true,
                },
                Self {
                    id: "auditor".to_string(),
                    kind: StepKind::Auditor,
                    role_title: "Hızlı Kontrol".to_string(),
                    vendor: SubscriptionVendor::AntigravityCli,
                    model: "gemini-4-hydrogen-medium".to_string(),
                    system_prompt: "Refaktörün davranış değiştirip değiştirmediğini kontrol et. Sorun yoksa `VERDICT: APPROVED`, varsa `VERDICT: REVISE` yaz.".to_string(),
                    enabled: true,
                },
            ],
            "game-design" => vec![
                Self {
                    id: "planner".to_string(),
                    kind: StepKind::Planner,
                    role_title: "GDD & Oyun Döngüsü".to_string(),
                    vendor: SubscriptionVendor::AntigravityCli,
                    model: "gemini-4-neon-medium".to_string(),
                    system_prompt: "Oyuncu deneyimi, temel döngü, ekonomi ve MVP kapsamını netleştir; eksik kararları sor ve onay için kısa bir GDD taslağı sun.".to_string(),
                    enabled: true,
                },
                Self {
                    id: "implementer".to_string(),
                    kind: StepKind::Implementer,
                    role_title: "Sistem Mimarisi".to_string(),
                    vendor: SubscriptionVendor::ClaudeCode,
                    model: "opus".to_string(),
                    system_prompt: "Onaylanan GDD'yi veri yapıları, sahneler ve teknik modüllere ayırıp uygulanabilir iskelet kodu üret.".to_string(),
                    enabled: true,
                },
                Self {
                    id: "auditor".to_string(),
                    kind: StepKind::Auditor,
                    role_title: "Teknik & Denge Denetimi".to_string(),
                    vendor: SubscriptionVendor::Codex,
                    model: "default".to_string(),
                    system_prompt: "Performans, mobil ergonomisi ve oyun dengesi açısından kritik açıkları denetle (`VERDICT: APPROVED` veya `VERDICT: REVISE`).".to_string(),
                    enabled: true,
                },
            ],
            _ => Self::default_council(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccount {
    pub username: String,
    pub email: String,
    pub signed_in: bool,
}

impl Default for UserAccount {
    fn default() -> Self {
        Self {
            username: "Misafir".to_string(),
            email: String::new(),
            signed_in: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageKind {
    Goal,
    Plan,
    Implementation,
    AuditApproved,
    AuditRevise,
    SystemNotice,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMessage {
    pub from_label: String,
    pub from_vendor: Option<SubscriptionVendor>,
    pub model: Option<String>,
    pub to_label: String,
    pub kind: MessageKind,
    pub round: u32,
    pub timestamp: String,
    pub content: String,
    #[serde(default)]
    pub activities: Vec<String>,
}

impl AgentMessage {
    pub fn new(
        from_label: impl Into<String>,
        from_vendor: Option<SubscriptionVendor>,
        model: Option<String>,
        to_label: impl Into<String>,
        kind: MessageKind,
        round: u32,
        content: impl Into<String>,
    ) -> Self {
        Self {
            from_label: from_label.into(),
            from_vendor,
            model,
            to_label: to_label.into(),
            kind,
            round,
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            content: content.into(),
            activities: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipelinePhase {
    Idle,
    Responding,
    Consulting,
    AwaitingPlanApproval,
    Implementing,
    Auditing,
    Completed,
    Cancelled,
    Failed,
}

impl PipelinePhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Beklemede",
            Self::Responding => "Yanıtlıyor...",
            Self::Consulting => "Danışman yanıtlıyor...",
            Self::AwaitingPlanApproval => "Planlama aşaması — onayın bekleniyor",
            Self::Implementing => "Uygulayıcı kod yazıyor...",
            Self::Auditing => "Denetleyici inceliyor...",
            Self::Completed => "Tamamlandı",
            Self::Cancelled => "Durduruldu",
            Self::Failed => "Hata",
        }
    }

    pub fn is_running(self) -> bool {
        matches!(
            self,
            Self::Responding | Self::Consulting | Self::Implementing | Self::Auditing
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PermissionMode {
    FullAccess,
    WorkspaceWrite,
    Quest,
}

impl Default for PermissionMode {
    fn default() -> Self {
        Self::FullAccess
    }
}

impl PermissionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::FullAccess => "Full Access",
            Self::WorkspaceWrite => "Workspace",
            Self::Quest => "Quest",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Self::FullAccess => "Sormadan dosya düzenler ve komut çalıştırır",
            Self::WorkspaceWrite => "Sadece çalışma alanı içinde düzenleme yapar",
            Self::Quest => "Değişiklik yapmadan önce onay / salt-okunur",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderMode {
    DemoSimulation,
    LiveCli,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedPatch {
    pub target_file: String,
    pub content: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub updated_at: String,
    pub owner: Option<String>,
    pub council_mode: bool,
    pub messages: Vec<AgentMessage>,
    pub plan_draft: Option<String>,
    pub latest_patch: Option<ProposedPatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSessionSummary {
    pub id: String,
    pub title: String,
    pub updated_at: String,
    pub message_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamingReply {
    pub from_label: String,
    pub from_vendor: Option<SubscriptionVendor>,
    pub model: Option<String>,
    pub content: String,
    pub activities: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum OrchestratorEvent {
    PhaseChanged(PipelinePhase),
    StreamStart {
        from_label: String,
        from_vendor: Option<SubscriptionVendor>,
        model: Option<String>,
    },
    StreamChunk(String),
    StreamActivity(String),
    StreamResetText,
    StreamClear,
    Message(AgentMessage),
    PatchReady(ProposedPatch),
    PlanDraftUpdated(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct RunConfig {
    pub workspace_root: Option<PathBuf>,
    pub active_file_rel: Option<String>,
    pub active_file_content: String,
    pub max_rounds: u32,
    pub mode: ProviderMode,
    pub permission_mode: PermissionMode,
    pub effort: EffortLevel,
    pub council: Vec<CouncilStep>,
    pub exec_cmds: HashMap<SubscriptionVendor, String>,
    pub custom_providers: Vec<CustomLlmProvider>,
}
