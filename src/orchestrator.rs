use crate::protocol::{
    AgentMessage, MessageKind, OrchestratorEvent, PipelinePhase, ProposedPatch, RunConfig, StepKind,
};
use crate::providers::{invoke_custom_api, invoke_direct, invoke_step};
use crate::subscriptions::SubscriptionVendor;
use tokio::sync::{mpsc, watch};

pub async fn run_single_model_turn(
    user_message: String,
    vendor: SubscriptionVendor,
    custom_provider_id: Option<String>,
    model: String,
    history: Vec<AgentMessage>,
    cfg: RunConfig,
    tx: mpsc::UnboundedSender<OrchestratorEvent>,
    cancel_rx: watch::Receiver<bool>,
) {
    let custom_prov = custom_provider_id
        .as_deref()
        .and_then(|id| cfg.custom_providers.iter().find(|p| p.id == id))
        .cloned();

    let display_name = custom_prov
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| vendor.title().to_string());

    let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
        "Sen",
        None,
        None,
        format!("{display_name} ({model})"),
        MessageKind::Goal,
        0,
        user_message.clone(),
    )));

    if *cancel_rx.borrow() {
        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Cancelled));
        return;
    }

    let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Responding));

    let mut transcript = String::new();
    for m in history.iter().rev().take(10).rev() {
        transcript.push_str(&format!("[{}]: {}\n\n", m.from_label, m.content));
    }

    let prompt = if transcript.is_empty() {
        user_message.clone()
    } else {
        format!("Önceki Konuşma:\n{transcript}\nKullanıcı:\n{user_message}")
    };

    let result = if let Some(prov) = &custom_prov {
        invoke_custom_api(
            prov,
            &model,
            cfg.effort,
            "Kullanıcının mesajına net ve yardımcı yanıt ver.",
            &prompt,
        )
        .await
    } else {
        let _ = tx.send(OrchestratorEvent::StreamStart {
            from_label: vendor.title().to_string(),
            from_vendor: Some(vendor),
            model: Some(model.clone()),
        });
        invoke_direct(vendor, &model, &prompt, &cfg, &tx).await
    };
    let _ = tx.send(OrchestratorEvent::StreamClear);

    match result {
        Ok(out) => {
            if let Some(patch) = extract_patch(
                &out,
                cfg.active_file_rel.as_deref(),
                &format!("{display_name} ({model})"),
            ) {
                let _ = tx.send(OrchestratorEvent::PatchReady(patch));
            }
            let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
                display_name,
                if custom_prov.is_some() { None } else { Some(vendor) },
                Some(model),
                "Sen",
                MessageKind::Implementation,
                0,
                out,
            )));
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Idle));
        }
        Err(err) => {
            let _ = tx.send(OrchestratorEvent::Error(format!(
                "{display_name} hatası: {err}"
            )));
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Failed));
        }
    }
}

