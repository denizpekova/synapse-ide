use crate::protocol::{
    AgentMessage, EffortLevel, MessageKind, OrchestratorEvent, PipelinePhase, ProposedPatch,
    RunConfig, StepKind,
};
use crate::providers::{invoke_custom_api, invoke_step};
use crate::subscriptions::SubscriptionVendor;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkflowNodeKind {
    Trigger,
    Manager,
    Agent,
    Skill,
    Auditor,
    Output,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowNode {
    pub id: String,
    pub title: String,
    pub kind: WorkflowNodeKind,
    pub x: f32,
    pub y: f32,
    pub vendor: Option<SubscriptionVendor>,
    pub custom_provider_id: Option<String>,
    pub model: String,
    pub effort: EffortLevel,
    pub system_prompt: String,
    #[serde(default)]
    pub skill_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub condition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowGraph {
    pub id: String,
    pub name: String,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeRunStatus {
    pub node_id: String,
    pub state: String,
    pub preview: String,
}

impl WorkflowGraph {
    pub fn default_template() -> Self {
        Self {
            id: "default-manager-flow".to_string(),
            name: "Codex → Opus 5.5 Yönetici → Sonnet / Haiku → Gemini Neon".to_string(),
            nodes: vec![
                WorkflowNode {
                    id: "trigger".to_string(),
                    title: "Kullanıcı Girişi".to_string(),
                    kind: WorkflowNodeKind::Trigger,
                    x: 40.0,
                    y: 220.0,
                    vendor: None,
                    custom_provider_id: None,
                    model: String::new(),
                    effort: EffortLevel::Medium,
                    system_prompt: String::new(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "codex_front".to_string(),
                    title: "Codex · Karşılama & Plan".to_string(),
                    kind: WorkflowNodeKind::Agent,
                    x: 270.0,
                    y: 220.0,
                    vendor: Some(SubscriptionVendor::Codex),
                    custom_provider_id: None,
                    model: "default".to_string(),
                    effort: EffortLevel::Medium,
                    system_prompt: "Kullanıcının isteğini al, net teknik gereksinimleri ve kabul kriterlerini çıkarıp baş yöneticiye (Opus 5.5) devret.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "opus_mgr".to_string(),
                    title: "Opus 5.5 · Baş Yönetici".to_string(),
                    kind: WorkflowNodeKind::Manager,
                    x: 530.0,
                    y: 220.0,
                    vendor: Some(SubscriptionVendor::ClaudeCode),
                    custom_provider_id: None,
                    model: "opus".to_string(),
                    effort: EffortLevel::High,
                    system_prompt: "Sen baş yöneticisin. Codex'ten gelen planı alt görevlere böl ve bağlı çalışan modellere (Sonnet, Haiku vb.) net uygulama talimatları üret.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "sonnet_coder".to_string(),
                    title: "Sonnet · Kod Uygulama".to_string(),
                    kind: WorkflowNodeKind::Agent,
                    x: 820.0,
                    y: 110.0,
                    vendor: Some(SubscriptionVendor::ClaudeCode),
                    custom_provider_id: None,
                    model: "sonnet".to_string(),
                    effort: EffortLevel::Medium,
                    system_prompt: "Baş yöneticinin talimatını al ve temiz, çalışır kodu üret. Çıktında `TARGET_FILE: <dosya_yolu>` ve üçlü tırnak kod bloğu kullan.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "haiku_qa".to_string(),
                    title: "Haiku · Test & Kontrol".to_string(),
                    kind: WorkflowNodeKind::Agent,
                    x: 820.0,
                    y: 330.0,
                    vendor: Some(SubscriptionVendor::ClaudeCode),
                    custom_provider_id: None,
                    model: "haiku".to_string(),
                    effort: EffortLevel::Low,
                    system_prompt: "Baş yöneticinin görev dağılımına göre hızlı kenar durum (edge-case) kontrol listesi ve birim test senaryoları çıkar.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "neon_audit".to_string(),
                    title: "Gemini Neon · Denetleyici".to_string(),
                    kind: WorkflowNodeKind::Auditor,
                    x: 1110.0,
                    y: 220.0,
                    vendor: Some(SubscriptionVendor::AntigravityCli),
                    custom_provider_id: None,
                    model: "gemini-4-neon-medium".to_string(),
                    effort: EffortLevel::Medium,
                    system_prompt: "Tüm dallardan gelen kod ve test çıktılarını plana göre denetle. Hata varsa ilk satırda `VERDICT: REVISE`, temizse `VERDICT: APPROVED` yaz.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "output".to_string(),
                    title: "Patch & Çıkış".to_string(),
                    kind: WorkflowNodeKind::Output,
                    x: 1380.0,
                    y: 220.0,
                    vendor: None,
                    custom_provider_id: None,
                    model: String::new(),
                    effort: EffortLevel::Medium,
                    system_prompt: String::new(),
                    skill_source: String::new(),
                },
            ],
            edges: vec![
                WorkflowEdge {
                    id: "e1".to_string(),
                    from: "trigger".to_string(),
                    to: "codex_front".to_string(),
                    condition: "always".to_string(),
                },
                WorkflowEdge {
                    id: "e2".to_string(),
                    from: "codex_front".to_string(),
                    to: "opus_mgr".to_string(),
                    condition: "always".to_string(),
                },
                WorkflowEdge {
                    id: "e3".to_string(),
                    from: "opus_mgr".to_string(),
                    to: "sonnet_coder".to_string(),
                    condition: "always".to_string(),
                },
                WorkflowEdge {
                    id: "e4".to_string(),
                    from: "opus_mgr".to_string(),
                    to: "haiku_qa".to_string(),
                    condition: "always".to_string(),
                },
                WorkflowEdge {
                    id: "e5".to_string(),
                    from: "sonnet_coder".to_string(),
                    to: "neon_audit".to_string(),
                    condition: "always".to_string(),
                },
                WorkflowEdge {
                    id: "e6".to_string(),
                    from: "haiku_qa".to_string(),
                    to: "neon_audit".to_string(),
                    condition: "always".to_string(),
                },
                WorkflowEdge {
                    id: "e7".to_string(),
                    from: "neon_audit".to_string(),
                    to: "output".to_string(),
                    condition: "approved".to_string(),
                },
                WorkflowEdge {
                    id: "e8".to_string(),
                    from: "neon_audit".to_string(),
                    to: "opus_mgr".to_string(),
                    condition: "revise".to_string(),
                },
            ],
        }
    }

    pub fn security_audit_template() -> Self {
        Self {
            id: "cloudflare-security-audit".to_string(),
            name: "Güvenlik Denetimi · Cloudflare security-audit-skill".to_string(),
            nodes: vec![
                WorkflowNode {
                    id: "trigger".to_string(),
                    title: "Hedef / Repo Girişi".to_string(),
                    kind: WorkflowNodeKind::Trigger,
                    x: 40.0,
                    y: 220.0,
                    vendor: None,
                    custom_provider_id: None,
                    model: String::new(),
                    effort: EffortLevel::Medium,
                    system_prompt: String::new(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "recon".to_string(),
                    title: "Faz 1 · Keşif (Recon)".to_string(),
                    kind: WorkflowNodeKind::Manager,
                    x: 280.0,
                    y: 220.0,
                    vendor: Some(SubscriptionVendor::Codex),
                    custom_provider_id: None,
                    model: "default".to_string(),
                    effort: EffortLevel::Medium,
                    system_prompt: "Cloudflare security-audit-skill Faz 1 (Reconnaissance): Mimariyi, giriş noktalarını, güven sınırlarını ve coverage ledger listesini çıkarıp hunter ajanlara dağıt.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "hunter_auth".to_string(),
                    title: "Faz 2 · Hunt (Auth & API)".to_string(),
                    kind: WorkflowNodeKind::Agent,
                    x: 560.0,
                    y: 110.0,
                    vendor: Some(SubscriptionVendor::ClaudeCode),
                    custom_provider_id: None,
                    model: "opus".to_string(),
                    effort: EffortLevel::High,
                    system_prompt: "Cloudflare security-audit-skill Faz 2 (Hunting): Kimlik doğrulama, yetkilendirme, IDOR, SSRF ve injection açıklarını kaynak satır kanıtıyla ara.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "hunter_supply".to_string(),
                    title: "Faz 2 · Hunt (Dosya & Input)".to_string(),
                    kind: WorkflowNodeKind::Agent,
                    x: 560.0,
                    y: 330.0,
                    vendor: Some(SubscriptionVendor::ClaudeCode),
                    custom_provider_id: None,
                    model: "sonnet".to_string(),
                    effort: EffortLevel::Medium,
                    system_prompt: "Cloudflare security-audit-skill Faz 2 (Hunting): Path traversal, komut enjeksiyonu, güvensiz deserialization, secret sızıntısı ve hata yönetimi açıklarını ara.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "verifier".to_string(),
                    title: "Faz 3 · Bağımsız Doğrulayıcı".to_string(),
                    kind: WorkflowNodeKind::Auditor,
                    x: 860.0,
                    y: 220.0,
                    vendor: Some(SubscriptionVendor::AntigravityCli),
                    custom_provider_id: None,
                    model: "gemini-4-neon-medium".to_string(),
                    effort: EffortLevel::High,
                    system_prompt: "Cloudflare security-audit-skill Faz 3 (Candidate Validation): Tüm aday bulguları bağımsız olarak kaynak koddan doğrula ve yanlış pozitifleri ele. Kanıt eksikse `VERDICT: REVISE`, rapor hazırsa `VERDICT: APPROVED` yaz.".to_string(),
                    skill_source: String::new(),
                },
                WorkflowNode {
                    id: "report".to_string(),
                    title: "Faz 4-6 · REPORT.md Çıkışı".to_string(),
                    kind: WorkflowNodeKind::Output,
                    x: 1150.0,
                    y: 220.0,
                    vendor: None,
                    custom_provider_id: None,
                    model: String::new(),
                    effort: EffortLevel::Medium,
                    system_prompt: String::new(),
                    skill_source: String::new(),
                },
            ],
            edges: vec![
                WorkflowEdge { id: "s1".into(), from: "trigger".into(), to: "recon".into(), condition: "always".into() },
                WorkflowEdge { id: "s2".into(), from: "recon".into(), to: "hunter_auth".into(), condition: "always".into() },
                WorkflowEdge { id: "s3".into(), from: "recon".into(), to: "hunter_supply".into(), condition: "always".into() },
                WorkflowEdge { id: "s4".into(), from: "hunter_auth".into(), to: "verifier".into(), condition: "always".into() },
                WorkflowEdge { id: "s5".into(), from: "hunter_supply".into(), to: "verifier".into(), condition: "always".into() },
                WorkflowEdge { id: "s6".into(), from: "verifier".into(), to: "report".into(), condition: "approved".into() },
                WorkflowEdge { id: "s7".into(), from: "verifier".into(), to: "recon".into(), condition: "revise".into() },
            ],
        }
    }
}

pub async fn run_workflow(
    graph: WorkflowGraph,
    user_input: String,
    cfg: RunConfig,
    tx: mpsc::UnboundedSender<OrchestratorEvent>,
    wf_tx: mpsc::UnboundedSender<NodeRunStatus>,
    cancel_rx: watch::Receiver<bool>,
) {
    let node_map: HashMap<String, WorkflowNode> = graph
        .nodes
        .iter()
        .cloned()
        .map(|n| (n.id.clone(), n))
        .collect();

    for n in &graph.nodes {
        let _ = wf_tx.send(NodeRunStatus {
            node_id: n.id.clone(),
            state: "idle".to_string(),
            preview: String::new(),
        });
    }

    let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
        "Sen",
        None,
        None,
        format!("Otomasyon · {}", graph.name),
        MessageKind::Goal,
        0,
        user_input.clone(),
    )));

    let start_ids: Vec<String> = graph
        .nodes
        .iter()
        .filter(|n| n.kind == WorkflowNodeKind::Trigger)
        .map(|n| n.id.clone())
        .collect();

    let mut current_wave: Vec<String> = if !start_ids.is_empty() {
        start_ids
    } else {
        graph
            .nodes
            .iter()
            .filter(|n| !graph.edges.iter().any(|e| e.to == n.id && e.condition != "revise"))
            .map(|n| n.id.clone())
            .collect()
    };

    if current_wave.is_empty() {
        let _ = tx.send(OrchestratorEvent::Error(
            "Akışta başlangıç düğümü bulunamadı.".to_string(),
        ));
        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Failed));
        return;
    }

    let mut outputs: HashMap<String, String> = HashMap::new();
    let max_steps = usize::MAX;
    let mut step_counter = 0usize;
    let mut round: u32 = 1;

    while !current_wave.is_empty() && step_counter < max_steps {
        if *cancel_rx.borrow() {
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Cancelled));
            return;
        }

        step_counter += 1;
        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Implementing));

        let mut unique_wave = Vec::new();
        let mut seen = HashSet::new();
        for id in current_wave.drain(..) {
            if seen.insert(id.clone()) && node_map.contains_key(&id) {
                unique_wave.push(id);
            }
        }

        let mut join_set = JoinSet::new();

        for nid in &unique_wave {
            let node = node_map[nid].clone();
            let incoming_context = collect_incoming(&graph.edges, &outputs, nid, &user_input);
            let cfg_clone = cfg.clone();
            let tx_clone = tx.clone();
            let wf_tx_clone = wf_tx.clone();
            let input_clone = user_input.clone();
            let current_round = round;

            let _ = wf_tx_clone.send(NodeRunStatus {
                node_id: node.id.clone(),
                state: "running".to_string(),
                preview: "Çalışıyor...".to_string(),
            });

            join_set.spawn(async move {
                let res = match node.kind {
                    WorkflowNodeKind::Trigger => Ok(input_clone),
                    WorkflowNodeKind::Output => Ok(incoming_context.clone()),
                    WorkflowNodeKind::Skill => {
                        let skill_ctx = if node.system_prompt.trim().is_empty() {
                            incoming_context.clone()
                        } else {
                            format!(
                                "=== SKILL: {} ===\n{}\n\n=== GİRDİ ===\n{}",
                                node.title, node.system_prompt, incoming_context
                            )
                        };
                        if let Some(cid) = &node.custom_provider_id {
                            if let Some(prov) =
                                cfg_clone.custom_providers.iter().find(|p| &p.id == cid)
                            {
                                invoke_custom_api(
                                    prov,
                                    &node.model,
                                    node.effort,
                                    &node.system_prompt,
                                    &incoming_context,
                                )
                                .await
                            } else {
                                Err("Özel API sağlayıcısı bulunamadı.".to_string())
                            }
                        } else if let Some(vendor) = node.vendor {
                            invoke_step(
                                vendor,
                                &node.model,
                                StepKind::Implementer,
                                &node.system_prompt,
                                &incoming_context,
                                current_round,
                                &cfg_clone,
                                &tx_clone,
                            )
                            .await
                        } else {
                            Ok(skill_ctx)
                        }
                    }
                    WorkflowNodeKind::Manager
                    | WorkflowNodeKind::Agent
                    | WorkflowNodeKind::Auditor => {
                        let step_kind = match node.kind {
                            WorkflowNodeKind::Auditor => StepKind::Auditor,
                            WorkflowNodeKind::Manager => StepKind::Planner,
                            WorkflowNodeKind::Agent => StepKind::Implementer,
                            _ => StepKind::Implementer,
                        };
                        let mut node_cfg = cfg_clone.clone();
                        node_cfg.effort = node.effort;

                        if let Some(cid) = &node.custom_provider_id {
                            if let Some(prov) =
                                cfg_clone.custom_providers.iter().find(|p| &p.id == cid)
                            {
                                invoke_custom_api(
                                    prov,
                                    &node.model,
                                    node.effort,
                                    &node.system_prompt,
                                    &incoming_context,
                                )
                                .await
                            } else {
                                Err("Özel API sağlayıcısı bulunamadı.".to_string())
                            }
                        } else if let Some(vendor) = node.vendor {
                            invoke_step(
                                vendor,
                                &node.model,
                                step_kind,
                                &node.system_prompt,
                                &incoming_context,
                                current_round,
                                &node_cfg,
                                &tx_clone,
                            )
                            .await
                        } else {
                            Ok(incoming_context.clone())
                        }
                    }
                };
                (node, res)
            });
        }

        let mut next_wave: Vec<String> = Vec::new();
        let mut wave_failed = false;

        while let Some(joined) = join_set.join_next().await {
            let Ok((node, res)) = joined else {
                wave_failed = true;
                break;
            };
            match res {
                Ok(out) => {
                    let preview: String = out
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("Tamamlandı")
                        .chars()
                        .take(70)
                        .collect();
                    let _ = wf_tx.send(NodeRunStatus {
                        node_id: node.id.clone(),
                        state: "done".to_string(),
                        preview,
                    });
                    outputs.insert(node.id.clone(), out.clone());

                    if !matches!(node.kind, WorkflowNodeKind::Trigger | WorkflowNodeKind::Output) {
                        let msg_kind = match node.kind {
                            WorkflowNodeKind::Auditor => {
                                if is_approved(&out) {
                                    MessageKind::AuditApproved
                                } else {
                                    MessageKind::AuditRevise
                                }
                            }
                            WorkflowNodeKind::Manager => MessageKind::Plan,
                            _ => MessageKind::Implementation,
                        };
                        let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
                            node.title.clone(),
                            node.vendor,
                            Some(node.model.clone()),
                            "Akış",
                            msg_kind,
                            round,
                            out.clone(),
                        )));
                        if let Some(patch) = extract_workflow_patch(&out, &node.title) {
                            let _ = tx.send(OrchestratorEvent::PatchReady(patch));
                        }
                    }

                    let outgoing: Vec<&WorkflowEdge> = graph
                        .edges
                        .iter()
                        .filter(|e| e.from == node.id)
                        .collect();

                    for edge in outgoing {
                        let follow = if node.kind == WorkflowNodeKind::Auditor {
                            let approved = is_approved(&out);
                            match edge.condition.as_str() {
                                "approved" => approved,
                                "revise" => {
                                    if !approved {
                                        round += 1;
                                        true
                                    } else {
                                        false
                                    }
                                }
                                _ => true,
                            }
                        } else {
                            edge.condition != "revise"
                        };
                        if follow {
                            next_wave.push(edge.to.clone());
                        }
                    }
                }
                Err(err) => {
                    let _ = wf_tx.send(NodeRunStatus {
                        node_id: node.id.clone(),
                        state: "error".to_string(),
                        preview: err.chars().take(70).collect(),
                    });
                    let _ = tx.send(OrchestratorEvent::Error(format!(
                        "{} hatası: {err}",
                        node.title
                    )));
                    wave_failed = true;
                }
            }
        }

        if wave_failed {
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Failed));
            return;
        }

        current_wave = next_wave;
    }

    let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Completed));
}