pub async fn run_planner_turn(
    user_message: String,
    history: Vec<AgentMessage>,
    turn_number: u32,
    cfg: RunConfig,
    tx: mpsc::UnboundedSender<OrchestratorEvent>,
    cancel_rx: watch::Receiver<bool>,
) {
    let planner = cfg
        .council
        .iter()
        .find(|s| s.kind == StepKind::Planner && s.enabled)
        .cloned();

    let Some(step) = planner else {

        run_approved_council(user_message, cfg, tx, cancel_rx).await;
        return;
    };

    let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
        "Sen",
        None,
        None,
        format!("{} ({})", step.vendor.title(), step.role_title),
        MessageKind::Goal,
        0,
        user_message.clone(),
    )));

    if *cancel_rx.borrow() {
        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Cancelled));
        return;
    }

    let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Consulting));

    let ws_label = cfg
        .workspace_root
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Seçilmedi".to_string());

    let active_ctx = match &cfg.active_file_rel {
        Some(path) if !cfg.active_file_content.is_empty() => format!(
            "Açık dosya: {path}\n```\n{}\n```",
            truncate_chars(&cfg.active_file_content, 3000)
        ),
        Some(path) => format!("Açık dosya: {path} (boş)"),
        None => "Açık dosya yok.".to_string(),
    };

    let mut transcript = String::new();
    for m in history.iter().rev().take(10).rev() {
        transcript.push_str(&format!("[{}]: {}\n\n", m.from_label, m.content));
    }

    let prompt = format!(
        "Çalışma Alanı: {ws_label}\n{active_ctx}\n\n\
        Önceki Konuşma:\n{transcript}\n\
        Kullanıcının Yeni Mesajı:\n{user_message}"
    );

    let _ = tx.send(OrchestratorEvent::StreamStart {
        from_label: format!("{} · {}", step.vendor.title(), step.role_title),
        from_vendor: Some(step.vendor),
        model: Some(step.model.clone()),
    });

    let planner_res = invoke_step(
        step.vendor,
        &step.model,
        StepKind::Planner,
        &step.system_prompt,
        &prompt,
        turn_number,
        &cfg,
        &tx,
    )
    .await;
    let _ = tx.send(OrchestratorEvent::StreamClear);

    match planner_res {
        Ok(out) => {
            let _ = tx.send(OrchestratorEvent::PlanDraftUpdated(out.clone()));
            let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
                format!("{} · {}", step.vendor.title(), step.role_title),
                Some(step.vendor),
                Some(step.model.clone()),
                "Sen",
                MessageKind::Plan,
                turn_number,
                out,
            )));
            let _ = tx.send(OrchestratorEvent::PhaseChanged(
                PipelinePhase::AwaitingPlanApproval,
            ));
        }
        Err(err) => {
            let _ = tx.send(OrchestratorEvent::Error(format!(
                "{} hatası: {err}",
                step.vendor.title()
            )));
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Failed));
        }
    }
}

pub async fn run_approved_council(
    approved_plan: String,
    cfg: RunConfig,
    tx: mpsc::UnboundedSender<OrchestratorEvent>,
    cancel_rx: watch::Receiver<bool>,
) {
    let implementer = cfg
        .council
        .iter()
        .find(|s| s.kind == StepKind::Implementer && s.enabled)
        .cloned();
    let auditor = cfg
        .council
        .iter()
        .find(|s| s.kind == StepKind::Auditor && s.enabled)
        .cloned();

    let Some(impl_step) = implementer else {
        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Completed));
        return;
    };

    let active_ctx = match &cfg.active_file_rel {
        Some(path) if !cfg.active_file_content.is_empty() => format!(
            "Açık dosya: {path}\n```\n{}\n```",
            truncate_chars(&cfg.active_file_content, 4000)
        ),
        Some(path) => format!("Açık dosya: {path} (boş)"),
        None => "Açık dosya yok.".to_string(),
    };

    let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
        "Sistem",
        None,
        None,
        format!("{} ({})", impl_step.vendor.title(), impl_step.model),
        MessageKind::SystemNotice,
        0,
        "Plan onaylandı — otonom uygulama ve denetim döngüsü başlatıldı.",
    )));

    let mut last_feedback: Option<String> = None;
    let mut last_implementation = String::new();
    let max_rounds = if auditor.is_some() { cfg.max_rounds } else { 1 };

    for round in 1..=max_rounds {
        if *cancel_rx.borrow() {
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Cancelled));
            return;
        }

        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Implementing));

        let impl_prompt = match &last_feedback {
            None => format!(
                "Onaylanan Mimari Plan:\n{approved_plan}\n\nBağlam:\n{active_ctx}\n\nPlanı uygula."
            ),
            Some(fb) => format!(
                "Onaylanan Mimari Plan:\n{approved_plan}\n\nÖnceki Uygulaman:\n{last_implementation}\n\n\
                Denetleyici Revizyon Talebi (Tur {}):\n{fb}\n\nTüm bulguları gidererek tam kodu yeniden üret.",
                round - 1
            ),
        };

        let _ = tx.send(OrchestratorEvent::StreamStart {
            from_label: format!("{} · {}", impl_step.vendor.title(), impl_step.role_title),
            from_vendor: Some(impl_step.vendor),
            model: Some(impl_step.model.clone()),
        });

        let impl_res = invoke_step(
            impl_step.vendor,
            &impl_step.model,
            StepKind::Implementer,
            &impl_step.system_prompt,
            &impl_prompt,
            round,
            &cfg,
            &tx,
        )
        .await;
        let _ = tx.send(OrchestratorEvent::StreamClear);

        let implementation = match impl_res {
            Ok(out) => out,
            Err(err) => {
                let _ = tx.send(OrchestratorEvent::Error(format!(
                    "{} hatası: {err}",
                    impl_step.vendor.title()
                )));
                let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Failed));
                return;
            }
        };

        last_implementation = implementation.clone();

        if let Some(patch) = extract_patch(
            &implementation,
            cfg.active_file_rel.as_deref(),
            &format!("{} ({})", impl_step.vendor.title(), impl_step.model),
        ) {
            let _ = tx.send(OrchestratorEvent::PatchReady(patch));
        }

        let impl_to = auditor
            .as_ref()
            .map(|a| format!("{} ({})", a.vendor.title(), a.model))
            .unwrap_or_else(|| "Kullanıcı".to_string());

        let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
            format!("{} · {}", impl_step.vendor.title(), impl_step.role_title),
            Some(impl_step.vendor),
            Some(impl_step.model.clone()),
            impl_to,
            MessageKind::Implementation,
            round,
            implementation.clone(),
        )));

        let Some(audit_step) = &auditor else {
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Completed));
            return;
        };

        if *cancel_rx.borrow() {
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Cancelled));
            return;
        }

        let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Auditing));

        let audit_prompt = format!(
            "Onaylanan Plan:\n{approved_plan}\n\nÜretilen Kod (Tur {round}):\n{implementation}\n\n\
            Kodu denetle. İlk satırda mutlaka `VERDICT: APPROVED` veya `VERDICT: REVISE` belirt."
        );

        let _ = tx.send(OrchestratorEvent::StreamStart {
            from_label: format!("{} · {}", audit_step.vendor.title(), audit_step.role_title),
            from_vendor: Some(audit_step.vendor),
            model: Some(audit_step.model.clone()),
        });

        let audit_res = invoke_step(
            audit_step.vendor,
            &audit_step.model,
            StepKind::Auditor,
            &audit_step.system_prompt,
            &audit_prompt,
            round,
            &cfg,
            &tx,
        )
        .await;
        let _ = tx.send(OrchestratorEvent::StreamClear);

        let audit = match audit_res {
            Ok(out) => out,
            Err(err) => {
                let _ = tx.send(OrchestratorEvent::Error(format!(
                    "{} hatası: {err}",
                    audit_step.vendor.title()
                )));
                let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Failed));
                return;
            }
        };

        let approved = is_approved(&audit);
        let (target, kind) = if approved {
            ("Kullanıcı".to_string(), MessageKind::AuditApproved)
        } else {
            (
                format!("{} ({})", impl_step.vendor.title(), impl_step.model),
                MessageKind::AuditRevise,
            )
        };

        let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
            format!("{} · {}", audit_step.vendor.title(), audit_step.role_title),
            Some(audit_step.vendor),
            Some(audit_step.model.clone()),
            target,
            kind,
            round,
            audit.clone(),
        )));

        if approved {
            let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Completed));
            return;
        }

        last_feedback = Some(audit);
    }

    let _ = tx.send(OrchestratorEvent::Message(AgentMessage::new(
        "Sistem",
        None,
        None,
        "Kullanıcı",
        MessageKind::SystemNotice,
        cfg.max_rounds,
        format!(
            "Maksimum tur sınırına ({}) ulaşıldı. Son üretilen kod Diff sekmesinde hazır.",
            cfg.max_rounds
        ),
    )));
    let _ = tx.send(OrchestratorEvent::PhaseChanged(PipelinePhase::Completed));
}

fn is_approved(audit_text: &str) -> bool {
    let upper = audit_text.to_uppercase();
    upper.contains("VERDICT: APPROVED") && !upper.contains("VERDICT: REVISE")
}

fn extract_patch(text: &str, fallback_file: Option<&str>, author: &str) -> Option<ProposedPatch> {
    let target_file = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("TARGET_FILE:"))
        .map(|s| s.trim().to_string())
        .or_else(|| fallback_file.map(ToString::to_string))
        .unwrap_or_else(|| "generated_module.rs".to_string());

    let start = text.find("```")?;
    let after_fence = &text[start + 3..];
    let newline_idx = after_fence.find('\n')?;
    let code_start = &after_fence[newline_idx + 1..];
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

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push_str("\n... [kısaltıldı]");
        out
    }
}