fn collect_incoming(
    edges: &[WorkflowEdge],
    outputs: &HashMap<String, String>,
    node_id: &str,
    fallback: &str,
) -> String {
    let mut parts = Vec::new();
    for e in edges.iter().filter(|e| e.to == node_id) {
        if let Some(text) = outputs.get(&e.from) {
            parts.push(format!("[Önceki adım: {}]\n{}", e.from, text));
        }
    }
    if parts.is_empty() {
        fallback.to_string()
    } else {
        parts.join("\n\n---\n\n")
    }
}

fn is_approved(text: &str) -> bool {
    let upper = text.to_uppercase();
    upper.contains("VERDICT: APPROVED") && !upper.contains("VERDICT: REVISE")
}

fn extract_workflow_patch(text: &str, author: &str) -> Option<ProposedPatch> {
    let target_file = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("TARGET_FILE:"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "generated_module.rs".to_string());

    let start = text.find("```")?;
    let after = &text[start + 3..];
    let nl = after.find('\n')?;
    let code_start = &after[nl + 1..];
    let end = code_start.find("```")?;
    let code = code_start[..end].trim_end().to_string();
    if code.is_empty() {
        return None;
    }
    Some(ProposedPatch {
        target_file,
        content: code,
        summary: format!("{author} tarafından üretildi"),
    })
}
