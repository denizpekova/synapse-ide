use crate::protocol::{EffortLevel, MessageKind, PermissionMode, PipelinePhase};
use crate::state::{
    dispatch_approve_council, dispatch_chat_prompt, dispatch_run_workflow, refresh_git_bg,
    refresh_models_bg, refresh_subscriptions_bg, watch_vendor_auth_bg, SharedState,
};
use crate::subscriptions::{ConnectionState, SubscriptionVendor};
use crate::ui::icons::lucide;
use crate::ui::markdown::render_markdown;
use crate::ui::squircle::squircle_layer;
use crate::ui::theme::ZeronTheme;
use crate::workflow::WorkflowNodeKind;
use gpui::{
    div, prelude::*, px, App, Context, FocusHandle, Focusable, KeyDownEvent, SharedString, Window,
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Chat,
    Git,
    Workflow,
    Council,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Providers,
    Appearance,
    Mcp,
    Design,
}

fn pill_btn(id: SharedString, label: &'static str, primary: bool) -> gpui::Stateful<gpui::Div> {
    let base = div()
        .id(id)
        .h(px(30.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .cursor_pointer();
    if primary {
        base.bg(ZeronTheme::code_bg())
            .border_1()
            .border_color(ZeronTheme::wash(ZeronTheme::ACCENT, 0x55))
            .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
            .child(label)
    } else {
        base.bg(ZeronTheme::tab_pill_bg())
            .text_color(ZeronTheme::text_secondary())
            .hover(|el| el.bg(ZeronTheme::hover_bg()))
            .child(label)
    }
}

pub struct SynapseApp {
    shared: SharedState,
    rt: tokio::runtime::Handle,
    focus_handle: FocusHandle,
    tab: ActiveTab,
    show_sidebar: bool,
    show_changes: bool,
    show_access_menu: bool,
    show_branch_menu: bool,
    show_model_menu: bool,
    /// Last menu closed by an outside click, so its own trigger does not instantly reopen it.
    dismissed_menu: Option<(&'static str, std::time::Instant)>,
    model_query: String,
    model_group: usize,
    model_show_more: bool,
    show_skills_menu: bool,
    skills_query: String,
    show_cmd_palette: bool,
    cmd_query: String,
    cmd_selected: usize,
    show_new_repo_modal: bool,
    new_repo_name: String,
    new_repo_private: bool,
    composer_focused: bool,
    git_input_focused: bool,
    design_input_focused: bool,
    mcp_focus: u8,
    caret_on: bool,
    input_text: String,
    input_cursor: usize,
    input_all_selected: bool,
    other_all_selected: bool,
    chat_scroll: gpui::ScrollHandle,
    dock_input_scroll: gpui::ScrollHandle,
    pending_scroll_bottom: std::cell::Cell<bool>,
    wf_prompt: String,
    git_commit_msg: String,
    design_draft: String,
    mcp_name_input: String,
    mcp_target_input: String,
    settings_tab: SettingsTab,
    prov_name: String,
    prov_url: String,
    prov_key: String,
    prov_models: String,
    selected_node_id: Option<String>,
    selected_patch_idx: usize,
    expanded_activities: std::collections::HashSet<usize>,
    streaming_activity_expanded: bool,
    wf_drag: Option<(String, f32, f32, f32, f32, f32, f32)>,
    wf_pan: (f32, f32),
    wf_pan_drag: Option<(f32, f32, f32, f32)>,
}

impl Focusable for SynapseApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl SynapseApp {
    pub fn new(
        shared: SharedState,
        rt: tokio::runtime::Handle,
        cx: &mut Context<Self>,
    ) -> Self {
        refresh_subscriptions_bg(shared.clone(), &rt);
        refresh_models_bg(shared.clone(), &rt);
        refresh_git_bg(shared.clone(), &rt);

        cx.spawn(async move |this, cx| {
            let mut ticks: u32 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                ticks = ticks.wrapping_add(1);
                let toggle_caret = ticks % 4 == 0;
                let ok = this.update(cx, |app, cx| {
                    let active_bg = app
                        .shared
                        .lock()
                        .map(|s| s.phase.is_running() || s.git_loading || s.streaming_reply.is_some())
                        .unwrap_or(false);
                    if toggle_caret {
                        app.caret_on = !app.caret_on;
                        cx.notify();
                    } else if active_bg {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        let initial_design = shared.lock().unwrap().design_md.clone();
        Self {
            shared,
            rt,
            focus_handle: cx.focus_handle(),
            tab: ActiveTab::Chat,
            show_sidebar: true,
            show_changes: false,
            show_access_menu: false,
            show_branch_menu: false,
            show_model_menu: false,
            dismissed_menu: None,
            model_query: String::new(),
            model_group: 0,
            model_show_more: false,
            show_skills_menu: false,
            skills_query: String::new(),
            show_cmd_palette: false,
            cmd_query: String::new(),
            cmd_selected: 0,
            show_new_repo_modal: false,
            new_repo_name: String::new(),
            new_repo_private: true,
            composer_focused: true,
            git_input_focused: false,
            design_input_focused: false,
            mcp_focus: 0,
            caret_on: true,
            input_text: String::new(),
            input_cursor: 0,
            input_all_selected: false,
            other_all_selected: false,
            chat_scroll: gpui::ScrollHandle::new(),
            dock_input_scroll: gpui::ScrollHandle::new(),
            pending_scroll_bottom: std::cell::Cell::new(true),
            wf_prompt: String::new(),
            git_commit_msg: String::new(),
            design_draft: initial_design,
            mcp_name_input: String::new(),
            mcp_target_input: String::new(),
            settings_tab: SettingsTab::General,
            prov_name: String::new(),
            prov_url: String::new(),
            prov_key: String::new(),
            prov_models: String::new(),
            selected_node_id: None,
            selected_patch_idx: 0,
            expanded_activities: std::collections::HashSet::new(),
            streaming_activity_expanded: false,
            wf_drag: None,
            wf_pan: (0.0, 0.0),
            wf_pan_drag: None,
        }
    }

    fn char_to_byte(s: &str, char_idx: usize) -> usize {
        s.char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(s.len())
    }

    fn insert_at_input_cursor(&mut self, text: &str) {
        let count = self.input_text.chars().count();
        let pos = self.input_cursor.min(count);
        let byte = Self::char_to_byte(&self.input_text, pos);
        self.input_text.insert_str(byte, text);
        self.input_cursor = pos + text.chars().count();
        self.dock_input_scroll.scroll_to_bottom();
    }

    fn backspace_at_input_cursor(&mut self) {
        let count = self.input_text.chars().count();
        let pos = self.input_cursor.min(count);
        if pos > 0 {
            let start = Self::char_to_byte(&self.input_text, pos - 1);
            let end = Self::char_to_byte(&self.input_text, pos);
            self.input_text.replace_range(start..end, "");
            self.input_cursor = pos - 1;
        }
    }

    fn delete_at_input_cursor(&mut self) {
        let count = self.input_text.chars().count();
        let pos = self.input_cursor.min(count);
        if pos < count {
            let start = Self::char_to_byte(&self.input_text, pos);
            let end = Self::char_to_byte(&self.input_text, pos + 1);
            self.input_text.replace_range(start..end, "");
        }
    }

    fn move_cursor_vertical(&mut self, up: bool) {
        let chars: Vec<char> = self.input_text.chars().collect();
        let pos = self.input_cursor.min(chars.len());
        let mut line_starts: Vec<usize> = vec![0];
        for (i, ch) in chars.iter().enumerate() {
            if *ch == '\n' {
                line_starts.push(i + 1);
            }
        }
        let mut cur_line = 0;
        for (li, &start) in line_starts.iter().enumerate() {
            if start <= pos {
                cur_line = li;
            }
        }
        let col = pos - line_starts[cur_line];
        let target_line = if up {
            if cur_line == 0 {
                return;
            }
            cur_line - 1
        } else {
            if cur_line + 1 >= line_starts.len() {
                return;
            }
            cur_line + 1
        };
        let t_start = line_starts[target_line];
        let t_end = if target_line + 1 < line_starts.len() {
            line_starts[target_line + 1] - 1
        } else {
            chars.len()
        };
        self.input_cursor = t_start + col.min(t_end - t_start);
    }

    fn submit_active_input(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            ActiveTab::Chat => {
                let text = self.input_text.trim().to_string();
                let has_att = !self.shared.lock().unwrap().pending_attachments.is_empty();
                if !text.is_empty() || has_att {
                    self.input_text.clear();
                    self.input_cursor = 0;
                    self.input_all_selected = false;
                    self.pending_scroll_bottom.set(true);
                    dispatch_chat_prompt(self.shared.clone(), text, &self.rt);
                    cx.notify();
                }
            }
            ActiveTab::Workflow => {
                let text = self.wf_prompt.trim().to_string();
                if !text.is_empty() {
                    dispatch_run_workflow(self.shared.clone(), text, &self.rt);
                    cx.notify();
                }
            }
            ActiveTab::Git => {
                let msg = self.git_commit_msg.trim().to_string();
                if msg.is_empty() {
                    if let Ok(mut s) = self.shared.lock() {
                        s.status_toast = "Önce bir commit mesajı yaz.".to_string();
                    }
                    cx.notify();
                    return;
                }
                let (root, has_staged) = {
                    let s = self.shared.lock().unwrap();
                    let staged = s.git.changes.iter().any(|c| c.staged);
                    (s.git_root(), staged)
                };
                if let Some(dir) = root {
                    self.git_commit_msg.clear();
                    self.other_all_selected = false;
                    let shared = self.shared.clone();
                    let rt_inner = self.rt.clone();
                    if let Ok(mut s) = shared.lock() {
                        s.status_toast = "Commit oluşturuluyor…".to_string();
                    }
                    self.rt.spawn_blocking(move || {
                        if !has_staged {
                            let _ = crate::git::stage_all(&dir);
                        }
                        let toast = match crate::git::commit(&dir, &msg) {
                            Ok(_) => "Commit oluşturuldu.".to_string(),
                            Err(e) => e,
                        };
                        if let Ok(mut s) = shared.lock() {
                            s.status_toast = toast;
                        }
                        refresh_git_bg(shared, &rt_inner);
                    });
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// Called when the mouse goes down outside an open dropdown: close it.
    fn dismiss_menu(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        match kind {
            "access" => self.show_access_menu = false,
            "branch" => self.show_branch_menu = false,
            "skills" => self.show_skills_menu = false,
            _ => self.show_model_menu = false,
        }
        self.dismissed_menu = Some((kind, std::time::Instant::now()));
        cx.notify();
    }

    /// New open/closed value for a menu's trigger button. If the same click just
    /// dismissed this menu (the click landed on its trigger), keep it closed.
    fn menu_toggle_target(&self, kind: &'static str, open: bool) -> bool {
        let just_dismissed = matches!(
            self.dismissed_menu,
            Some((k, t)) if k == kind && t.elapsed() < Duration::from_millis(600)
        );
        !(open || just_dismissed)
    }

    /// Settings card button: open install / login / logout in a terminal, then watch the
    /// vendor's state until it changes.
    fn run_subscription_action(&mut self, vendor: SubscriptionVendor, cx: &mut Context<Self>) {
        let (state, login_cmd) = {
            let s = self.shared.lock().unwrap();
            match s.accounts.iter().find(|a| a.vendor == vendor) {
                Some(a) => (a.state.clone(), a.login_cmd.clone()),
                None => return,
            }
        };
        let (cmd, reached): (String, fn(&ConnectionState) -> bool) = match state {
            ConnectionState::CliNotFound => (vendor.install_cmd().to_string(), |s| {
                !matches!(s, ConnectionState::CliNotFound)
            }),
            ConnectionState::Connected { .. } => (
                vendor.default_logout_cmd().to_string(),
                |s| !s.is_ready(),
            ),
            _ => (login_cmd, |s| s.is_ready()),
        };
        let msg = match crate::subscriptions::launch_terminal_command(vendor.title(), &cmd) {
            Ok(()) => format!("Terminalde `{cmd}` başlatıldı."),
            Err(e) => e,
        };
        if let Ok(mut s) = self.shared.lock() {
            s.status_toast = msg;
            if let Some(a) = s.accounts.iter_mut().find(|a| a.vendor == vendor) {
                a.state = ConnectionState::Checking;
            }
        }
        watch_vendor_auth_bg(self.shared.clone(), &self.rt, vendor, reached);
        cx.notify();
    }


    fn pick_skill(&mut self, folder: bool) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let dlg = rfd::FileDialog::new().set_title("Skill ekle");
            let picked = if folder {
                dlg.pick_folder()
            } else {
                dlg.add_filter("Markdown", &["md"]).pick_file()
            };
            if let Some(p) = picked {
                if let Ok(mut s) = shared.lock() {
                    s.import_skill(&p);
                }
            }
        });
    }

    fn open_skills_menu(&mut self) {
        self.show_skills_menu = self.menu_toggle_target("skills", self.show_skills_menu);
        self.show_access_menu = false;
        self.show_branch_menu = false;
        self.show_model_menu = false;
        if self.show_skills_menu {
            self.skills_query.clear();
            if let Ok(mut s) = self.shared.lock() {
                s.reload_skills();
            }
        }
    }

    fn skill_row(
        &self,
        id: String,
        skill: crate::skills::Skill,
        checked: bool,
        installed: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = skill.name.clone();
        let dir = skill.dir.clone();
        let accent = gpui::rgb(ZeronTheme::ACCENT_SOFT);
        div()
            .id(SharedString::from(id))
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .hover(|el| el.bg(ZeronTheme::hover_bg()))
            .flex()
            .items_center()
            .gap(px(10.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Ok(mut s) = this.shared.lock() {
                    if installed {
                        s.toggle_skill(&name);
                    } else {
                        s.import_skill(&dir);
                    }
                }
                cx.notify();
            }))
            .child(if installed {
                div()
                    .w(px(15.0))
                    .h(px(15.0))
                    .flex_shrink_0()
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(if checked { accent } else { ZeronTheme::text_muted().into() })
                    .when(checked, |el| el.bg(accent))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(checked, |el| {
                        el.child(lucide("check", 11.0, gpui::rgb(ZeronTheme::CTA_INK)))
                    })
            } else {
                div()
                    .w(px(15.0))
                    .h(px(15.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(lucide("plus", 13.0, ZeronTheme::text_muted()))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(if checked {
                                ZeronTheme::text_primary()
                            } else {
                                ZeronTheme::text_secondary()
                            })
                            .truncate()
                            .child(skill.name.clone()),
                    )
                    .when(!skill.description.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(10.5))
                                .text_color(ZeronTheme::text_muted())
                                .truncate()
                                .child(skill.description.clone()),
                        )
                    }),
            )
    }

    fn render_skills_pill(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.shared.lock().unwrap().selected_skills.len();
        let on = count > 0 || self.show_skills_menu;
        let tint = if on {
            gpui::rgb(ZeronTheme::ACCENT_SOFT)
        } else {
            ZeronTheme::text_secondary().into()
        };
        div()
            .id("composer-skills")
            .h(px(24.0))
            .px(px(10.0))
            .rounded_full()
            .bg(ZeronTheme::input_bg())
            .border_1()
            .border_color(if self.show_skills_menu {
                tint
            } else {
                ZeronTheme::divider()
            })
            .flex()
            .items_center()
            .gap(px(5.0))
            .text_size(px(11.0))
            .text_color(tint)
            .cursor_pointer()
            .hover(|el| el.text_color(ZeronTheme::text_primary()))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.open_skills_menu();
                cx.notify();
            }))
            .child(lucide("sparkles", 12.0, tint))
            .child(if count > 0 {
                format!("{} · {count}", self.tr("Skill", "Skills"))
            } else {
                self.tr("Skill seç", "Select skills").to_string()
            })
    }

    fn render_skills_menu(
        &self,
        top: Option<f32>,
        bottom: Option<f32>,
        left: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (installed, external, selected) = {
            let s = self.shared.lock().unwrap();
            (
                s.skills.clone(),
                s.external_skills.clone(),
                s.selected_skills.clone(),
            )
        };
        let q = self.skills_query.trim().to_lowercase();
        let hit = |s: &crate::skills::Skill| {
            q.is_empty()
                || s.name.to_lowercase().contains(&q)
                || s.description.to_lowercase().contains(&q)
        };
        let inst: Vec<_> = installed.iter().filter(|s| hit(s)).cloned().collect();
        let ext: Vec<_> = external.iter().filter(|s| hit(s)).cloned().collect();

        let header = |text: &'static str| {
            div()
                .px(px(8.0))
                .pt(px(6.0))
                .pb(px(2.0))
                .text_size(px(10.0))
                .text_color(ZeronTheme::text_muted())
                .child(text)
        };
        let note = |text: &'static str| {
            div()
                .px(px(10.0))
                .py(px(8.0))
                .text_size(px(11.5))
                .text_color(ZeronTheme::text_muted())
                .child(text)
        };

        let mut list = div()
            .id("skills-list")
            .max_h(px(190.0))
            .overflow_y_scroll()
            .p(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0));
        if installed.is_empty() && external.is_empty() {
            list = list.child(note(self.tr(
                "Henüz skill eklenmedi. Aşağıdan bir klasör ya da SKILL.md ekle.",
                "No skills yet. Add a folder or SKILL.md below.",
            )));
        } else if inst.is_empty() && ext.is_empty() {
            list = list.child(note(self.tr("Sonuç yok", "No results")));
        }
        if !inst.is_empty() {
            list = list.child(header(self.tr("Eklenenler", "Added")));
            for (i, s) in inst.into_iter().enumerate() {
                let checked = selected.contains(&s.name);
                list = list.child(self.skill_row(format!("skill-i-{i}"), s, checked, true, cx));
            }
        }
        if !ext.is_empty() {
            list = list.child(header(self.tr("Bulundu (eklemek için tıkla)", "Found (click to add)")));
            for (i, s) in ext.into_iter().enumerate() {
                list = list.child(self.skill_row(format!("skill-e-{i}"), s, false, false, cx));
            }
        }

        let search = div()
            .h(px(34.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .border_b_1()
            .border_color(ZeronTheme::divider())
            .child(lucide("search", 13.0, ZeronTheme::text_muted()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .text_size(px(12.5))
                    .child(if self.skills_query.is_empty() {
                        div()
                            .text_color(ZeronTheme::text_muted())
                            .child(self.tr("Skill ara…", "Search skills…"))
                    } else {
                        div()
                            .text_color(ZeronTheme::text_primary())
                            .child(self.skills_query.clone())
                    })
                    .child(self.render_caret()),
            );

        let add_btn = |id: &'static str, label: &'static str, folder: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_1()
                .h(px(26.0))
                .rounded(px(7.0))
                .bg(ZeronTheme::input_bg())
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .text_size(px(11.0))
                .text_color(ZeronTheme::text_secondary())
                .cursor_pointer()
                .hover(|el| el.bg(ZeronTheme::hover_bg()).text_color(ZeronTheme::text_primary()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.pick_skill(folder);
                    cx.notify();
                }))
                .child(lucide("plus", 12.0, ZeronTheme::text_muted()))
                .child(label)
        };
        let footer = div()
            .p(px(6.0))
            .border_t_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .gap(px(6.0))
            .child(add_btn("skill-add-dir", self.tr("Klasör ekle", "Add folder"), true, cx))
            .child(add_btn("skill-add-file", self.tr("SKILL.md ekle", "Add SKILL.md"), false, cx));

        div()
            .id("skills-menu")
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_menu("skills", cx)))
            .absolute()
            .when_some(top, |el, t| el.top(px(t)))
            .when_some(bottom, |el, b| el.bottom(px(b)))
            .left(px(left))
            .w(px(320.0))
            .rounded(px(12.0))
            .overflow_hidden()
            .bg(ZeronTheme::composer_outer())
            .border_1()
            .border_color(ZeronTheme::composer_outer_border())
            .flex()
            .flex_col()
            .child(search)
            .child(list)
            .child(footer)
    }

    /// Start the model picker on the group of the currently selected model, with an empty search.
    fn reset_model_picker(&mut self) {
        self.model_query.clear();
        self.model_show_more = false;
        refresh_models_bg(self.shared.clone(), &self.rt);
        let s = self.shared.lock().unwrap();
        self.model_group = if s.council_mode {
            0
        } else if let Some(cid) = &s.direct_custom_id {
            4 + s
                .custom_providers
                .iter()
                .position(|p| &p.id == cid)
                .unwrap_or(0)
        } else {
            1 + SubscriptionVendor::all()
                .iter()
                .position(|v| *v == s.direct_vendor)
                .unwrap_or(0)
        };
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if (mods.control || mods.platform) && key == "p" {
            self.show_cmd_palette = !self.show_cmd_palette;
            self.show_new_repo_modal = false;
            self.cmd_query.clear();
            self.cmd_selected = 0;
            self.show_access_menu = false;
            self.show_branch_menu = false;
            self.show_model_menu = false;
            self.show_skills_menu = false;
            cx.notify();
            return;
        }

        if self.show_new_repo_modal {
            if mods.control || mods.platform {
                match key {
                    "a" => {
                        self.other_all_selected = !self.new_repo_name.is_empty();
                        cx.notify();
                        return;
                    }
                    "c" => {
                        if !self.new_repo_name.is_empty() {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                self.new_repo_name.clone(),
                            ));
                        }
                        return;
                    }
                    "x" => {
                        if !self.new_repo_name.is_empty() {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                self.new_repo_name.clone(),
                            ));
                            self.new_repo_name.clear();
                            self.other_all_selected = false;
                            cx.notify();
                        }
                        return;
                    }
                    "v" => {
                        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                            if self.other_all_selected {
                                self.new_repo_name.clear();
                                self.other_all_selected = false;
                            }
                            self.new_repo_name.push_str(text.trim());
                            cx.notify();
                        }
                        return;
                    }
                    _ => return,
                }
            }
            match key {
                "escape" => {
                    self.show_new_repo_modal = false;
                    self.other_all_selected = false;
                }
                "enter" => {
                    self.other_all_selected = false;
                    self.submit_new_repo_modal(cx);
                }
                "backspace" | "delete" => {
                    if self.other_all_selected {
                        self.new_repo_name.clear();
                        self.other_all_selected = false;
                    } else if key == "backspace" {
                        self.new_repo_name.pop();
                    }
                }
                _ => {
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                            if self.other_all_selected {
                                self.new_repo_name.clear();
                                self.other_all_selected = false;
                            }
                            self.new_repo_name.push_str(ch);
                        }
                    }
                }
            }
            cx.notify();
            return;
        }

        if self.show_cmd_palette {
            let total = self.filtered_commands().len();
            match key {
                "escape" => {
                    self.show_cmd_palette = false;
                }
                "up" => {
                    if total > 0 {
                        self.cmd_selected = self.cmd_selected.saturating_sub(1);
                    }
                }
                "down" => {
                    if total > 0 {
                        self.cmd_selected = (self.cmd_selected + 1).min(total - 1);
                    }
                }
                "enter" => {
                    let items = self.filtered_commands();
                    if let Some(cmd) = items.get(self.cmd_selected.min(items.len().saturating_sub(1)))
                    {
                        let id = cmd.0.clone();
                        self.execute_command(&id, _window, cx);
                    }
                    self.show_cmd_palette = false;
                }
                "backspace" => {
                    self.cmd_query.pop();
                    self.cmd_selected = 0;
                }
                "v" if mods.control || mods.platform => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.cmd_query.push_str(text.trim());
                        self.cmd_selected = 0;
                    }
                }
                _ => {
                    if !mods.control && !mods.platform {
                        if let Some(ch) = ev.keystroke.key_char.as_deref() {
                            if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                                self.cmd_query.push_str(ch);
                                self.cmd_selected = 0;
                            }
                        } else if key == "space" {
                            self.cmd_query.push(' ');
                            self.cmd_selected = 0;
                        }
                    }
                }
            }
            cx.notify();
            return;
        }

        if self.show_model_menu || self.show_skills_menu {
            let skills = self.show_skills_menu;
            match key {
                "escape" => {
                    self.show_model_menu = false;
                    self.show_skills_menu = false;
                }
                "backspace" => {
                    if skills {
                        self.skills_query.pop();
                    } else {
                        self.model_query.pop();
                    }
                }
                "v" if mods.control || mods.platform => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        if skills {
                            self.skills_query.push_str(text.trim());
                        } else {
                            self.model_query.push_str(text.trim());
                        }
                    }
                }
                _ => {
                    if !mods.control && !mods.platform {
                        if let Some(ch) = ev.keystroke.key_char.as_deref() {
                            if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                                if skills {
                                    self.skills_query.push_str(ch);
                                } else {
                                    self.model_query.push_str(ch);
                                }
                            }
                        }
                    }
                }
            }
            cx.notify();
            return;
        }

        let to_design = self.tab == ActiveTab::Settings && self.design_input_focused;
        let to_mcp =self.tab == ActiveTab::Settings && !to_design && self.mcp_focus > 0;
        let to_chat = self.tab == ActiveTab::Chat && !to_design && !to_mcp;
        if !to_chat && (mods.control || mods.platform) {
            match key {
                "a" => {
                    let is_non_empty = if to_design {
                        !self.design_draft.is_empty()
                    } else if to_mcp {
                        !self.mcp_buf().is_empty()
                    } else {
                        match self.tab {
                            ActiveTab::Workflow => !self.wf_prompt.is_empty(),
                            ActiveTab::Git => !self.git_commit_msg.is_empty(),
                            _ => false,
                        }
                    };
                    if is_non_empty {
                        self.other_all_selected = true;
                        cx.notify();
                    }
                    return;
                }
                "c" => {
                    let text = if to_design {
                        self.design_draft.clone()
                    } else if to_mcp {
                        self.mcp_buf().clone()
                    } else {
                        match self.tab {
                            ActiveTab::Workflow => self.wf_prompt.clone(),
                            ActiveTab::Git => self.git_commit_msg.clone(),
                            _ => String::new(),
                        }
                    };
                    if !text.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    }
                    return;
                }
                "x" => {
                    let buf = if to_design {
                        &mut self.design_draft
                    } else if to_mcp {
                        self.mcp_buf()
                    } else {
                        match self.tab {
                            ActiveTab::Workflow => &mut self.wf_prompt,
                            ActiveTab::Git => &mut self.git_commit_msg,
                            _ => &mut self.input_text,
                        }
                    };
                    if !buf.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(buf.clone()));
                        buf.clear();
                        self.other_all_selected = false;
                        cx.notify();
                    }
                    return;
                }
                _ => {}
            }
        }
        if to_chat && (mods.control || mods.platform) {
            match key {
                "a" => {
                    if !self.input_text.is_empty() {
                        self.input_all_selected = true;
                        self.input_cursor = self.input_text.chars().count();
                        cx.notify();
                    }
                    return;
                }
                "c" => {
                    if !self.input_text.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            self.input_text.clone(),
                        ));
                    }
                    return;
                }
                "x" => {
                    if self.input_all_selected && !self.input_text.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            self.input_text.clone(),
                        ));
                        self.input_text.clear();
                        self.input_cursor = 0;
                        self.input_all_selected = false;
                        cx.notify();
                    }
                    return;
                }
                _ => {}
            }
        }
        if to_chat && !mods.control && !mods.platform {
            match key {
                "left" => {
                    self.input_all_selected = false;
                    self.input_cursor = self.input_cursor.saturating_sub(1);
                    cx.notify();
                    return;
                }
                "right" => {
                    self.input_all_selected = false;
                    let max = self.input_text.chars().count();
                    self.input_cursor = (self.input_cursor + 1).min(max);
                    cx.notify();
                    return;
                }
                "up" => {
                    self.input_all_selected = false;
                    self.move_cursor_vertical(true);
                    cx.notify();
                    return;
                }
                "down" => {
                    self.input_all_selected = false;
                    self.move_cursor_vertical(false);
                    cx.notify();
                    return;
                }
                "home" => {
                    self.input_all_selected = false;
                    let chars: Vec<char> = self.input_text.chars().collect();
                    let mut p = self.input_cursor.min(chars.len());
                    while p > 0 && chars[p - 1] != '\n' {
                        p -= 1;
                    }
                    self.input_cursor = p;
                    cx.notify();
                    return;
                }
                "end" => {
                    self.input_all_selected = false;
                    let chars: Vec<char> = self.input_text.chars().collect();
                    let mut p = self.input_cursor.min(chars.len());
                    while p < chars.len() && chars[p] != '\n' {
                        p += 1;
                    }
                    self.input_cursor = p;
                    cx.notify();
                    return;
                }
                "delete" => {
                    if self.input_all_selected {
                        self.input_text.clear();
                        self.input_cursor = 0;
                        self.input_all_selected = false;
                    } else {
                        self.delete_at_input_cursor();
                    }
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        if key == "enter" {
            if mods.shift || to_design {
                if to_chat {
                    self.insert_at_input_cursor("\n");
                } else {
                    let buf = if to_design {
                        &mut self.design_draft
                    } else {
                        match self.tab {
                            ActiveTab::Workflow => &mut self.wf_prompt,
                            ActiveTab::Git => &mut self.git_commit_msg,
                            _ => &mut self.input_text,
                        }
                    };
                    buf.push('\n');
                }
                cx.notify();
                return;
            }
            if to_mcp {
                match self.mcp_focus {
                    3..=5 => self.mcp_focus += 1,
                    6 => self.add_custom_provider(cx),
                    _ => self.add_mcp_server(cx),
                }
                cx.notify();
                return;
            }
            self.submit_active_input(cx);
            return;
        }
        if key == "backspace" || key == "delete" {
            if to_chat {
                if self.input_all_selected {
                    self.input_text.clear();
                    self.input_cursor = 0;
                    self.input_all_selected = false;
                } else if key == "backspace" {
                    self.backspace_at_input_cursor();
                } else {
                    self.delete_at_input_cursor();
                }
            } else {
                let clear_all = self.other_all_selected;
                self.other_all_selected = false;
                let buf = if to_design {
                    &mut self.design_draft
                } else if to_mcp {
                    self.mcp_buf()
                } else {
                    match self.tab {
                        ActiveTab::Workflow => &mut self.wf_prompt,
                        ActiveTab::Git => &mut self.git_commit_msg,
                        _ => &mut self.input_text,
                    }
                };
                if clear_all {
                    buf.clear();
                } else if key == "backspace" {
                    buf.pop();
                }
            }
            cx.notify();
            return;
        }
        if (mods.control || mods.platform) && key == "v" {
            if let Some(item) = cx.read_from_clipboard() {
                if to_chat {
                    let mut attached_any = false;
                    for entry in item.entries() {
                        match entry {
                            gpui::ClipboardEntry::Image(img) => {
                                let dir = crate::state::config_dir().join("attachments");
                                let _ = std::fs::create_dir_all(&dir);
                                let ts = chrono::Local::now().format("%Y%m%d_%H%M%S_%3f");
                                let ext = img.format.extension();
                                let path = dir.join(format!("screenshot_{ts}.{ext}"));
                                if std::fs::write(&path, &img.bytes).is_ok() {
                                    if let Ok(mut s) = self.shared.lock() {
                                        let att = crate::state::ChatAttachment::from_path(path);
                                        s.status_toast = format!("{} yapıştırıldı.", att.name);
                                        s.pending_attachments.push(att);
                                    }
                                    attached_any = true;
                                }
                            }
                            gpui::ClipboardEntry::ExternalPaths(paths) => {
                                if let Ok(mut s) = self.shared.lock() {
                                    for p in &paths.0 {
                                        if p.is_file() {
                                            let att = crate::state::ChatAttachment::from_path(p.clone());
                                            if !s.pending_attachments.iter().any(|x| x.path == att.path) {
                                                s.pending_attachments.push(att);
                                                attached_any = true;
                                            }
                                        }
                                    }
                                    if attached_any {
                                        s.status_toast = "Dosya/görsel yapıştırıldı.".to_string();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if attached_any {
                        cx.notify();
                        return;
                    }
                }
                if let Some(text) = item.text() {
                    if to_chat {
                        if self.input_all_selected {
                            self.input_text.clear();
                            self.input_cursor = 0;
                            self.input_all_selected = false;
                        }
                        self.insert_at_input_cursor(&text);
                    } else {
                        let clear_all = self.other_all_selected;
                        self.other_all_selected = false;
                        let buf = if to_design {
                            &mut self.design_draft
                        } else if to_mcp {
                            self.mcp_buf()
                        } else {
                            match self.tab {
                                ActiveTab::Workflow => &mut self.wf_prompt,
                                ActiveTab::Git => &mut self.git_commit_msg,
                                _ => &mut self.input_text,
                            }
                        };
                        if clear_all {
                            buf.clear();
                        }
                        buf.push_str(&text);
                    }
                    cx.notify();
                }
            }
            return;
        }
        if (mods.control || mods.platform) && key == "n" {
            if let Ok(mut s) = self.shared.lock() {
                s.new_chat();
            }
            self.tab = ActiveTab::Chat;
            cx.notify();
            return;
        }
        if (mods.control || mods.platform) && key == "b" {
            self.show_sidebar = !self.show_sidebar;
            cx.notify();
            return;
        }
        if mods.control || mods.platform || mods.alt {
            return;
        }
        if let Some(ch) = &ev.keystroke.key_char {
            if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                if to_chat {
                    if self.input_all_selected {
                        self.input_text.clear();
                        self.input_cursor = 0;
                        self.input_all_selected = false;
                    }
                    self.insert_at_input_cursor(ch);
                } else {
                    let clear_all = self.other_all_selected;
                    self.other_all_selected = false;
                    let buf = if to_design {
                        &mut self.design_draft
                    } else if to_mcp {
                        self.mcp_buf()
                    } else {
                        match self.tab {
                            ActiveTab::Workflow => &mut self.wf_prompt,
                            ActiveTab::Git => &mut self.git_commit_msg,
                            _ => &mut self.input_text,
                        }
                    };
                    if clear_all {
                        buf.clear();
                    }
                    buf.push_str(ch);
                }
                cx.notify();
            }
        }
    }

    fn render_branch_menu(&self, is_hero: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_repo, active_branch, branches, local_repos, remote_repos, active_root) = {
            let s = self.shared.lock().unwrap();
            (
                s.git.is_repo,
                s.git.branch.clone(),
                s.git.branches.clone(),
                s.git.local_repos.clone(),
                s.git.remote_repos.clone(),
                s.git_root(),
            )
        };

        let mut repo_col = div()
            .id("repo-picker-col")
            .w(px(210.0))
            .max_h(px(260.0))
            .overflow_y_scroll()
            .pr(px(6.0))
            .border_r_1()
            .border_color(ZeronTheme::border())
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .id("repo-pick-local-dir")
                    .px(px(8.0))
                    .py(px(6.0))
                    .mb(px(4.0))
                    .rounded(px(7.0))
                    .bg(ZeronTheme::tab_pill_bg())
                    .cursor_pointer()
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.show_branch_menu = false;
                        this.pick_workspace(cx);
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_primary())
                    .child(lucide("folder", 12.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                    .child(self.tr("Bilgisayardan Klasör Seç…", "Browse Local Folder…")),
            )
            .child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .text_size(px(10.0))
                    .text_color(ZeronTheme::text_muted())
                    .child("REPOSITORIES"),
            );

        if local_repos.is_empty() {
            repo_col = repo_col.child(
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_size(px(11.0))
                    .text_color(ZeronTheme::text_muted())
                    .child("Yerel repo bulunamadı."),
            );
        } else {
            for repo in local_repos.iter().take(16) {
                let rpath = repo.path.clone();
                let rname = repo.name.clone();
                let active = active_root.as_ref() == Some(&repo.path);
                repo_col = repo_col.child(
                    div()
                        .id(SharedString::from(format!("repo-opt-{}", repo.name)))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(7.0))
                        .cursor_pointer()
                        .bg(if active {
                            ZeronTheme::active_row_bg()
                        } else {
                            gpui::transparent_black().into()
                        })
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Ok(mut s) = this.shared.lock() {
                                s.workspace_root = Some(rpath.clone());
                                s.status_toast = format!("Repo: {rname}");
                            }
                            refresh_git_bg(this.shared.clone(), &this.rt);
                            cx.notify();
                        }))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .flex_1()
                                .child(lucide(
                                    "folder",
                                    12.0,
                                    if active {
                                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                    } else {
                                        ZeronTheme::text_secondary()
                                    },
                                ))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(11.5))
                                        .text_color(if active {
                                            ZeronTheme::text_primary()
                                        } else {
                                            ZeronTheme::text_secondary()
                                        })
                                        .child(repo.name.clone()),
                                ),
                        )
                        .when(active, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .child("✓"),
                            )
                        }),
                );
            }
        }

        let mut branch_col = div()
            .id("branch-picker-col")
            .w(px(210.0))
            .max_h(px(260.0))
            .overflow_y_scroll()
            .pl(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(ZeronTheme::text_muted())
                            .child("DALLAR"),
                    )
                    .child(
                        div()
                            .id("br-menu-refresh")
                            .text_size(px(10.0))
                            .text_color(ZeronTheme::text_secondary())
                            .cursor_pointer()
                            .hover(|el| el.text_color(ZeronTheme::text_primary()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                refresh_git_bg(this.shared.clone(), &this.rt);
                                cx.notify();
                            }))
                            .child("Yenile"),
                    ),
            );

        if is_repo && !branches.is_empty() {
            for br in branches.iter().take(16) {
                let bname = br.clone();
                let active = br == &active_branch;
                branch_col = branch_col.child(
                    div()
                        .id(SharedString::from(format!("br-opt-{br}")))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(7.0))
                        .cursor_pointer()
                        .bg(if active {
                            ZeronTheme::active_row_bg()
                        } else {
                            gpui::transparent_black().into()
                        })
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let shared = this.shared.clone();
                            let rt = this.rt.clone();
                            let b = bname.clone();
                            this.rt.spawn_blocking(move || {
                                let root = shared.lock().ok().and_then(|s| s.git_root());
                                if let Some(dir) = root {
                                    let msg = match crate::git::checkout_branch(&dir, &b) {
                                        Ok(_) => format!("Branch: {b}"),
                                        Err(e) => e,
                                    };
                                    if let Ok(mut s) = shared.lock() {
                                        s.status_toast = msg;
                                    }
                                    refresh_git_bg(shared, &rt);
                                }
                            });
                            this.show_branch_menu = false;
                            cx.notify();
                        }))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .flex_1()
                                .child(lucide(
                                    "git-branch",
                                    12.0,
                                    if active {
                                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                    } else {
                                        ZeronTheme::text_secondary()
                                    },
                                ))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(11.5))
                                        .text_color(if active {
                                            ZeronTheme::text_primary()
                                        } else {
                                            ZeronTheme::text_secondary()
                                        })
                                        .child(br.clone()),
                                ),
                        )
                        .when(active, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .child("✓"),
                            )
                        }),
                );
            }
        } else {
            branch_col = branch_col.child(
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_size(px(11.0))
                    .text_color(ZeronTheme::text_muted())
                    .child("Bir repository seç."),
            );
        }

        if !remote_repos.is_empty() {
            repo_col = repo_col.child(
                div()
                    .mt(px(4.0))
                    .px(px(8.0))
                    .py(px(3.0))
                    .text_size(px(9.5))
                    .text_color(ZeronTheme::text_muted())
                    .child("GITHUB (PUBLIC & PRIVATE)"),
            );
            for rr in remote_repos.iter().take(40) {
                if local_repos.iter().any(|lr| lr.name.eq_ignore_ascii_case(&rr.name)) {
                    continue;
                }
                let rurl = rr.url.clone();
                let rname = rr.name.clone();
                let badge = if rr.is_private { "priv" } else { "pub" };
                let badge_col = if rr.is_private {
                    ZeronTheme::AMBER
                } else {
                    ZeronTheme::TEAL
                };
                repo_col = repo_col.child(
                    div()
                        .id(SharedString::from(format!("gh-repo-{}", rr.full_name)))
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(7.0))
                        .cursor_pointer()
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let shared = this.shared.clone();
                            let rt = this.rt.clone();
                            let url = rurl.clone();
                            let name = rname.clone();
                            if let Ok(mut s) = shared.lock() {
                                s.status_toast = format!("Klonlanıyor: {name}…");
                            }
                            this.rt.spawn_blocking(move || {
                                let parent = shared
                                    .lock()
                                    .ok()
                                    .and_then(|s| s.git_root())
                                    .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
                                    .or_else(|| std::env::current_dir().ok());
                                if let Some(dir) = parent {
                                    match crate::git::clone_repo(&dir, &url) {
                                        Ok(cloned) => {
                                            if let Ok(mut s) = shared.lock() {
                                                s.workspace_root = Some(cloned);
                                                s.status_toast = format!("Açıldı: {name}");
                                            }
                                            refresh_git_bg(shared, &rt);
                                        }
                                        Err(e) => {
                                            if let Ok(mut s) = shared.lock() {
                                                s.status_toast = e;
                                            }
                                        }
                                    }
                                }
                            });
                            this.show_branch_menu = false;
                            cx.notify();
                        }))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(ZeronTheme::text_secondary())
                                .child(rr.name.clone()),
                        )
                        .child(
                            div()
                                .px(px(4.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(ZeronTheme::wash(badge_col, 0x22))
                                .text_size(px(9.0))
                                .text_color(gpui::rgb(badge_col))
                                .child(badge),
                        ),
                );
            }
        }

        div()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_menu("branch", cx)))
            .absolute()
            .when(is_hero, |el| el.bottom(px(164.0)))
            .when(!is_hero, |el| el.bottom(px(32.0)))
            .left(px(8.0))
            .w(px(460.0))
            .p(px(8.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::composer_outer())
            .border_1()
            .border_color(ZeronTheme::composer_outer_border())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().flex().gap(px(4.0)).child(repo_col).child(branch_col))
            .child(
                div()
                    .id("br-open-git-page")
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(ZeronTheme::border())
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(7.0))
                    .cursor_pointer()
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.show_branch_menu = false;
                        refresh_git_bg(this.shared.clone(), &this.rt);
                        this.tab = ActiveTab::Git;
                        cx.notify();
                    }))
                    .text_size(px(11.5))
                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                    .child("Git & Pull Requests sayfasını aç →"),
            )
    }

    fn active_direct_label(&self) -> String {
        let s = self.shared.lock().unwrap();
        if let Some(cid) = &s.direct_custom_id {
            let pname = s
                .custom_providers
                .iter()
                .find(|p| &p.id == cid)
                .map(|p| p.name.as_str())
                .unwrap_or("Custom");
            format!("{pname} · {}", s.direct_model)
        } else {
            format!("{} · {}", s.direct_vendor.title(), s.direct_model)
        }
    }

    fn render_model_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        #[derive(Clone)]
        enum PickItem {
            Council,
            Vendor(SubscriptionVendor, String, String, bool), // vendor, model id, label, "show more"
            Custom(String, String, String), // provider id, provider name, model
        }

        let (council_mode, direct_vendor, direct_custom_id, direct_model, effort, custom_providers, catalog) = {
            let s = self.shared.lock().unwrap();
            (
                s.council_mode,
                s.direct_vendor,
                s.direct_custom_id.clone(),
                s.direct_model.clone(),
                s.effort,
                s.custom_providers.clone(),
                s.model_catalog.clone(),
            )
        };

        // Rail groups: (glyph, title, items). Glyph "" = council icon.
        let mut groups: Vec<(String, String, Vec<PickItem>)> = vec![(
            String::new(),
            "Konsey".to_string(),
            vec![PickItem::Council],
        )];
        for vendor in SubscriptionVendor::all() {
            let glyph = match vendor {
                SubscriptionVendor::Codex => "icon:openai",
                SubscriptionVendor::ClaudeCode => "icon:claude",
                SubscriptionVendor::AntigravityCli => "icon:antigravity",
            };
            let models = catalog.get(&vendor).cloned().unwrap_or_default();
            groups.push((
                glyph.to_string(),
                vendor.title().to_string(),
                models
                    .into_iter()
                    .map(|m| PickItem::Vendor(vendor, m.id, m.label, m.more))
                    .collect(),
            ));
        }
        for prov in &custom_providers {
            let glyph = prov
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());
            groups.push((
                glyph,
                prov.name.clone(),
                prov.models
                    .iter()
                    .map(|m| PickItem::Custom(prov.id.clone(), prov.name.clone(), m.clone()))
                    .collect(),
            ));
        }

        let sel = self.model_group.min(groups.len() - 1);
        let query = self.model_query.trim().to_lowercase();
        let searching = !query.is_empty();
        let label_of = |it: &PickItem| -> String {
            match it {
                PickItem::Council => "Konsey Modu (3 Ajan)".to_string(),
                PickItem::Vendor(_, _, label, _) => label.clone(),
                PickItem::Custom(_, _, m) => m.clone(),
            }
        };
        let owner_of = |it: &PickItem| -> String {
            match it {
                PickItem::Council => "Konsey".to_string(),
                PickItem::Vendor(v, ..) => v.title().to_string(),
                PickItem::Custom(_, n, _) => n.clone(),
            }
        };
        let id_of = |it: &PickItem| -> String {
            match it {
                PickItem::Council => String::new(),
                PickItem::Vendor(_, id, ..) => id.clone(),
                PickItem::Custom(_, _, m) => m.clone(),
            }
        };
        let is_more = |it: &PickItem| matches!(it, PickItem::Vendor(_, _, _, true));
        let mut items: Vec<PickItem> = if searching {
            groups
                .iter()
                .flat_map(|g| g.2.iter().cloned())
                .filter(|it| {
                    label_of(it).to_lowercase().contains(&query)
                        || id_of(it).to_lowercase().contains(&query)
                        || owner_of(it).to_lowercase().contains(&query)
                })
                .collect()
        } else {
            groups[sel].2.clone()
        };
        let has_more = !searching && items.iter().any(|it| is_more(it));
        let show_more_btn = has_more && !self.model_show_more;
        if show_more_btn {
            items.retain(|it| !is_more(it));
        }

        // Left rail
        let mut rail = div()
            .w(px(42.0))
            .py(px(6.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .border_r_1()
            .border_color(ZeronTheme::divider());
        for (gi, (glyph, _, _)) in groups.iter().enumerate() {
            let active = !searching && gi == sel;
            let icon_name: Option<&'static str> = match glyph.as_str() {
                "" => Some("users"),
                "icon:openai" => Some("openai"),
                "icon:claude" => Some("claude"),
                "icon:antigravity" => Some("antigravity"),
                _ => None,
            };
            let glyph_el = if let Some(icon) = icon_name {
                lucide(
                    icon,
                    16.0,
                    if active {
                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                    } else {
                        ZeronTheme::text_secondary().into()
                    },
                )
                .into_any_element()
            } else {
                div()
                    .text_size(px(13.0))
                    .text_color(if active {
                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                    } else {
                        ZeronTheme::text_secondary().into()
                    })
                    .child(glyph.clone())
                    .into_any_element()
            };
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("mdl-rail-{gi}")))
                    .relative()
                    .w(px(32.0))
                    .h(px(32.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(if active {
                        ZeronTheme::tab_pill_bg()
                    } else {
                        gpui::transparent_black().into()
                    })
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.model_group = gi;
                        this.model_show_more = false;
                        this.model_query.clear();
                        cx.notify();
                    }))
                    .child(glyph_el)
                    .when(active, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(-7.0))
                                .top(px(8.0))
                                .w(px(2.0))
                                .h(px(16.0))
                                .rounded(px(1.0))
                                .bg(gpui::rgb(ZeronTheme::ACCENT_SOFT)),
                        )
                    }),
            );
        }
        rail = rail.child(div().flex_1()).child(
            div()
                .id("mdl-rail-add")
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|el| el.bg(ZeronTheme::hover_bg()))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.show_model_menu = false;
                    this.tab = ActiveTab::Settings;
                    this.settings_tab = SettingsTab::Providers;
                    cx.notify();
                }))
                .child(lucide("plus", 14.0, ZeronTheme::text_muted())),
        );

        // Search row
        let search = div()
            .h(px(34.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .border_b_1()
            .border_color(ZeronTheme::divider())
            .child(lucide("search", 13.0, ZeronTheme::text_muted()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .text_size(px(12.5))
                    .child(if self.model_query.is_empty() {
                        div()
                            .text_color(ZeronTheme::text_muted())
                            .child(self.tr("Model ara…", "Search models…"))
                    } else {
                        div()
                            .text_color(ZeronTheme::text_primary())
                            .child(self.model_query.clone())
                    })
                    .child(self.render_caret()),
            );

        // Model list
        let mut list = div()
            .id("model-picker-list")
            .max_h(px(184.0))
            .overflow_y_scroll()
            .p(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0));
        if items.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_muted())
                    .child(self.tr("Sonuç yok", "No results")),
            );
        }
        for (ii, it) in items.iter().enumerate() {
            let active = match it {
                PickItem::Council => council_mode,
                PickItem::Vendor(v, m, ..) => {
                    !council_mode
                        && direct_custom_id.is_none()
                        && direct_vendor == *v
                        && direct_model == *m
                }
                PickItem::Custom(id, _, m) => {
                    !council_mode
                        && direct_custom_id.as_deref() == Some(id.as_str())
                        && direct_model == *m
                }
            };
            let label = label_of(it);
            let owner = owner_of(it);
            let row_icon: Option<&'static str> = match it {
                PickItem::Council => Some("users"),
                PickItem::Vendor(SubscriptionVendor::Codex, ..) => Some("openai"),
                PickItem::Vendor(SubscriptionVendor::ClaudeCode, ..) => Some("claude"),
                PickItem::Vendor(SubscriptionVendor::AntigravityCli, ..) => Some("antigravity"),
                PickItem::Custom(..) => None,
            };
            let pick = it.clone();
            list = list.child(
                div()
                    .id(SharedString::from(format!("mdl-item-{ii}")))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if active {
                        ZeronTheme::active_row_bg()
                    } else {
                        gpui::transparent_black().into()
                    })
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Ok(mut s) = this.shared.lock() {
                            match &pick {
                                PickItem::Council => {
                                    s.council_mode = true;
                                }
                                PickItem::Vendor(v, id, label, _) => {
                                    s.council_mode = false;
                                    s.direct_custom_id = None;
                                    s.direct_vendor = *v;
                                    s.direct_model = id.clone();
                                    s.status_toast = format!("Model: {} · {label}", v.title());
                                }
                                PickItem::Custom(id, name, m) => {
                                    s.council_mode = false;
                                    s.direct_custom_id = Some(id.clone());
                                    s.direct_model = m.clone();
                                    s.status_toast = format!("Model: {name} · {m}");
                                }
                            }
                        }
                        this.show_model_menu = false;
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .min_w_0()
                            .when_some(row_icon, |el, icon| {
                                el.child(lucide(
                                    icon,
                                    14.0,
                                    if active {
                                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                    } else {
                                        ZeronTheme::text_muted().into()
                                    },
                                ))
                            })
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(if active {
                                        ZeronTheme::text_primary()
                                    } else {
                                        ZeronTheme::text_secondary()
                                    })
                                    .child(label),
                            )
                            .when(searching, |el| {
                                el.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(ZeronTheme::text_muted())
                                        .child(owner),
                                )
                            }),
                    )
                    .when(active, |el| {
                        el.child(lucide("check", 13.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                    }),
            );
        }

        if show_more_btn {
            list = list.child(
                div()
                    .id("mdl-show-more")
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .text_size(px(12.0))
                    .text_color(ZeronTheme::text_muted())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.model_show_more = true;
                        cx.notify();
                    }))
                    .child(self.tr("Daha fazla göster", "Show more")),
            );
        }

        // Thinking depth: one compact slider (header + track) instead of a row of pills.
        let levels = [
            EffortLevel::Low,
            EffortLevel::Medium,
            EffortLevel::High,
            EffortLevel::Max,
        ];
        let eff_idx = levels.iter().position(|l| *l == effort).unwrap_or(1);
        let frac = |i: usize| i as f32 / 3.0;
        let eff_label = match effort {
            EffortLevel::Low => self.tr("Hızlı", "Fast"),
            EffortLevel::Medium => self.tr("Dengeli", "Balanced"),
            EffortLevel::High => self.tr("Derin", "Deep"),
            EffortLevel::Max => self.tr("Maksimum", "Maximum"),
        };
        let accent = gpui::rgb(ZeronTheme::ACCENT_SOFT);

        // Invisible hit areas: press or drag across them to pick a level.
        let mut segs = div().absolute().left(px(0.0)).top(px(0.0)).size_full().flex();
        for (i, lv) in levels.iter().copied().enumerate() {
            segs = segs.child(
                div()
                    .id(SharedString::from(format!("eff-seg-{i}")))
                    .flex_1()
                    .h_full()
                    .cursor_pointer()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Ok(mut s) = this.shared.lock() {
                                s.effort = lv;
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(
                        move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                            if ev.pressed_button == Some(gpui::MouseButton::Left) {
                                if let Ok(mut s) = this.shared.lock() {
                                    if s.effort != lv {
                                        s.effort = lv;
                                        cx.notify();
                                    }
                                }
                            }
                        },
                    )),
            );
        }

        let mut track = div()
            .absolute()
            .left(px(9.0))
            .right(px(9.0))
            .top(px(5.0))
            .h(px(8.0))
            .rounded(px(4.0))
            .bg(ZeronTheme::input_bg())
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .h_full()
                    .w(gpui::relative(frac(eff_idx)))
                    .rounded(px(4.0))
                    .bg(accent),
            );
        for i in 0..levels.len() {
            track = track.child(
                div()
                    .absolute()
                    .left(gpui::relative(frac(i)))
                    .top(px(2.0))
                    .ml(px(-2.0))
                    .w(px(4.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(if i <= eff_idx {
                        gpui::rgba(0xffffff66)
                    } else {
                        gpui::rgba(0xffffff26)
                    }),
            );
        }
        track = track.child(
            div()
                .absolute()
                .left(gpui::relative(frac(eff_idx)))
                .top(px(-5.0))
                .ml(px(-9.0))
                .w(px(18.0))
                .h(px(18.0))
                .rounded_full()
                .bg(gpui::white()),
        );

        let eff_row = div()
            .px(px(12.0))
            .py(px(6.0))
            .border_t_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(lucide("zap", 13.0, ZeronTheme::text_muted()))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(accent)
                            .child(eff_label),
                    )
                    .child(
                        div()
                            .id("eff-reset")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Ok(mut s) = this.shared.lock() {
                                    s.effort = EffortLevel::Medium;
                                }
                                cx.notify();
                            }))
                            .child(lucide("rotate-ccw", 13.0, ZeronTheme::text_muted())),
                    ),
            )
            .child(div().relative().h(px(18.0)).child(track).child(segs));

        div()
            .id("model-picker-menu")
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_menu("model", cx)))
            .absolute()
            .bottom(px(36.0))
            .right(px(0.0))
            .w(px(372.0))
            .rounded(px(12.0))
            .overflow_hidden()
            .bg(ZeronTheme::composer_outer())
            .border_1()
            .border_color(ZeronTheme::composer_outer_border())
            .flex()
            .child(rail)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(search)
                    .child(list)
                    .child(eff_row),
            )
    }

    fn active_palette(&self) -> (crate::ui::theme::ThemePalette, u32) {
        let s = self.shared.lock().unwrap();
        let mut pal = crate::ui::theme::ThemePalette::by_id(&s.theme_id);
        if let Some(w) = s.ui_custom.custom_window {
            pal.window = w;
        }
        if let Some(sb) = s.ui_custom.custom_sidebar {
            pal.sidebar = sb;
        }
        if let Some(p) = s.ui_custom.custom_pane {
            pal.pane = p;
        }
        let acc = s.custom_accent.unwrap_or(pal.accent);
        (pal, acc)
    }

    fn ui_custom(&self) -> crate::ui::theme::UiCustomization {
        self.shared.lock().unwrap().ui_custom.clone()
    }

    fn is_en(&self) -> bool {
        self.shared
            .lock()
            .map(|s| s.lang == "en")
            .unwrap_or(false)
    }

    fn tr(&self, tr_text: &'static str, en_text: &'static str) -> &'static str {
        if self.is_en() {
            en_text
        } else {
            tr_text
        }
    }

    fn theme_sidebar_bg(&self) -> gpui::Rgba {
        let (pal, _) = self.active_palette();
        let uc = self.ui_custom();
        if self.is_transparent() {
            ZeronTheme::wash(pal.sidebar, uc.glass_alpha as u32)
        } else {
            gpui::rgb(pal.sidebar)
        }
    }

    fn theme_pane_bg(&self) -> gpui::Rgba {
        let (pal, _) = self.active_palette();
        let uc = self.ui_custom();
        if self.is_transparent() {
            ZeronTheme::wash(pal.pane, uc.glass_alpha.saturating_sub(0x18) as u32)
        } else {
            gpui::rgb(pal.pane)
        }
    }

    fn is_transparent(&self) -> bool {
        self.shared
            .lock()
            .map(|s| s.transparency_enabled)
            .unwrap_or(true)
    }

    fn render_caret(&self) -> impl IntoElement {
        div()
            .w(px(1.5))
            .h(px(16.0))
            .flex_shrink_0()
            .rounded(px(1.0))
            .bg(if self.caret_on {
                gpui::rgb(ZeronTheme::ACCENT_SOFT)
            } else {
                gpui::transparent_black().into()
            })
    }

    fn render_text_with_caret(
        &self,
        id_prefix: &'static str,
        text: &str,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total_chars = text.chars().count();
        let cursor = self.input_cursor.min(total_chars);
        let lines: Vec<&str> = text.split('\n').collect();
        let mut col = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0));
        let max_px: f32 = if id_prefix == "hero" { 515.0 } else { 635.0 };
        let char_px = |c: char| -> f32 {
            match c {
                'i' | 'l' | 'j' | 'f' | 't' | 'r' | 'I' | '.' | ',' | ':' | ';' | '!' | '|'
                | '\'' | ' ' => 4.6,
                'm' | 'w' | 'M' | 'W' | '@' | '%' => 10.6,
                c if c.is_uppercase() => 8.2,
                _ => 6.8,
            }
        };
        let mut visual_lines: Vec<(usize, usize, Vec<char>)> = Vec::new();
        let mut offset = 0usize;

        for line in lines.into_iter() {
            let chars: Vec<char> = line.chars().collect();
            let line_len = chars.len();
            if line_len == 0 {
                visual_lines.push((offset, offset, Vec::new()));
            } else {
                let mut pos = 0usize;
                while pos < line_len {
                    let mut w_acc = 0.0f32;
                    let mut end = pos;
                    while end < line_len {
                        let cw = char_px(chars[end]);
                        if w_acc + cw > max_px && end > pos {
                            break;
                        }
                        w_acc += cw;
                        end += 1;
                    }
                    if end >= line_len {
                        visual_lines.push((offset + pos, offset + line_len, chars[pos..].to_vec()));
                        break;
                    }
                    let mut split = end;
                    if let Some(sp) = chars[pos..end].iter().rposition(|c| c.is_whitespace()) {
                        if sp > (end - pos) / 3 {
                            split = pos + sp + 1;
                        }
                    }
                    visual_lines.push((offset + pos, offset + split, chars[pos..split].to_vec()));
                    pos = split;
                }
            }
            offset += line_len + 1; // +1 for '\n'
        }

        let vlen = visual_lines.len();
        for (vi, (line_start, line_end, line_chars)) in visual_lines.into_iter().enumerate() {
            let line_len = line_chars.len();
            let is_last_visual = vi + 1 == vlen;
            let caret_in_line = focused
                && ((cursor >= line_start && cursor < line_end)
                    || (is_last_visual && cursor == line_end)
                    || (line_len == 0 && cursor == line_start));
            let caret_col = cursor.saturating_sub(line_start).min(line_len);

            let mut row = div()
                .id(SharedString::from(format!("{id_prefix}-ln-{vi}")))
                .w_full()
                .min_w_0()
                .min_h(px(20.0))
                .flex()
                .items_center()
                .cursor_text()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                        this.composer_focused = true;
                        this.design_input_focused = false;
                        this.git_input_focused = false;
                        this.show_access_menu = false;
                        window.focus(&this.focus_handle, cx);
                        if ev.click_count >= 2 && !this.input_text.is_empty() {
                            this.input_all_selected = true;
                            this.input_cursor = this.input_text.chars().count();
                            cx.notify();
                            return;
                        }
                        // Estimate clicked character column cleanly relative to click X
                        let mx: f32 = ev.position.x.into();
                        let ww: f32 = window.viewport_size().width.into();
                        let side_w = if this.show_sidebar {
                            this.ui_custom().sidebar_width
                        } else {
                            0.0
                        };
                        let pane_left = side_w + 12.0;
                        let pane_w = (ww - pane_left - 12.0).max(200.0);
                        let inner_w = if id_prefix == "hero" {
                            pane_w.min(580.0) - 36.0
                        } else {
                            pane_w.min(760.0) - 96.0
                        };
                        let text_left = pane_left + (pane_w - inner_w) * 0.5;
                        let rel_x = (mx - text_left).max(0.0);
                        let est_col = ((rel_x / 7.1).round() as usize).min(line_len);
                        this.input_all_selected = false;
                        this.input_cursor = line_start + est_col;
                        cx.notify();
                    }),
                );

            let sel_bg = gpui::rgba(0x284b7acc);
            let font_sz = self.ui_custom().font_size;
            if self.input_all_selected {
                let s: String = line_chars.into_iter().collect();
                if !s.is_empty() {
                    row = row.child(
                        div()
                            .whitespace_nowrap()
                            .rounded(px(3.0))
                            .bg(sel_bg)
                            .text_size(px(font_sz))
                            .line_height(px(font_sz + 6.5))
                            .text_color(gpui::rgb(0xffffff))
                            .child(s),
                    );
                }
            } else if caret_in_line {
                let before: String = line_chars[..caret_col].iter().collect();
                let after: String = line_chars[caret_col..].iter().collect();
                if !before.is_empty() {
                    row = row.child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(font_sz))
                            .line_height(px(font_sz + 6.5))
                            .text_color(ZeronTheme::text_primary())
                            .child(before),
                    );
                }
                row = row.child(self.render_caret());
                if !after.is_empty() {
                    row = row.child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(font_sz))
                            .line_height(px(font_sz + 6.5))
                            .text_color(ZeronTheme::text_primary())
                            .child(after),
                    );
                }
            } else if !line_chars.is_empty() {
                let s: String = line_chars.into_iter().collect();
                row = row.child(
                    div()
                        .min_w_0()
                        .whitespace_nowrap()
                        .text_size(px(font_sz))
                        .line_height(px(font_sz + 6.5))
                        .text_color(ZeronTheme::text_primary())
                        .child(s),
                );
            }

            col = col.child(row);
        }
        col
    }

    fn add_mcp_server(&mut self, cx: &mut Context<Self>) {
        let name = self.mcp_name_input.trim().to_string();
        let target = self.mcp_target_input.trim().to_string();
        if name.is_empty() || target.is_empty() {
            if let Ok(mut s) = self.shared.lock() {
                s.status_toast = "MCP adı ve URL/komut gerekli.".to_string();
            }
            cx.notify();
            return;
        }
        let id = format!("mcp-{}", chrono::Utc::now().timestamp_millis());
        let srv = crate::mcp::McpServer {
            id: id.clone(),
            name: name.clone(),
            target: target.clone(),
            last_status: "CLI'lere ekleniyor…".to_string(),
        };
        if let Ok(mut s) = self.shared.lock() {
            s.mcp_servers.retain(|m| m.name != name);
            s.mcp_servers.push(srv);
            crate::mcp::save_mcps(&s.mcp_servers);
            s.status_toast = format!("MCP ekleniyor: {name}…");
        }
        self.mcp_name_input.clear();
        self.mcp_target_input.clear();
        self.mcp_focus = 0;

        let shared = self.shared.clone();
        self.rt.spawn_blocking(move || {
            let status = crate::mcp::sync_mcp_to_clis(&name, &target);
            if let Ok(mut s) = shared.lock() {
                if let Some(m) = s.mcp_servers.iter_mut().find(|m| m.id == id) {
                    m.last_status = status.clone();
                }
                crate::mcp::save_mcps(&s.mcp_servers);
                s.status_toast = status;
            }
        });
        cx.notify();
    }

    fn pick_workspace(&mut self, _cx: &mut Context<Self>) {
        let shared = self.shared.clone();
        let rt = self.rt.clone();
        std::thread::spawn(move || {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if let Ok(mut s) = shared.lock() {
                    s.status_toast = format!("{}", dir.display());
                    s.workspace_root = Some(dir);
                }
                refresh_git_bg(shared, &rt);
            }
        });
    }

    fn pick_attachments(&mut self, _cx: &mut Context<Self>) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Fotoğraf veya Dosya Ekle")
                .add_filter(
                    "Fotoğraflar & Dosyalar",
                    &[
                        "png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "md", "txt", "rs",
                        "js", "ts", "tsx", "jsx", "json", "toml", "yaml", "yml", "py", "lua",
                        "html", "css", "sql", "xml", "csv",
                    ],
                )
                .add_filter(
                    "Fotoğraflar",
                    &["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"],
                )
                .add_filter("Tüm Dosyalar", &["*"])
                .pick_files();
            if let Some(paths) = picked {
                if let Ok(mut s) = shared.lock() {
                    let mut added = 0usize;
                    for p in paths {
                        let att = crate::state::ChatAttachment::from_path(p);
                        if !s.pending_attachments.iter().any(|x| x.path == att.path) {
                            s.pending_attachments.push(att);
                            added += 1;
                        }
                    }
                    if added > 0 {
                        s.status_toast = format!("{added} dosya/görsel eklendi.");
                    }
                }
            }
        });
    }

    fn render_attachment_chips(
        &self,
        prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let items = self.shared.lock().unwrap().pending_attachments.clone();
        if items.is_empty() {
            return None;
        }
        let mut row = div().flex().flex_wrap().items_center().gap(px(6.0));
        for (idx, att) in items.into_iter().enumerate() {
            let path_rm = att.path.clone();
            let icon_name = if att.is_image { "image" } else { "file-text" };
            row = row.child(
                div()
                    .id(SharedString::from(format!("{prefix}-att-{idx}")))
                    .h(px(24.0))
                    .px(px(8.0))
                    .rounded(px(7.0))
                    .bg(ZeronTheme::wash(ZeronTheme::ACCENT, 0x22))
                    .border_1()
                    .border_color(ZeronTheme::wash(ZeronTheme::ACCENT_SOFT, 0x44))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(lucide(icon_name, 11.5, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                    .child(
                        div()
                            .max_w(px(180.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_primary())
                            .child(att.name),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("{prefix}-att-rm-{idx}")))
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_muted())
                            .cursor_pointer()
                            .hover(|el| el.text_color(gpui::rgb(ZeronTheme::DANGER)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Ok(mut s) = this.shared.lock() {
                                    s.pending_attachments.retain(|x| x.path != path_rm);
                                }
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            );
        }
        Some(row)
    }

    fn add_skill_from_file(&mut self, _cx: &mut Context<Self>) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Skill / Markdown", &["md", "txt"])
                .pick_file()
            {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let title = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Skill")
                        .to_string();
                    let source = path.display().to_string();
                    if let Ok(mut s) = shared.lock() {
                        s.add_skill_node(title, source, content);
                    }
                }
            }
        });
    }

    fn top_icon_btn(
        id: &'static str,
        icon_name: &'static str,
        active: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let col = if active {
            ZeronTheme::text_primary()
        } else {
            ZeronTheme::text_secondary()
        };
        div()
            .id(id)
            .w(px(28.0))
            .h(px(28.0))
            .rounded(px(7.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|el| el.bg(ZeronTheme::hover_bg()))
            .on_click(cx.listener(move |this, _, window, cx| {
                on_click(this, window, cx);
            }))
            .child(lucide(icon_name, 14.0, col))
    }

    fn render_topbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pending_count = self.shared.lock().unwrap().pending_patches.len();

        div()
            .id("titlebar")
            .h(px(38.0))
            .w_full()
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(Self::top_icon_btn(
                        "tb-sidebar",
                        "panel-left",
                        self.show_sidebar,
                        |this, _, cx| {
                            this.show_sidebar = !this.show_sidebar;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(Self::top_icon_btn(
                        "tb-back",
                        "arrow-left",
                        false,
                        |this, _, cx| {
                            this.tab = ActiveTab::Chat;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(Self::top_icon_btn(
                        "tb-fwd",
                        "arrow-right",
                        false,
                        |this, _, cx| {
                            this.tab = ActiveTab::Workflow;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(Self::top_icon_btn(
                        "tb-more",
                        "ellipsis",
                        false,
                        |this, _, cx| {
                            this.tab = ActiveTab::Council;
                            cx.notify();
                        },
                        cx,
                    )),
            )
            // Native OS draggable titlebar region
            .child(
                div()
                    .id("titlebar-drag-area")
                    .flex_1()
                    .h_full()
                    .window_control_area(gpui::WindowControlArea::Drag)
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                        window.start_window_move();
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .when(pending_count > 0, |el| {
                        el.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(5.0))
                                .bg(ZeronTheme::wash(ZeronTheme::SUCCESS, 0x2a))
                                .text_size(px(10.5))
                                .text_color(gpui::rgb(ZeronTheme::SUCCESS))
                                .child(format!("{pending_count}")),
                        )
                    })
                    .child(Self::top_icon_btn(
                        "tb-changes",
                        "panel-right",
                        self.show_changes,
                        |this, _, cx| {
                            this.show_changes = !this.show_changes;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(Self::top_icon_btn(
                        "tb-min",
                        "minus",
                        false,
                        |_, window, _| window.minimize_window(),
                        cx,
                    ))
                    .child(Self::top_icon_btn(
                        "tb-max",
                        "square",
                        false,
                        |_, window, _| window.zoom_window(),
                        cx,
                    ))
                    .child(
                        div()
                            .id("tb-close")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(7.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|el| el.bg(ZeronTheme::wash(ZeronTheme::DANGER, 0x33)))
                            .on_click(|_, window, _| {
                                window.remove_window();
                            })
                            .child(lucide("x", 14.0, ZeronTheme::text_secondary())),
                    ),
            )
    }

    fn render_sidebar_nav_row(
        &self,
        id: &'static str,
        icon: &'static str,
        label: &'static str,
        shortcut: &'static str,
        active: bool,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .bg(if active {
                ZeronTheme::active_row_bg()
            } else {
                gpui::transparent_black().into()
            })
            .hover(|el| {
                el.bg(if active {
                    ZeronTheme::active_row_bg()
                } else {
                    ZeronTheme::hover_bg()
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                on_click(this, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(lucide(
                                icon,
                                14.0,
                                if active {
                                    ZeronTheme::text_primary()
                                } else {
                                    ZeronTheme::text_secondary()
                                },
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(if active {
                                ZeronTheme::text_primary()
                            } else {
                                ZeronTheme::text_secondary()
                            })
                            .child(label),
                    ),
            )
            .when(!shortcut.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(ZeronTheme::text_muted())
                        .child(shortcut),
                )
            })
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (sessions, current_id, username) = {
            let s = self.shared.lock().unwrap();
            let u = if s.user.username.trim().is_empty() || s.user.username == "Misafir" {
                "Local".to_string()
            } else {
                s.user.username.clone()
            };
            (s.sessions.clone(), s.current_session_id.clone(), u)
        };

        let mut list = div()
            .id("sidebar-sessions")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0));

        for sess in sessions.iter().take(24) {
            let sid = sess.id.clone();
            let sid_del = sess.id.clone();
            let active = self.tab == ActiveTab::Chat
                && current_id.as_deref() == Some(sess.id.as_str());
            list = list.child(
                div()
                    .id(SharedString::from(format!("sess-{}", sess.id)))
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .bg(if active {
                        ZeronTheme::active_row_bg()
                    } else {
                        gpui::transparent_black().into()
                    })
                    .hover(|el| {
                        el.bg(if active {
                            ZeronTheme::active_row_bg()
                        } else {
                            ZeronTheme::hover_bg()
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut s) = this.shared.lock() {
                            s.load_session(&sid);
                        }
                        this.pending_scroll_bottom.set(true);
                        this.tab = ActiveTab::Chat;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(if active {
                                ZeronTheme::text_primary()
                            } else {
                                ZeronTheme::text_secondary()
                            })
                            .child(sess.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(sess.updated_at.clone()),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("sess-del-{}", sess.id)))
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|el| el.bg(ZeronTheme::wash(ZeronTheme::DANGER, 0x33)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.delete_session(&sid_del);
                                        }
                                        cx.notify();
                                    }))
                                    .child(lucide("x", 10.0, ZeronTheme::text_muted())),
                            ),
                    ),
            );
        }

        // Bottom glowing violet-bordered account card (exact match to screenshot!)
        let initial = username
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "S".to_string());

        let (pal, active_acc) = self.active_palette();
        let transparent = self.is_transparent();
        let account_card = div()
            .w_full()
            .p(px(1.2))
            .rounded(px(12.0))
            .bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(gpui::rgba(0x1f1f2400), 0.36),
                gpui::linear_color_stop(ZeronTheme::wash(active_acc, 0xcc), 1.0),
            ))
            .child(
                div()
                    .id("account-card")
                    .h(px(40.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(11.0))
                    .bg(if transparent {
                        ZeronTheme::wash(pal.sidebar, 0x90)
                    } else {
                        gpui::rgb(pal.sidebar)
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|el| {
                        el.bg(if transparent {
                            ZeronTheme::wash(pal.sidebar, 0xaa)
                        } else {
                            ZeronTheme::hover_bg()
                        })
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tab = ActiveTab::Settings;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(11.0))
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(px(7.0))
                                    .bg(gpui::rgb(ZeronTheme::PRO_BG))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.5))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .child(initial),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(username),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(6.0))
                                    .bg(gpui::rgb(0x271d32))
                                    .text_size(px(9.5))
                                    .text_color(gpui::rgb(0xbe9ae6))
                                    .child("PRO"),
                            )
                            .child(lucide("settings", 14.0, gpui::rgb(0x66666f))),
                    ),
            );

        let uc = self.ui_custom();
        div()
            .relative()
            .w(px(uc.sidebar_width))
            .flex_shrink_0()
            .h_full()
            .rounded(px(uc.panel_radius))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(squircle_layer(
                uc.panel_radius,
                self.theme_sidebar_bg(),
                Some(ZeronTheme::divider()),
                1.0,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(self.render_sidebar_nav_row(
                        "nav-new",
                        "plus",
                        self.tr("Yeni sohbet", "New chat"),
                        "CTRL+N",
                        false,
                        |this, cx| {
                            if let Ok(mut s) = this.shared.lock() {
                                s.new_chat();
                            }
                            this.tab = ActiveTab::Chat;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(self.render_sidebar_nav_row(
                        "nav-git",
                        "git-pull-request",
                        "Pull Requests",
                        "",
                        self.tab == ActiveTab::Git,
                        |this, cx| {
                            refresh_git_bg(this.shared.clone(), &this.rt);
                            this.tab = ActiveTab::Git;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(self.render_sidebar_nav_row(
                        "nav-wf",
                        "workflow",
                        self.tr("Otomasyon", "Automation"),
                        "",
                        self.tab == ActiveTab::Workflow,
                        |this, cx| {
                            this.tab = ActiveTab::Workflow;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(self.render_sidebar_nav_row(
                        "nav-council",
                        "users",
                        self.tr("Konsey", "Council"),
                        "",
                        self.tab == ActiveTab::Council,
                        |this, cx| {
                            this.tab = ActiveTab::Council;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(
                        div()
                            .mt(px(14.0))
                            .mb(px(4.0))
                            .px(px(10.0))
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_muted())
                            .child(self.tr("Geçmiş", "Activity")),
                    )
                    .child(list),
            )
            .child(account_card)
    }

    fn render_two_layer_composer(
        &self,
        centered: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (ws_name, has_ws, is_git_repo, active_branch, permission_mode, council_mode, _direct_vendor, _direct_model, effort, phase) = {
            let s = self.shared.lock().unwrap();
            let has_ws = s.workspace_root.is_some();
            let ws = s
                .workspace_root
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| "Select folder".to_string());
            (
                ws,
                has_ws,
                s.git.is_repo,
                s.git.branch.clone(),
                s.permission_mode,
                s.council_mode,
                s.direct_vendor,
                s.direct_model.clone(),
                s.effort,
                s.phase,
            )
        };

        let is_busy = phase.is_running();
        let has_input = !self.input_text.trim().is_empty();
        let (perm_bg, perm_border, perm_text) = match permission_mode {
            PermissionMode::FullAccess => (
                ZeronTheme::FULL_ACCESS_BG,
                ZeronTheme::FULL_ACCESS_BORDER,
                ZeronTheme::FULL_ACCESS_TEXT,
            ),
            PermissionMode::WorkspaceWrite => (
                ZeronTheme::WORKSPACE_BG,
                ZeronTheme::WORKSPACE_BORDER,
                ZeronTheme::WORKSPACE_TEXT,
            ),
            PermissionMode::Quest => (
                ZeronTheme::QUEST_BG,
                ZeronTheme::QUEST_BORDER,
                ZeronTheme::QUEST_TEXT,
            ),
        };
        let access_label = permission_mode.label();
        let effort_label = match effort {
            EffortLevel::Low => "Low",
            EffortLevel::Medium => "Med",
            EffortLevel::High => "High",
            EffortLevel::Max => "Max",
        };

        let access_menu = self.show_access_menu.then(|| {
            let mut menu = div()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_menu("access", cx)))
                .absolute()
                .when(centered, |el| el.top(px(156.0)))
                .when(!centered, |el| el.bottom(px(46.0)))
                .left(px(48.0))
                .w(px(292.0))
                .p(px(6.0))
                .rounded(px(12.0))
                .bg(ZeronTheme::composer_outer())
                .border_1()
                .border_color(ZeronTheme::composer_outer_border())
                .flex()
                .flex_col()
                .gap(px(3.0));

            for pm in [
                PermissionMode::FullAccess,
                PermissionMode::WorkspaceWrite,
                PermissionMode::Quest,
            ] {
                let active = permission_mode == pm;
                let accent = match pm {
                    PermissionMode::FullAccess => ZeronTheme::FULL_ACCESS_TEXT,
                    PermissionMode::WorkspaceWrite => ZeronTheme::WORKSPACE_TEXT,
                    PermissionMode::Quest => ZeronTheme::QUEST_TEXT,
                };
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("pm-opt-{}", pm.label())))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .bg(if active {
                            ZeronTheme::active_row_bg()
                        } else {
                            ZeronTheme::composer_outer()
                        })
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Ok(mut s) = this.shared.lock() {
                                s.permission_mode = pm;
                                s.status_toast = format!("İzin modu: {}", pm.label());
                            }
                            this.show_access_menu = false;
                            cx.notify();
                        }))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(gpui::rgb(accent))
                                        .child(pm.label()),
                                )
                                .when(active, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(gpui::rgb(accent))
                                            .child("✓"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(ZeronTheme::text_muted())
                                .child(pm.desc()),
                        ),
                );
            }
            menu
        });

        let outer = div()
            .relative()
            .w(if centered { px(580.0) } else { px(760.0) })
            .max_w_full()
            .p(px(6.0))
            .rounded(px(22.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(squircle_layer(
                22.0,
                ZeronTheme::wash(ZeronTheme::COMPOSER_OUTER, 0xe8),
                Some(ZeronTheme::composer_outer_border()),
                1.0,
            ))
            // Top strip inside outer shell: This computer / workspace folder
            .child(
                div()
                    .h(px(28.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .id("composer-branch-btn")
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(12.0))
                            .text_color(if self.show_branch_menu {
                                gpui::rgb(ZeronTheme::ACCENT_SOFT)
                            } else {
                                ZeronTheme::text_primary()
                            })
                            .cursor_pointer()
                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.show_branch_menu = this.menu_toggle_target("branch", this.show_branch_menu);
                                this.show_access_menu = false;
                                this.show_model_menu = false;
                                if this.show_branch_menu {
                                    refresh_git_bg(this.shared.clone(), &this.rt);
                                }
                                cx.notify();
                            }))
                            .child(lucide(
                                if has_ws && is_git_repo {
                                    "folder"
                                } else {
                                    "monitor"
                                },
                                13.0,
                                if has_ws && is_git_repo {
                                    gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                } else {
                                    ZeronTheme::text_secondary()
                                },
                            ))
                            .child(if has_ws && is_git_repo {
                                ws_name.clone()
                            } else {
                                "This computer".to_string()
                            }),
                    )
                    .when(has_ws && is_git_repo && !active_branch.is_empty(), |el| {
                        el.child(
                            div()
                                .id("composer-branch-chip")
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .text_size(px(12.0))
                                .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                .cursor_pointer()
                                .hover(|el| el.bg(ZeronTheme::hover_bg()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.show_branch_menu = this.menu_toggle_target("branch", this.show_branch_menu);
                                    this.show_access_menu = false;
                                    this.show_model_menu = false;
                                    if this.show_branch_menu {
                                        refresh_git_bg(this.shared.clone(), &this.rt);
                                    }
                                    cx.notify();
                                }))
                                .child(lucide(
                                    "git-pull-request",
                                    12.0,
                                    gpui::rgb(ZeronTheme::ACCENT_SOFT),
                                ))
                                .child(active_branch),
                        )
                    })
                    .child(
                        div()
                            .id("composer-ws-pick")
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_secondary())
                            .cursor_pointer()
                            .hover(|el| {
                                el.bg(ZeronTheme::hover_bg())
                                    .text_color(ZeronTheme::text_primary())
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_workspace(cx);
                            }))
                            .child(lucide("folder", 13.0, ZeronTheme::text_secondary()))
                            .child(ws_name),
                    ),
            )
            // Inner dark composer box with clear focus border
            .child(
                div()
                    .id("composer-inner-box")
                    .relative()
                    .w_full()
                    .min_h(if centered { px(108.0) } else { px(78.0) })
                    .p(px(12.0))
                    .rounded(px(16.0))
                    .cursor_text()
                    .child(squircle_layer(
                        16.0,
                        ZeronTheme::wash(ZeronTheme::COMPOSER_INNER, 0xee),
                        Some(if self.composer_focused {
                            gpui::rgb(0x3a3a42)
                        } else {
                            ZeronTheme::composer_inner_border()
                        }),
                        1.0,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.composer_focused = true;
                        this.design_input_focused = false;
                        this.git_input_focused = false;
                        this.show_access_menu = false;
                        window.focus(&this.focus_handle, cx);
                        cx.notify();
                    }))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap(px(12.0))
                    .when_some(self.render_attachment_chips("hero", cx), |el, chips| {
                        el.child(chips)
                    })
                    .child(
                        div()
                            .id("hero-input-scroll")
                            .w_full()
                            .max_h(px(180.0))
                            .overflow_y_scroll()
                            .min_h(px(22.0))
                            .when(has_input, |el| {
                                el.child(self.render_text_with_caret(
                                    "hero",
                                    &self.input_text,
                                    self.composer_focused,
                                    cx,
                                ))
                            })
                            .when(!has_input, |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(1.0))
                                        .when(self.composer_focused, |el| {
                                            el.child(self.render_caret())
                                        })
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .text_color(ZeronTheme::placeholder())
                                                .child(self.tr(
                                                    "Bir görev yaz (Shift+Enter: alt satır)…",
                                                    "Write a task (Shift+Enter: new line)…",
                                                )),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    // Circular + button
                                    .child(
                                        div()
                                            .id("composer-plus")
                                            .w(px(24.0))
                                            .h(px(24.0))
                                            .rounded_full()
                                            .bg(ZeronTheme::user_bubble_bg())
                                            .border_1()
                                            .border_color(ZeronTheme::border())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(13.0))
                                            .text_color(ZeronTheme::text_secondary())
                                            .cursor_pointer()
                                            .hover(|el| {
                                                el.bg(ZeronTheme::active_row_bg())
                                                    .text_color(ZeronTheme::text_primary())
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.pick_attachments(cx);
                                            }))
                                            .child("+"),
                                    )
                                    // Permission mode pill (opens dropdown menu!)
                                    .child(
                                        div()
                                            .id("composer-access")
                                            .h(px(24.0))
                                            .px(px(10.0))
                                            .rounded_full()
                                            .bg(gpui::rgb(perm_bg))
                                            .border_1()
                                            .border_color(if self.show_access_menu {
                                                gpui::rgb(perm_text)
                                            } else {
                                                gpui::rgb(perm_border)
                                            })
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(px(11.0))
                                            .text_color(gpui::rgb(perm_text))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.show_access_menu = this.menu_toggle_target("access", this.show_access_menu);
                                                cx.notify();
                                            }))
                                            .child(lucide("shield", 12.0, gpui::rgb(perm_text)))
                                            .child(access_label)
                                            .child(lucide("chevron-down", 12.0, gpui::rgb(perm_text))),
                                    )
                                    .child(self.render_skills_pill(cx)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("composer-council")
                                            .px(px(7.0))
                                            .py(px(3.0))
                                            .rounded(px(6.0))
                                            .text_size(px(11.0))
                                            .text_color(if council_mode {
                                                gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                            } else {
                                                ZeronTheme::text_secondary()
                                            })
                                            .cursor_pointer()
                                            .hover(|el| {
                                                el.bg(ZeronTheme::hover_bg())
                                                    .text_color(ZeronTheme::text_primary())
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.show_model_menu = this.menu_toggle_target("model", this.show_model_menu);
                                                if this.show_model_menu {
                                                    this.reset_model_picker();
                                                }
                                                this.show_access_menu = false;
                                                this.show_branch_menu = false;
                                                cx.notify();
                                            }))
                                            .child(if council_mode {
                                                format!("Council · {effort_label}")
                                            } else {
                                                self.active_direct_label()
                                            }),
                                    )
                                    .when(is_busy, |el| {
                                        el.child(
                                            div()
                                                .id("stop-btn")
                                                .w(px(24.0))
                                                .h(px(24.0))
                                                .rounded_full()
                                                .bg(ZeronTheme::wash(ZeronTheme::DANGER, 0x33))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(10.0))
                                                .text_color(gpui::rgb(ZeronTheme::DANGER))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Ok(mut s) = this.shared.lock() {
                                                        s.stop_run();
                                                    }
                                                    cx.notify();
                                                }))
                                                .child("■"),
                                        )
                                    })
                                    .when(!is_busy && has_input, |el| {
                                        el.child(
                                            div()
                                                .id("send-btn")
                                                .w(px(24.0))
                                                .h(px(24.0))
                                                .rounded_full()
                                                .bg(gpui::rgb(ZeronTheme::CTA_BG))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(12.0))
                                                .text_color(gpui::rgb(ZeronTheme::CTA_INK))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.submit_active_input(cx);
                                                }))
                                                .child("↑"),
                                        )
                                    }),
                            ),
                    ),
            )
            .when_some(access_menu, |el, menu| el.child(menu))
            .when(self.show_branch_menu, |el| {
                el.child(self.render_branch_menu(true, cx))
            })
            .when(self.show_model_menu, |el| {
                el.child(self.render_model_menu(cx))
            })
            .when(self.show_skills_menu, |el| {
                el.child(self.render_skills_menu(
                    None,
                    Some(44.0),
                    166.0,
                    cx,
                ))
            });

        outer
    }

    fn render_chat_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (messages, streaming, phase) = {
            let s = self.shared.lock().unwrap();
            (s.messages.clone(), s.streaming_reply.clone(), s.phase)
        };

        let is_empty = messages.is_empty() && streaming.is_none();

        let approval_bar = (phase == PipelinePhase::AwaitingPlanApproval).then(|| {
            div()
                .w_full()
                .flex()
                .justify_center()
                .px(px(22.0))
                .pb(px(6.0))
                .flex_shrink_0()
                .child(
                    div()
                        .w(px(760.0))
                        .max_w_full()
                        .px(px(14.0))
                        .py(px(10.0))
                        .rounded(px(12.0))
                        .bg(ZeronTheme::wash(ZeronTheme::SUCCESS_WASH, 0xdd))
                        .border_1()
                        .border_color(ZeronTheme::wash(ZeronTheme::SUCCESS, 0x66))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.5))
                                .text_color(ZeronTheme::text_primary())
                                .truncate()
                                .child("Plan ready — approve to start autonomous loop."),
                        )
                        .child(
                            div()
                                .id("approve-plan-btn")
                                .flex_shrink_0()
                                .h(px(28.0))
                                .px(px(14.0))
                                .rounded(px(8.0))
                                .flex()
                                .items_center()
                                .bg(gpui::rgb(ZeronTheme::CTA_BG))
                                .text_size(px(12.0))
                                .text_color(gpui::rgb(ZeronTheme::CTA_INK))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    dispatch_approve_council(this.shared.clone(), &this.rt);
                                    cx.notify();
                                }))
                                .child("Approve & Run"),
                        ),
                )
        });

        let main_pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .rounded(px(14.0))
            .overflow_hidden()
            .child(squircle_layer(
                14.0,
                self.theme_pane_bg(),
                Some(ZeronTheme::pane_border()),
                1.0,
            ));

        if is_empty {
            return main_pane
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .child(self.render_two_layer_composer(true, cx));
        }

        if self.pending_scroll_bottom.get() {
            self.pending_scroll_bottom.set(false);
            self.chat_scroll.scroll_to_bottom();
        }

        let mut transcript = div()
            .id("chat-transcript")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .px(px(28.0))
            .py(px(22.0))
            .flex()
            .flex_col()
            .items_center();

        let mut column = div()
            .w(px(760.0))
            .max_w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(22.0));

        for (mi, msg) in messages.iter().rev().take(24).rev().enumerate() {
            let copy_text = msg.content.clone();
            if msg.kind == MessageKind::Goal {
                column = column.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(4.0))
                        .child(
                            div()
                                .max_w(px(540.0))
                                .px(px(16.0))
                                .py(px(11.0))
                                .rounded(px(16.0))
                                .bg(gpui::rgb(0x262629))
                                .text_size(px(13.5))
                                .line_height(px(20.5))
                                .text_color(ZeronTheme::text_primary())
                                .child(msg.content.clone()),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("copy-user-{mi}")))
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(10.5))
                                .text_color(ZeronTheme::text_muted())
                                .cursor_pointer()
                                .hover(|el| {
                                    el.bg(ZeronTheme::hover_bg())
                                        .text_color(ZeronTheme::text_primary())
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copy_text.clone(),
                                    ));
                                    if let Ok(mut s) = this.shared.lock() {
                                        s.status_toast = "Mesaj kopyalandı.".to_string();
                                    }
                                    cx.notify();
                                }))
                                .child(lucide("copy", 11.0, ZeronTheme::text_muted()))
                                .child("Kopyala"),
                        ),
                );
            } else {
                let model_tag = msg.model.as_deref().unwrap_or("");
                let meta_line = if model_tag.is_empty() {
                    format!("› {}", msg.from_label)
                } else {
                    format!("› {} · {}", msg.from_label, model_tag)
                };
                let activity_block = if !msg.activities.is_empty() {
                    let is_err_line = |s: &str| -> bool {
                        let l = s.to_lowercase();
                        l.contains("error")
                            || l.contains("failed")
                            || l.contains("hata")
                            || l.contains("başarısız")
                            || l.contains("exit code")
                            || l.contains("panic")
                    };
                    let failed_count = msg.activities.iter().filter(|a| is_err_line(a)).count();
                    let expanded = self.expanded_activities.contains(&mi);
                    let mut wrap = div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id(SharedString::from(format!("act-toggle-{mi}")))
                                .py(px(2.0))
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .cursor_pointer()
                                .text_size(px(12.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(ZeronTheme::text_muted())
                                .hover(|el| el.text_color(ZeronTheme::text_secondary()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if !this.expanded_activities.remove(&mi) {
                                        this.expanded_activities.insert(mi);
                                    }
                                    cx.notify();
                                }))
                                .child("Activity")
                                .when(failed_count > 0, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(gpui::rgb(0xe05252))
                                            .child(format!("· {failed_count}")),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .child(if expanded { "⌄" } else { "›" }),
                                ),
                        );
                    if expanded {
                        let mut details = div()
                            .pl(px(12.0))
                            .py(px(6.0))
                            .border_l_2()
                            .border_color(ZeronTheme::divider())
                            .flex()
                            .flex_col()
                            .gap(px(3.0));
                        for act in &msg.activities {
                            let is_err = is_err_line(act);
                            details = details.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(if is_err {
                                        gpui::rgb(0xe05252)
                                    } else {
                                        ZeronTheme::text_muted()
                                    })
                                    .child(act.clone()),
                            );
                        }
                        wrap = wrap.child(details);
                    }
                    Some(wrap)
                } else {
                    None
                };
                column = column.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(ZeronTheme::text_muted())
                                        .child(meta_line),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("copy-ai-{mi}")))
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(6.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .text_size(px(10.5))
                                        .text_color(ZeronTheme::text_muted())
                                        .cursor_pointer()
                                        .hover(|el| {
                                            el.bg(ZeronTheme::hover_bg())
                                                .text_color(ZeronTheme::text_primary())
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                copy_text.clone(),
                                            ));
                                            if let Ok(mut s) = this.shared.lock() {
                                                s.status_toast = "Yanıt kopyalandı.".to_string();
                                            }
                                            cx.notify();
                                        }))
                                        .child(lucide("copy", 11.0, ZeronTheme::text_muted()))
                                        .child("Kopyala"),
                                ),
                        )
                        .when_some(activity_block, |el, blk| el.child(blk))
                        .child(render_markdown(&msg.content)),
                );
            }
        }

        let mut live_status_bar: Option<gpui::AnyElement> = None;

        if let Some(sr) = streaming {
            let model_label = sr
                .model
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty() && *m != "default")
                .map(|m| format!("{} · {}", sr.from_label, m))
                .unwrap_or_else(|| sr.from_label.clone());
            let elapsed_opt = self
                .shared
                .lock()
                .ok()
                .and_then(|s| s.run_started_at)
                .map(|t| t.elapsed());
            let elapsed_str = elapsed_opt
                .map(|d| {
                    let secs = d.as_secs();
                    if secs >= 60 {
                        format!("{}m {:02}s", secs / 60, secs % 60)
                    } else {
                        format!("{secs}s")
                    }
                })
                .unwrap_or_else(|| "0s".to_string());
            const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            let spin_idx = elapsed_opt
                .map(|d| ((d.as_millis() / 120) % 10) as usize)
                .unwrap_or(0);

            // Live status pill goes directly above the composer
            live_status_bar = Some(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .px(px(22.0))
                    .pt(px(4.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .w(px(760.0))
                            .max_w_full()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .h(px(30.0))
                                    .px(px(12.0))
                                    .rounded_full()
                                    .bg(gpui::rgba(0x18181de6))
                                    .border_1()
                                    .border_color(gpui::rgb(0x2c2c34))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                            .child(FRAMES[spin_idx]),
                                    )
                                    .child(
                                        div()
                                            .max_w(px(460.0))
                                            .truncate()
                                            .text_size(px(12.0))
                                            .text_color(ZeronTheme::text_primary())
                                            .child(model_label),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(ZeronTheme::text_muted())
                                            .child(elapsed_str),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );

            // In the chat stream itself: clean "Activity ›" toggle + live streamed text underneath
            let is_err_line = |s: &str| -> bool {
                let l = s.to_lowercase();
                l.contains("error")
                    || l.contains("failed")
                    || l.contains("hata")
                    || l.contains("başarısız")
                    || l.contains("exit code")
                    || l.contains("panic")
            };
            let expanded = self.streaming_activity_expanded;
            let mut act_wrap = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .id("act-toggle-streaming")
                        .py(px(2.0))
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(ZeronTheme::text_muted())
                        .hover(|el| el.text_color(ZeronTheme::text_secondary()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.streaming_activity_expanded = !this.streaming_activity_expanded;
                            cx.notify();
                        }))
                        .child("Activity")
                        .child(
                            div()
                                .text_size(px(13.0))
                                .child(if expanded { "⌄" } else { "›" }),
                        ),
                );
            if expanded {
                let mut details = div()
                    .pl(px(12.0))
                    .py(px(6.0))
                    .border_l_2()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(3.0));
                if sr.activities.is_empty() {
                    details = details.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_muted())
                            .child(if self.is_en() {
                                "Starting…"
                            } else {
                                "Başlatılıyor…"
                            }),
                    );
                } else {
                    for act in &sr.activities {
                        let is_err = is_err_line(act);
                        details = details.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if is_err {
                                    gpui::rgb(0xe05252)
                                } else {
                                    ZeronTheme::text_muted()
                                })
                                .child(act.clone()),
                        );
                    }
                }
                act_wrap = act_wrap.child(details);
            }

            let mut stream_el = div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(act_wrap);

            if !sr.content.is_empty() {
                stream_el = stream_el.child(render_markdown(&sr.content));
            }
            column = column.child(stream_el);
        }

        transcript = transcript.child(column);

        main_pane
            .flex()
            .flex_col()
            .child(transcript)
            .when_some(approval_bar, |el, bar| el.child(bar))
            .when_some(live_status_bar, |el, bar| el.child(bar))
            .child(self.render_docked_capsule_composer(cx))
    }

    fn render_docked_capsule_composer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (ws_name, has_ws, is_git_repo, active_branch, permission_mode, council_mode, _direct_vendor, _direct_model, effort, phase) = {
            let s = self.shared.lock().unwrap();
            let has_ws = s.workspace_root.is_some();
            let ws = s
                .workspace_root
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| "Select folder".to_string());
            (
                ws,
                has_ws,
                s.git.is_repo,
                s.git.branch.clone(),
                s.permission_mode,
                s.council_mode,
                s.direct_vendor,
                s.direct_model.clone(),
                s.effort,
                s.phase,
            )
        };

        let is_busy = phase.is_running();
        let has_input = !self.input_text.trim().is_empty();
        let effort_label = match effort {
            EffortLevel::Low => "Low",
            EffortLevel::Medium => "Med",
            EffortLevel::High => "High",
            EffortLevel::Max => "Max",
        };
        let access_accent = match permission_mode {
            PermissionMode::FullAccess => ZeronTheme::text_secondary(),
            PermissionMode::WorkspaceWrite => gpui::rgb(ZeronTheme::WORKSPACE_TEXT),
            PermissionMode::Quest => gpui::rgb(ZeronTheme::QUEST_TEXT),
        };
        let skills_count = self.shared.lock().unwrap().selected_skills.len();

        let access_menu = self.show_access_menu.then(|| {
            let mut menu = div()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_menu("access", cx)))
                .absolute()
                .bottom(px(28.0))
                .left(px(0.0))
                .w(px(288.0))
                .p(px(6.0))
                .rounded(px(12.0))
                .bg(ZeronTheme::composer_outer())
                .border_1()
                .border_color(ZeronTheme::composer_outer_border())
                .flex()
                .flex_col()
                .gap(px(3.0));

            for pm in [
                PermissionMode::FullAccess,
                PermissionMode::WorkspaceWrite,
                PermissionMode::Quest,
            ] {
                let active = permission_mode == pm;
                let accent = match pm {
                    PermissionMode::FullAccess => ZeronTheme::FULL_ACCESS_TEXT,
                    PermissionMode::WorkspaceWrite => ZeronTheme::WORKSPACE_TEXT,
                    PermissionMode::Quest => ZeronTheme::QUEST_TEXT,
                };
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("dock-pm-{}", pm.label())))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .bg(if active {
                            ZeronTheme::active_row_bg()
                        } else {
                            ZeronTheme::composer_outer()
                        })
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Ok(mut s) = this.shared.lock() {
                                s.permission_mode = pm;
                                s.status_toast = format!("İzin modu: {}", pm.label());
                            }
                            this.show_access_menu = false;
                            cx.notify();
                        }))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(gpui::rgb(accent))
                                        .child(pm.label()),
                                )
                                .when(active, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(gpui::rgb(accent))
                                            .child("✓"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(ZeronTheme::text_muted())
                                .child(pm.desc()),
                        ),
                );
            }
            menu
        });

        div()
            .relative()
            .w_full()
            .flex()
            .justify_center()
            .px(px(22.0))
            .pb(px(12.0))
            .pt(px(6.0))
            .flex_shrink_0()
            .child(
                div()
                    .w(px(760.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when_some(self.render_attachment_chips("dock", cx), |el, chips| {
                        el.child(div().px(px(6.0)).child(chips))
                    })
                    // Single capsule pill (Image 3)
                    .child(
                        div()
                            .id("docked-composer-pill")
                            .w_full()
                            .min_h(px(48.0))
                            .px(px(12.0))
                            .py(px(10.0))
                            .relative()
                            .child(squircle_layer(
                                22.0,
                                gpui::rgba(0x131316d6),
                                Some(if self.composer_focused {
                                    gpui::rgb(0x3a3a42)
                                } else {
                                    gpui::rgb(0x28282d)
                                }),
                                1.0,
                            ))
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.composer_focused = true;
                                this.show_access_menu = false;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("dock-plus")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(gpui::rgb(0x26262a))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(15.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .cursor_pointer()
                                    .hover(|el| el.bg(gpui::rgb(0x323237)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.pick_attachments(cx);
                                    }))
                                    .child("+"),
                            )
                            .child(
                                div()
                                    .id("dock-input-scroll")
                                    .flex_1()
                                    .min_w_0()
                                    .max_h(px(140.0))
                                    .pb(px(4.0))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.dock_input_scroll)
                                    .when(has_input, |el| {
                                        el.child(self.render_text_with_caret(
                                            "dock",
                                            &self.input_text,
                                            self.composer_focused,
                                            cx,
                                        ))
                                    })
                                    .when(!has_input, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(1.0))
                                                .when(self.composer_focused, |el| {
                                                    el.child(self.render_caret())
                                                })
                                                .child(
                                                    div()
                                                        .text_size(px(13.5))
                                                        .text_color(ZeronTheme::placeholder())
                                                        .child("Ask anything… (Shift+Enter: alt satır)"),
                                                ),
                                        )
                                    }),
                            )
                            .child(if is_busy {
                                div()
                                    .id("dock-stop-btn")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(ZeronTheme::wash(ZeronTheme::DANGER, 0x33))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(gpui::rgb(ZeronTheme::DANGER))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.stop_run();
                                        }
                                        cx.notify();
                                    }))
                                    .child("■")
                            } else {
                                div()
                                    .id("dock-send-btn")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(if has_input {
                                        gpui::rgb(ZeronTheme::CTA_BG)
                                    } else {
                                        gpui::rgb(0x636368)
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(13.0))
                                    .text_color(gpui::rgb(ZeronTheme::CTA_INK))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.submit_active_input(cx);
                                    }))
                                    .child("↑")
                            }),
                    )
                    // Below-pill metadata strip (Image 3)
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .id("dock-access-btn")
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(px(11.5))
                                            .text_color(access_accent)
                                            .cursor_pointer()
                                            .hover(|el| el.text_color(ZeronTheme::text_primary()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.show_access_menu = this.menu_toggle_target("access", this.show_access_menu);
                                                cx.notify();
                                            }))
                                            .child("◈")
                                            .child(permission_mode.label()),
                                    )
                                    .child(
                                        div()
                                            .id("dock-skills-btn")
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(px(11.5))
                                            .text_color(if skills_count > 0 || self.show_skills_menu {
                                                gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                            } else {
                                                ZeronTheme::text_muted()
                                            })
                                            .cursor_pointer()
                                            .hover(|el| el.text_color(ZeronTheme::text_primary()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.open_skills_menu();
                                                cx.notify();
                                            }))
                                            .child(lucide("sparkles", 12.0, ZeronTheme::text_muted()))
                                            .child(if skills_count > 0 {
                                                format!("{} · {skills_count}", self.tr("Skill", "Skills"))
                                            } else {
                                                self.tr("Skill seç", "Select skills").to_string()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("dock-ws-btn")
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(px(11.5))
                                            .text_color(ZeronTheme::text_muted())
                                            .cursor_pointer()
                                            .hover(|el| el.text_color(ZeronTheme::text_primary()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if !has_ws {
                                                    this.show_branch_menu = false;
                                                    this.show_access_menu = false;
                                                    this.show_model_menu = false;
                                                    this.pick_workspace(cx);
                                                } else {
                                                    this.show_branch_menu = this.menu_toggle_target("branch", this.show_branch_menu);
                                                    this.show_access_menu = false;
                                                    this.show_model_menu = false;
                                                    if this.show_branch_menu {
                                                        refresh_git_bg(this.shared.clone(), &this.rt);
                                                    }
                                                }
                                                cx.notify();
                                            }))
                                            .child(lucide("folder", 12.0, ZeronTheme::text_muted()))
                                            .child(ws_name.clone())
                                            .when(has_ws && is_git_repo && !active_branch.is_empty(), |el| {
                                                el.child(lucide(
                                                    "git-pull-request",
                                                    11.5,
                                                    gpui::rgb(ZeronTheme::ACCENT_SOFT),
                                                ))
                                                .child(
                                                    div()
                                                        .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                                        .child(active_branch.clone()),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .id("dock-model-btn")
                                            .text_size(px(11.5))
                                            .text_color(ZeronTheme::text_secondary())
                                            .cursor_pointer()
                                            .hover(|el| el.text_color(ZeronTheme::text_primary()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.show_model_menu = this.menu_toggle_target("model", this.show_model_menu);
                                                if this.show_model_menu {
                                                    this.reset_model_picker();
                                                }
                                                this.show_access_menu = false;
                                                this.show_branch_menu = false;
                                                cx.notify();
                                            }))
                                            .child(if council_mode {
                                                format!("Council · {effort_label}")
                                            } else {
                                                self.active_direct_label()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w(px(11.0))
                                            .h(px(11.0))
                                            .rounded_full()
                                            .border_2()
                                            .border_color(gpui::rgb(0x7c5cd6)),
                                    ),
                            )
                            .when_some(access_menu, |el, menu| el.child(menu))
                            .when(self.show_branch_menu, |el| {
                                el.child(self.render_branch_menu(false, cx))
                            })
                            .when(self.show_model_menu, |el| {
                                el.child(self.render_model_menu(cx))
                            })
                            .when(self.show_skills_menu, |el| {
                                el.child(self.render_skills_menu(None, Some(28.0), 110.0, cx))
                            }),
                    ),
            )
    }

    fn render_changes_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            patches,
            ws_label,
            git_snap,
            phase,
            perm_label,
            active_model,
            ctx_pct,
            msg_count,
            elapsed_str,
            last_act,
        ) = {
            let s = self.shared.lock().unwrap();
            let ws = s
                .workspace_root
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| "Klasör seçilmedi".to_string());
            let total_chars: usize = s.messages.iter().map(|m| m.content.chars().count()).sum();
            let est_tokens = total_chars / 4;
            let cap_tokens = if s.direct_custom_id.is_some() { 8_192 } else { 128_000 };
            let pct = ((est_tokens * 100) / cap_tokens.max(1)).min(100) as u32;
            let mdl = if s.council_mode {
                "Council (3 Ajan)".to_string()
            } else if let Some(cid) = &s.direct_custom_id {
                let pname = s
                    .custom_providers
                    .iter()
                    .find(|p| &p.id == cid)
                    .map(|p| p.name.as_str())
                    .unwrap_or("Custom");
                format!("{pname} · {}", s.direct_model)
            } else {
                format!("{} · {}", s.direct_vendor.title(), s.direct_model)
            };
            let el_str = s.run_started_at.map(|t| {
                let secs = t.elapsed().as_secs();
                if secs >= 60 {
                    format!("{}m {:02}s", secs / 60, secs % 60)
                } else {
                    format!("{secs}s")
                }
            });
            let act = s
                .streaming_reply
                .as_ref()
                .and_then(|sr| sr.activities.last().cloned());
            (
                s.pending_patches.clone(),
                ws,
                s.git.clone(),
                s.phase,
                s.permission_mode.label(),
                mdl,
                pct,
                s.messages.len(),
                el_str,
                act,
            )
        };

        let host_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "Local Machine".to_string());

        let header = div()
            .h(px(42.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(lucide("monitor", 13.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_primary())
                            .child(self.tr("Çalışma Özeti", "Workspace Inspector")),
                    ),
            )
            .child(
                div()
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(6.0))
                    .bg(ZeronTheme::tab_pill_bg())
                    .text_size(px(10.0))
                    .text_color(ZeronTheme::text_muted())
                    .child(host_name),
            );

        // Card 1: Workspace + Git + PRs (Synapse minimal stat grid)
        let ws_card = div()
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::diff_card_bg())
            .border_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("insp-pick-ws")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_primary())
                            .hover(|el| el.text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_workspace(cx);
                            }))
                            .child(lucide("folder", 13.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                            .child(ws_label.clone()),
                    )
                    .when(git_snap.is_repo && !git_snap.branch.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .bg(ZeronTheme::code_bg())
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(10.5))
                                .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                .child(lucide("git-branch", 10.5, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                                .child(git_snap.branch.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("insp-go-git")
                            .flex_1()
                            .p(px(8.0))
                            .rounded(px(9.0))
                            .bg(self.theme_sidebar_bg())
                            .border_1()
                            .border_color(ZeronTheme::divider())
                            .cursor_pointer()
                            .hover(|el| el.border_color(gpui::rgb(0x3a3a42)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tab = ActiveTab::Git;
                                refresh_git_bg(this.shared.clone(), &this.rt);
                                cx.notify();
                            }))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(self.tr("Değişiklik", "Changes")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(if git_snap.changes.is_empty() {
                                        gpui::rgb(ZeronTheme::SUCCESS)
                                    } else {
                                        gpui::rgb(ZeronTheme::AMBER)
                                    })
                                    .child(if git_snap.changes.is_empty() {
                                        self.tr("Temiz", "Clean").to_string()
                                    } else {
                                        format!("{} dosya", git_snap.changes.len())
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("insp-go-prs")
                            .flex_1()
                            .p(px(8.0))
                            .rounded(px(9.0))
                            .bg(self.theme_sidebar_bg())
                            .border_1()
                            .border_color(ZeronTheme::divider())
                            .cursor_pointer()
                            .hover(|el| el.border_color(gpui::rgb(0x3a3a42)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tab = ActiveTab::Git;
                                refresh_git_bg(this.shared.clone(), &this.rt);
                                cx.notify();
                            }))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child("Pull Requests"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(format!("{} açık", git_snap.pull_requests.len())),
                            ),
                    ),
            );

        // Card 2: Context Meter + Active Model
        let bar_fill_px = ((ctx_pct as f32 / 100.0) * 280.0).max(if ctx_pct > 0 { 6.0 } else { 0.0 });
        let ctx_card = div()
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::diff_card_bg())
            .border_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .truncate()
                            .child(active_model),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .bg(ZeronTheme::tab_pill_bg())
                            .text_size(px(10.0))
                            .text_color(ZeronTheme::text_secondary())
                            .child(perm_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(format!("Context · {msg_count} mesaj")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(if ctx_pct > 80 {
                                        gpui::rgb(ZeronTheme::DANGER)
                                    } else {
                                        ZeronTheme::text_primary()
                                    })
                                    .child(format!("{ctx_pct}%")),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(5.0))
                            .rounded_full()
                            .bg(ZeronTheme::input_bg())
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(bar_fill_px))
                                    .h_full()
                                    .rounded_full()
                                    .bg(if ctx_pct > 80 {
                                        gpui::rgb(ZeronTheme::DANGER)
                                    } else {
                                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                    }),
                            ),
                    ),
            );

        // Card 3: Live Agent Run Status
        let status_card = div()
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::diff_card_bg())
            .border_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(if phase.is_running() {
                                        gpui::rgb(ZeronTheme::AMBER)
                                    } else {
                                        gpui::rgb(ZeronTheme::SUCCESS)
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(if phase.is_running() {
                                        self.tr("Ajan Çalışıyor", "Agent Running")
                                    } else {
                                        self.tr("Hazır", "Idle")
                                    }),
                            ),
                    )
                    .when_some(elapsed_str, |el, t| {
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                .child(t),
                        )
                    }),
            )
            .when_some(last_act, |el, a| {
                el.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(ZeronTheme::text_muted())
                        .truncate()
                        .child(a),
                )
            });

        let mut body = div()
            .id("inspector-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(10.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(ws_card)
            .child(ctx_card)
            .child(status_card);

        if patches.is_empty() {
            body = body.child(
                div()
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_muted())
                    .child(self.tr("Bekleyen dosya yaması yok.", "No pending file patches.")),
            );
        } else {
            let count = patches.len();
            let sel = self.selected_patch_idx.min(count - 1);
            let active_patch = &patches[sel];

            body = body.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(ZeronTheme::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_primary())
                            .child(format!(
                                "{count} file{} changed",
                                if count == 1 { "" } else { "s" }
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gpui::rgb(ZeronTheme::SUCCESS))
                            .child(format!("+{} lines", active_patch.content.lines().count())),
                    ),
            );

            let mut file_list = div()
                .p(px(6.0))
                .border_b_1()
                .border_color(ZeronTheme::border())
                .flex()
                .flex_col()
                .gap(px(2.0));

            for (idx, p) in patches.iter().enumerate() {
                let is_sel = idx == sel;
                file_list = file_list.child(
                    div()
                        .id(SharedString::from(format!("diff-file-{idx}")))
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .bg(if is_sel {
                            ZeronTheme::active_row_bg()
                        } else {
                            ZeronTheme::diff_card_bg()
                        })
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_patch_idx = idx;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(ZeronTheme::text_primary())
                                .truncate()
                                .child(p.target_file.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(gpui::rgb(ZeronTheme::AMBER))
                                .child("M"),
                        ),
                );
            }
            body = body.child(file_list);

            let mut preview = div()
                .id("diff-preview")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .py(px(6.0))
                .flex()
                .flex_col();
            for (ln, line) in active_patch.content.lines().enumerate() {
                preview = preview.child(
                    div()
                        .h(px(20.0))
                        .px(px(10.0))
                        .bg(ZeronTheme::wash(ZeronTheme::SUCCESS_WASH, 0xbb))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(24.0))
                                .text_size(px(10.5))
                                .text_color(ZeronTheme::text_muted())
                                .child(format!("{}", ln + 1)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(ZeronTheme::text_primary())
                                .child(line.to_string()),
                        ),
                );
            }
            body = body.child(preview);
        }

        div()
            .relative()
            .w(px(360.0))
            .flex_shrink_0()
            .h_full()
            .rounded(px(14.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(squircle_layer(
                14.0,
                self.theme_sidebar_bg(),
                Some(ZeronTheme::divider()),
                1.0,
            ))
            .child(header)
            .child(body)
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_muted())
                            .child(if patches.is_empty() {
                                "Ready".to_string()
                            } else {
                                format!("{} pending", patches.len())
                            }),
                    )
                    .child(
                        div()
                            .id("apply-all-right-btn")
                            .h(px(26.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .bg(if patches.is_empty() {
                                ZeronTheme::input_bg()
                            } else {
                                gpui::rgb(ZeronTheme::CTA_BG)
                            })
                            .text_size(px(11.5))
                            .text_color(if patches.is_empty() {
                                ZeronTheme::text_muted()
                            } else {
                                gpui::rgb(ZeronTheme::CTA_INK)
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.apply_all_patches();
                                }
                                cx.notify();
                            }))
                            .child(if patches.is_empty() {
                                "Apply".to_string()
                            } else {
                                format!("Apply all ({})", patches.len())
                            }),
                    ),
            )
    }

    fn render_git_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (snap, git_loading, gh_avatar_path, diff_text, sel_file, toast) = {
            let s = self.shared.lock().unwrap();
            (
                s.git.clone(),
                s.git_loading,
                s.gh_avatar_path.clone(),
                s.git_diff_text.clone(),
                s.selected_git_file.clone(),
                s.status_toast.clone(),
            )
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(ZeronTheme::text_primary())
                            .child("Git & Pull Requests"),
                    )
                    .when(snap.is_repo, |el| {
                        el.child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .bg(ZeronTheme::code_bg())
                                .text_size(px(11.0))
                                .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(lucide("git-branch", 12.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                                        .child(snap.branch.clone()),
                                ),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(340.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_muted())
                            .truncate()
                            .child(toast.lines().next().unwrap_or("").to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when(!git_loading && !snap.is_repo, |el| {
                        el.child(
                            div()
                                .id("git-init-btn")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(8.0))
                                .bg(gpui::rgb(ZeronTheme::CTA_BG))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_size(px(11.5))
                                .text_color(gpui::rgb(ZeronTheme::CTA_INK))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let root = this.shared.lock().unwrap().git_root();
                                    if let Some(dir) = root {
                                        let msg = match crate::git::init_repo(&dir) {
                                            Ok(_) => "Git deposu başlatıldı (main).".to_string(),
                                            Err(e) => e,
                                        };
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.status_toast = msg;
                                            s.refresh_git();
                                        }
                                        cx.notify();
                                    }
                                }))
                                .child("Git Başlat"),
                        )
                    })
                    .child(
                        div()
                            .id("git-new-repo-btn")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::code_bg())
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                let root = this.shared.lock().unwrap().git_root();
                                let default_name = root
                                    .as_ref()
                                    .and_then(|p| p.file_name())
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("")
                                    .to_string();
                                if let Ok(mut s) = this.shared.lock() {
                                    s.new_repo_dir = root;
                                }
                                this.new_repo_name = default_name;
                                this.new_repo_private = true;
                                this.show_new_repo_modal = true;
                                cx.notify();
                            }))
                            .child(lucide("plus", 12.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                            .child("Repo Oluştur"),
                    )
                    .child(
                        div()
                            .id("git-new-branch-btn")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::tab_pill_bg())
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .cursor_pointer()
                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let bname = this.git_commit_msg.trim().to_string();
                                if bname.is_empty() {
                                    if let Ok(mut s) = this.shared.lock() {
                                        s.status_toast = "Soldaki kutuya branch adı yazıp tıkla.".to_string();
                                    }
                                    cx.notify();
                                    return;
                                }
                                let root = this.shared.lock().unwrap().git_root();
                                if let Some(dir) = root {
                                    let msg = match crate::git::create_branch(&dir, &bname) {
                                        Ok(_) => {
                                            this.git_commit_msg.clear();
                                            format!("Yeni branch: {bname}")
                                        }
                                        Err(e) => e,
                                    };
                                    if let Ok(mut s) = this.shared.lock() {
                                        s.status_toast = msg;
                                        s.refresh_git();
                                    }
                                    cx.notify();
                                }
                            }))
                            .child(lucide("git-branch", 12.0, ZeronTheme::text_primary()))
                            .child("+ Branch"),
                    )
                    .child(if snap.gh_authed {
                        let user_url = if snap.gh_user.is_empty() {
                            "https://github.com".to_string()
                        } else {
                            format!("https://github.com/{}", snap.gh_user)
                        };
                        let initial = snap
                            .gh_user
                            .chars()
                            .next()
                            .map(|c| c.to_ascii_uppercase().to_string())
                            .unwrap_or_else(|| "G".to_string());
                        let mut av_btn = div()
                            .id("git-auth-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(8.0))
                            .overflow_hidden()
                            .bg(ZeronTheme::wash(ZeronTheme::SUCCESS, 0x22))
                            .border_1()
                            .border_color(ZeronTheme::wash(ZeronTheme::SUCCESS, 0x77))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|el| el.border_color(gpui::rgb(ZeronTheme::SUCCESS)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                #[cfg(windows)]
                                {
                                    use std::os::windows::process::CommandExt;
                                    let _ = std::process::Command::new("cmd")
                                        .args(["/C", "start", "", &user_url])
                                        .creation_flags(0x0800_0000)
                                        .spawn();
                                }
                                #[cfg(not(windows))]
                                {
                                    let _ = std::process::Command::new("xdg-open")
                                        .arg(&user_url)
                                        .spawn();
                                }
                                if let Ok(mut s) = this.shared.lock() {
                                    s.status_toast = format!("Açılıyor: {user_url}");
                                }
                                cx.notify();
                            }));
                        if let Some(av_path) = gh_avatar_path {
                            av_btn = av_btn.child(
                                gpui::img(av_path)
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(px(7.0)),
                            );
                        } else {
                            av_btn = av_btn.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(gpui::rgb(ZeronTheme::SUCCESS))
                                    .child(initial),
                            );
                        }
                        av_btn
                    } else {
                        div()
                            .id("git-auth-btn")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::tab_pill_bg())
                            .border_1()
                            .border_color(ZeronTheme::border())
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .cursor_pointer()
                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let res = crate::subscriptions::launch_terminal_command(
                                    "GitHub CLI Giriş",
                                    "gh auth login",
                                );
                                if let Ok(mut s) = this.shared.lock() {
                                    s.status_toast = match res {
                                        Ok(()) => "Terminalde `gh auth login` başlatıldı.".to_string(),
                                        Err(e) => e,
                                    };
                                }
                                cx.notify();
                            }))
                            .child("GitHub Giriş")
                    })
                    .child(
                        div()
                            .id("git-refresh-btn")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::tab_pill_bg())
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .cursor_pointer()
                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                refresh_git_bg(this.shared.clone(), &this.rt);
                                cx.notify();
                            }))
                            .child(lucide("refresh-cw", 12.0, ZeronTheme::text_secondary()))
                            .child("Yenile"),
                    )
                    .child(
                        div()
                            .id("git-pull-btn")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::tab_pill_bg())
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .cursor_pointer()
                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let root = this.shared.lock().unwrap().git_root();
                                if let Some(dir) = root {
                                    let shared = this.shared.clone();
                                    let rt_inner = this.rt.clone();
                                    if let Ok(mut s) = shared.lock() {
                                        s.status_toast = "Pull yapılıyor…".to_string();
                                    }
                                    this.rt.spawn_blocking(move || {
                                        let msg = match crate::git::pull(&dir) {
                                            Ok(o) if !o.trim().is_empty() => o.trim().to_string(),
                                            Ok(_) => "Pull tamamlandı.".to_string(),
                                            Err(e) => e,
                                        };
                                        if let Ok(mut s) = shared.lock() {
                                            s.status_toast = msg;
                                        }
                                        refresh_git_bg(shared, &rt_inner);
                                    });
                                    cx.notify();
                                }
                            }))
                            .child("↓ Pull"),
                    )
                    .child(
                        div()
                            .id("git-push-btn")
                            .h(px(28.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .bg(gpui::rgb(ZeronTheme::CTA_BG))
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(gpui::rgb(ZeronTheme::CTA_INK))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let root = this.shared.lock().unwrap().git_root();
                                if let Some(dir) = root {
                                    let shared = this.shared.clone();
                                    let rt_inner = this.rt.clone();
                                    if let Ok(mut s) = shared.lock() {
                                        s.status_toast = "Push yapılıyor…".to_string();
                                    }
                                    this.rt.spawn_blocking(move || {
                                        let msg = match crate::git::push(&dir) {
                                            Ok(_) => "Push tamamlandı.".to_string(),
                                            Err(e) => e,
                                        };
                                        if let Ok(mut s) = shared.lock() {
                                            s.status_toast = msg;
                                        }
                                        refresh_git_bg(shared, &rt_inner);
                                    });
                                    cx.notify();
                                }
                            }))
                            .child("↑ Push"),
                    ),
            );

        let mut files_list = div()
            .id("git-files-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0));

        for (idx, ch) in snap.changes.iter().enumerate() {
            let p_sel = ch.path.clone();
            let p_tog = ch.path.clone();
            let staged = ch.staged;
            let active = sel_file.as_deref() == Some(ch.path.as_str());
            let badge_col = match ch.status.as_str() {
                "A" | "U" => ZeronTheme::SUCCESS,
                "D" => ZeronTheme::DANGER,
                _ => ZeronTheme::AMBER,
            };
            files_list = files_list.child(
                div()
                    .id(SharedString::from(format!("git-chg-{idx}")))
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(7.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .bg(if active {
                        ZeronTheme::active_row_bg()
                    } else {
                        gpui::transparent_black().into()
                    })
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let root = this.shared.lock().unwrap().git_root();
                        if let Some(dir) = root {
                            let d = crate::git::git_diff(&dir, &p_sel, staged);
                            if let Ok(mut s) = this.shared.lock() {
                                s.selected_git_file = Some(p_sel.clone());
                                s.git_diff_text = d;
                            }
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(gpui::rgb(badge_col))
                                    .child(ch.status.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(ch.path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("git-stage-{idx}")))
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.0))
                            .text_color(if staged {
                                gpui::rgb(ZeronTheme::SUCCESS)
                            } else {
                                ZeronTheme::text_muted()
                            })
                            .hover(|el| el.bg(ZeronTheme::tab_pill_bg()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let root = this.shared.lock().unwrap().git_root();
                                if let Some(dir) = root {
                                    let res = if staged {
                                        crate::git::unstage_file(&dir, &p_tog)
                                    } else {
                                        crate::git::stage_file(&dir, &p_tog)
                                    };
                                    if let Ok(mut s) = this.shared.lock() {
                                        if let Err(e) = res {
                                            s.status_toast = e;
                                        }
                                        s.refresh_git();
                                    }
                                    cx.notify();
                                }
                            }))
                            .child(if staged { "−" } else { "+" }),
                    ),
            );
        }

        if snap.changes.is_empty() {
            files_list = files_list.child(
                div()
                    .p(px(10.0))
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_muted())
                    .child("Çalışma ağacı temiz."),
            );
        }

        let left_col = div()
            .w(px(310.0))
            .flex_shrink_0()
            .h_full()
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::diff_card_bg())
            .border_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_secondary())
                            .child(format!("Değişiklikler ({})", snap.changes.len())),
                    )
                    .child(
                        div()
                            .id("git-stage-all")
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(ZeronTheme::tab_pill_bg())
                            .text_size(px(10.5))
                            .text_color(ZeronTheme::text_primary())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let root = this.shared.lock().unwrap().git_root();
                                if let Some(dir) = root {
                                    let res = crate::git::stage_all(&dir);
                                    if let Ok(mut s) = this.shared.lock() {
                                        s.status_toast = match res {
                                            Ok(()) => "Tüm dosyalar stage edildi.".to_string(),
                                            Err(e) => e,
                                        };
                                        s.refresh_git();
                                    }
                                    cx.notify();
                                }
                            }))
                            .child("Stage all"),
                    ),
            )
            .child(files_list)
            .child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(ZeronTheme::border())
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("git-commit-input")
                            .min_h(px(36.0))
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(9.0))
                            .bg(ZeronTheme::input_bg())
                            .border_1()
                            .border_color(if self.git_input_focused {
                                gpui::rgb(0x3a3a42)
                            } else {
                                ZeronTheme::border()
                            })
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.git_input_focused = true;
                                this.composer_focused = false;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .flex()
                            .items_center()
                            .gap(px(1.0))
                            .when(!self.git_commit_msg.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(ZeronTheme::text_primary())
                                        .child(self.git_commit_msg.clone()),
                                )
                                .when(self.git_input_focused, |el| el.child(self.render_caret()))
                            })
                            .when(self.git_commit_msg.is_empty(), |el| {
                                el.when(self.git_input_focused, |el| el.child(self.render_caret()))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(ZeronTheme::placeholder())
                                            .child("Commit / PR başlığı… (Enter: commit)"),
                                    )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("git-commit-btn")
                                    .flex_1()
                                    .h(px(28.0))
                                    .rounded(px(8.0))
                                    .bg(ZeronTheme::tab_pill_bg())
                                    .border_1()
                                    .border_color(ZeronTheme::border())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.5))
                                    .text_color(ZeronTheme::text_primary())
                                    .cursor_pointer()
                                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.submit_active_input(cx);
                                    }))
                                    .child("Commit"),
                            )
                            .child(
                                div()
                                    .id("git-create-pr-btn")
                                    .flex_1()
                                    .h(px(28.0))
                                    .rounded(px(8.0))
                                    .bg(ZeronTheme::code_bg())
                                    .border_1()
                                    .border_color(ZeronTheme::wash(ZeronTheme::ACCENT, 0x44))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.5))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .cursor_pointer()
                                    .hover(|el| el.bg(ZeronTheme::wash(ZeronTheme::ACCENT, 0x33)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let title = if this.git_commit_msg.trim().is_empty() {
                                            "Updates from Synapse IDE".to_string()
                                        } else {
                                            this.git_commit_msg.trim().to_string()
                                        };
                                        let root = this.shared.lock().unwrap().git_root();
                                        if let Some(dir) = root {
                                            let msg = match crate::git::create_pr(&dir, &title, "") {
                                                Ok(url) => format!("PR açıldı: {url}"),
                                                Err(e) => e,
                                            };
                                            if let Ok(mut s) = this.shared.lock() {
                                                s.status_toast = msg;
                                                s.refresh_git();
                                            }
                                            cx.notify();
                                        }
                                    }))
                                    .child("PR Aç"),
                            ),
                    ),
            );

        let mut diff_box = div()
            .id("git-diff-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .py(px(8.0))
            .flex()
            .flex_col();

        for line in diff_text.lines().take(240) {
            let (bg_col, fg_col) = if line.starts_with('+') && !line.starts_with("+++") {
                (ZeronTheme::wash(0x1f3629, 0xbb), gpui::rgb(0x8de0b4))
            } else if line.starts_with('-') && !line.starts_with("---") {
                (ZeronTheme::wash(0x3a2023, 0xbb), gpui::rgb(0xf49d97))
            } else if line.starts_with("@@") {
                (ZeronTheme::wash(0x232329, 0xaa), gpui::rgb(ZeronTheme::ACCENT_SOFT))
            } else {
                (gpui::transparent_black().into(), ZeronTheme::text_secondary())
            };
            diff_box = diff_box.child(
                div()
                    .px(px(12.0))
                    .min_h(px(18.0))
                    .bg(bg_col)
                    .text_size(px(11.0))
                    .text_color(fg_col)
                    .child(line.to_string()),
            );
        }
        if diff_text.is_empty() {
            diff_box = diff_box.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_muted())
                    .child("Farkı görmek için soldan bir dosya seç."),
            );
        }

        let mut pr_list = div().flex().flex_col().gap(px(6.0));
        for pr in &snap.pull_requests {
            let num = pr.number;
            pr_list = pr_list.child(
                div()
                    .p(px(10.0))
                    .rounded(px(9.0))
                    .bg(ZeronTheme::input_bg())
                    .border_1()
                    .border_color(ZeronTheme::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(format!("#{} {}", pr.number, pr.title)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(format!("{} · {}", pr.branch, pr.author)),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("merge-pr-{num}")))
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .bg(ZeronTheme::wash(ZeronTheme::SUCCESS, 0x26))
                            .text_size(px(11.0))
                            .text_color(gpui::rgb(ZeronTheme::SUCCESS))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let root = this.shared.lock().unwrap().git_root();
                                if let Some(dir) = root {
                                    let msg = match crate::git::merge_pr(&dir, num) {
                                        Ok(m) => m,
                                        Err(e) => e,
                                    };
                                    if let Ok(mut s) = this.shared.lock() {
                                        s.status_toast = msg;
                                        s.refresh_git();
                                    }
                                    cx.notify();
                                }
                            }))
                            .child("Merge"),
                    ),
            );
        }
        if snap.pull_requests.is_empty() {
            pr_list = pr_list.child(
                div()
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_muted())
                    .child(if git_loading {
                        "Git durumu kontrol ediliyor…".to_string()
                    } else if snap.gh_available {
                        "Açık Pull Request yok.".to_string()
                    } else {
                        "PR listesi için `gh` CLI kur (`winget install GitHub.cli`).".to_string()
                    }),
            );
        }

        let mut branches_row = div().flex().flex_wrap().gap(px(6.0));
        for br in snap.branches.iter().take(8) {
            let bname = br.clone();
            let active = br == &snap.branch;
            branches_row = branches_row.child(
                div()
                    .id(SharedString::from(format!("git-br-{br}")))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active {
                        ZeronTheme::code_bg()
                    } else {
                        ZeronTheme::tab_pill_bg()
                    })
                    .text_size(px(11.0))
                    .text_color(if active {
                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                    } else {
                        ZeronTheme::text_secondary()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let root = this.shared.lock().unwrap().git_root();
                        if let Some(dir) = root {
                            let msg = match crate::git::checkout_branch(&dir, &bname) {
                                Ok(_) => format!("Branch: {bname}"),
                                Err(e) => e,
                            };
                            if let Ok(mut s) = this.shared.lock() {
                                s.status_toast = msg;
                                s.refresh_git();
                            }
                            cx.notify();
                        }
                    }))
                    .child(br.clone()),
            );
        }

        let right_col = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(8.0))
                            .border_b_1()
                            .border_color(ZeronTheme::border())
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_secondary())
                            .child(sel_file.unwrap_or_else(|| "Diff".to_string())),
                    )
                    .child(diff_box),
            )
            .child(
                div()
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(format!("Pull Requests ({})", snap.pull_requests.len())),
                            )
                            .child(branches_row),
                    )
                    .child(pr_list),
            )
            .when(!snap.remote_repos.is_empty(), |el| {
                let mut repo_pills = div()
                    .id("git-remote-repos-scroll")
                    .max_h(px(96.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0));
                for rr in &snap.remote_repos {
                    let is_local = snap
                        .local_repos
                        .iter()
                        .find(|lr| lr.name.eq_ignore_ascii_case(&rr.name))
                        .map(|lr| lr.path.clone());
                    let rurl = rr.url.clone();
                    let rname = rr.name.clone();
                    let is_cur = snap.remote_url.contains(&rr.full_name)
                        || snap.remote_url.contains(&rr.name);
                    let badge_col = if rr.is_private {
                        ZeronTheme::AMBER
                    } else {
                        ZeronTheme::TEAL
                    };
                    repo_pills = repo_pills.child(
                        div()
                            .id(SharedString::from(format!("git-rp-{}", rr.full_name)))
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(7.0))
                            .cursor_pointer()
                            .bg(if is_cur {
                                ZeronTheme::code_bg()
                            } else {
                                ZeronTheme::input_bg()
                            })
                            .border_1()
                            .border_color(if is_cur {
                                ZeronTheme::wash(ZeronTheme::ACCENT, 0x66)
                            } else {
                                ZeronTheme::border()
                            })
                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let shared = this.shared.clone();
                                let rt = this.rt.clone();
                                if let Some(path) = is_local.clone() {
                                    if let Ok(mut s) = shared.lock() {
                                        s.workspace_root = Some(path);
                                        s.status_toast = format!("Repo: {rname}");
                                    }
                                    refresh_git_bg(shared, &rt);
                                } else {
                                    let url = rurl.clone();
                                    let name = rname.clone();
                                    if let Ok(mut s) = shared.lock() {
                                        s.status_toast = format!("Klonlanıyor: {name}…");
                                    }
                                    let rt_inner = rt.clone();
                                    rt.spawn_blocking(move || {
                                        let parent = shared
                                            .lock()
                                            .ok()
                                            .and_then(|s| s.git_root())
                                            .and_then(|p| {
                                                p.parent().map(std::path::Path::to_path_buf)
                                            })
                                            .or_else(|| std::env::current_dir().ok());
                                        if let Some(dir) = parent {
                                            match crate::git::clone_repo(&dir, &url) {
                                                Ok(cloned) => {
                                                    if let Ok(mut s) = shared.lock() {
                                                        s.workspace_root = Some(cloned);
                                                        s.status_toast =
                                                            format!("Açıldı: {name}");
                                                    }
                                                    refresh_git_bg(shared, &rt_inner);
                                                }
                                                Err(e) => {
                                                    if let Ok(mut s) = shared.lock() {
                                                        s.status_toast = e;
                                                    }
                                                }
                                            }
                                        }
                                    });
                                }
                                cx.notify();
                            }))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(if is_cur {
                                        gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                    } else {
                                        ZeronTheme::text_secondary()
                                    })
                                    .child(rr.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(gpui::rgb(badge_col))
                                    .child(if rr.is_private { "priv" } else { "pub" }),
                            ),
                    );
                }
                el.child(
                    div()
                        .p(px(12.0))
                        .rounded(px(12.0))
                        .bg(ZeronTheme::diff_card_bg())
                        .border_1()
                        .border_color(ZeronTheme::divider())
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(ZeronTheme::text_primary())
                                .child(format!(
                                    "GitHub Repolar ({}) · public & private",
                                    snap.remote_repos.len()
                                )),
                        )
                        .child(repo_pills),
                )
            });

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(16.0))
            .rounded(px(14.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(squircle_layer(
                14.0,
                self.theme_sidebar_bg(),
                Some(ZeronTheme::divider()),
                1.0,
            ))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(10.0))
                    .child(left_col)
                    .child(right_col),
            )
    }

    fn render_workflow_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (graph, states) = {
            let s = self.shared.lock().unwrap();
            (s.workflow.clone(), s.workflow_states.clone())
        };

        // Compute normalized, non-overlapping node positions
        let node_w: f32 = 166.0;
        let node_h: f32 = 76.0;
        let max_x = graph
            .nodes
            .iter()
            .map(|n| n.x)
            .fold(1.0_f32, f32::max);
        let max_y = graph
            .nodes
            .iter()
            .map(|n| n.y)
            .fold(1.0_f32, f32::max);

        // Scale down horizontally when needed so the whole flow breathes nicely
        let scale_x = if max_x > 1020.0 {
            920.0 / max_x
        } else {
            0.78
        };
        let scale_y = if max_y > 420.0 { 0.80 } else { 0.90 };

        let (pan_x, pan_y) = self.wf_pan;
        let mut pos_map: std::collections::HashMap<String, (f32, f32)> =
            std::collections::HashMap::new();
        for n in &graph.nodes {
            let x = 28.0 + n.x * scale_x + pan_x;
            let y = 36.0 + n.y * scale_y + pan_y;
            pos_map.insert(n.id.clone(), (x, y));
        }

        // Prepare edge descriptors for native GPUI Bezier curve canvas
        let edge_draw: Vec<(f32, f32, f32, f32, String)> = graph
            .edges
            .iter()
            .filter_map(|e| {
                let (ax, ay) = *pos_map.get(&e.from)?;
                let (bx, by) = *pos_map.get(&e.to)?;
                Some((
                    ax + node_w,
                    ay + node_h * 0.5,
                    bx,
                    by + node_h * 0.5,
                    e.condition.clone(),
                ))
            })
            .collect();

        let edge_canvas = gpui::canvas(
            |_bounds, _window, _cx| (),
            move |bounds, _, window, _cx| {
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();
                for (x1, y1, x2, y2, cond) in &edge_draw {
                    let mut builder = gpui::PathBuilder::stroke(px(1.6));
                    let p0 = gpui::point(px(ox + *x1), px(oy + *y1));
                    let p3 = gpui::point(px(ox + *x2), px(oy + *y2));
                    builder.move_to(p0);
                    let color = if cond == "approved" {
                        gpui::rgba(0x5dc496aa)
                    } else if cond == "revise" {
                        gpui::rgba(0xe9a64b99)
                    } else {
                        gpui::rgba(0x7c7c8866)
                    };
                    if cond == "revise" {
                        let loop_y = y1.max(*y2) + 150.0;
                        builder.cubic_bezier_to(
                            p3,
                            gpui::point(px(ox + *x1 + 36.0), px(oy + loop_y)),
                            gpui::point(px(ox + *x2 - 36.0), px(oy + loop_y)),
                        );
                    } else {
                        let dx = (x2 - x1).abs().max(44.0) * 0.45;
                        builder.cubic_bezier_to(
                            p3,
                            gpui::point(px(ox + *x1 + dx), px(oy + *y1)),
                            gpui::point(px(ox + *x2 - dx), px(oy + *y2)),
                        );
                    }
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        let mut inner_canvas = div()
            .relative()
            .size_full()
            .child(edge_canvas);

        for node in &graph.nodes {
            let nid = node.id.clone();
            let (nx, ny) = pos_map.get(&node.id).copied().unwrap_or((30.0, 40.0));
            let selected = self.selected_node_id.as_deref() == Some(node.id.as_str());
            let (badge_txt, badge_col) = match node.kind {
                WorkflowNodeKind::Trigger => ("INPUT", ZeronTheme::TEAL),
                WorkflowNodeKind::Manager => ("MANAGER", ZeronTheme::CLAUDE),
                WorkflowNodeKind::Agent => ("AGENT", ZeronTheme::TEXT_SECONDARY),
                WorkflowNodeKind::Skill => ("SKILL", ZeronTheme::ACCENT_SOFT),
                WorkflowNodeKind::Auditor => ("AUDITOR", ZeronTheme::SUCCESS),
                WorkflowNodeKind::Output => ("OUTPUT", ZeronTheme::TEXT_PRIMARY),
            };
            let run_st = states.get(&node.id).map(|st| st.state.as_str());
            let border_col = if selected {
                gpui::rgb(ZeronTheme::ACCENT_SOFT)
            } else if run_st == Some("running") {
                gpui::rgb(ZeronTheme::AMBER)
            } else if run_st == Some("done") {
                gpui::rgb(ZeronTheme::SUCCESS)
            } else {
                gpui::rgb(0x282830)
            };

            let meta = match node.kind {
                WorkflowNodeKind::Trigger => "User prompt".to_string(),
                WorkflowNodeKind::Output => "Multi-file diff".to_string(),
                WorkflowNodeKind::Skill
                    if node.vendor.is_none() && node.custom_provider_id.is_none() =>
                {
                    "Passthrough · Context".to_string()
                }
                _ => format!(
                    "{} · {}",
                    node.vendor.map(|v| v.title()).unwrap_or("API"),
                    node.model
                ),
            };

            let has_in = node.kind != WorkflowNodeKind::Trigger;
            let has_out = node.kind != WorkflowNodeKind::Output;

            let nid_drag = node.id.clone();
            let orig_x = node.x;
            let orig_y = node.y;
            let sx = scale_x;
            let sy = scale_y;
            inner_canvas = inner_canvas.child(
                div()
                    .id(SharedString::from(format!("wf-node-{}", node.id)))
                    .absolute()
                    .left(px(nx))
                    .top(px(ny))
                    .w(px(node_w))
                    .min_h(px(node_h))
                    .px(px(11.0))
                    .py(px(10.0))
                    .rounded(px(11.0))
                    .bg(gpui::rgba(0x16161beb))
                    .border_1()
                    .border_color(border_col)
                    .cursor_grab()
                    .hover(|el| el.bg(gpui::rgb(0x1d1d24)))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let mx: f32 = ev.position.x.into();
                            let my: f32 = ev.position.y.into();
                            this.selected_node_id = Some(nid_drag.clone());
                            this.wf_drag = Some((nid_drag.clone(), mx, my, orig_x, orig_y, sx, sy));
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_node_id = Some(nid.clone());
                        cx.notify();
                    }))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    // Left port dot
                    .when(has_in, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(-4.5))
                                .top(px(node_h * 0.5 - 4.0))
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(gpui::rgb(0x2a2a32))
                                .border_1()
                                .border_color(gpui::rgb(0x52525e)),
                        )
                    })
                    // Right port dot
                    .when(has_out, |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(-4.5))
                                .top(px(node_h * 0.5 - 4.0))
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(gpui::rgb(0x2a2a32))
                                .border_1()
                                .border_color(gpui::rgb(0x52525e)),
                        )
                    })
                    // Compact pill badge (NOT full width!)
                    .child(
                        div().flex().child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(ZeronTheme::wash(badge_col, 0x26))
                                .text_size(px(9.0))
                                .text_color(gpui::rgb(badge_col))
                                .child(badge_txt),
                        ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_primary())
                            .truncate()
                            .child(node.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(ZeronTheme::text_muted())
                            .truncate()
                            .child(meta),
                    ),
            );
        }

        let scroll_canvas = div()
            .id("wf-canvas-scroll")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .cursor_grab()
            .bg(gpui::rgba(0x0b0b0ec8))
            .rounded(px(12.0))
            .border_1()
            .border_color(ZeronTheme::divider())
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    let mx: f32 = ev.position.x.into();
                    let my: f32 = ev.position.y.into();
                    this.wf_pan_drag = Some((mx, my, this.wf_pan.0, this.wf_pan.1));
                    cx.notify();
                }),
            )
            .child(inner_canvas);

        let inspector = self
            .selected_node_id
            .as_ref()
            .and_then(|id| graph.nodes.iter().find(|n| &n.id == id))
            .map(|n| {
                let del_id = n.id.clone();
                let deletable = n.kind != WorkflowNodeKind::Trigger
                    && n.kind != WorkflowNodeKind::Output;
                div()
                    .w(px(252.0))
                    .flex_shrink_0()
                    .h_full()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(n.title.clone()),
                            )
                            .when(deletable, |el| {
                                el.child(
                                    div()
                                        .id("wf-del-node")
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(5.0))
                                        .bg(ZeronTheme::wash(ZeronTheme::DANGER, 0x22))
                                        .text_size(px(10.0))
                                        .text_color(gpui::rgb(ZeronTheme::DANGER))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Ok(mut s) = this.shared.lock() {
                                                s.workflow.nodes.retain(|x| x.id != del_id);
                                                s.workflow.edges.retain(|e| {
                                                    e.from != del_id && e.to != del_id
                                                });
                                                s.save_workflow();
                                            }
                                            this.selected_node_id = None;
                                            cx.notify();
                                        }))
                                        .child("Sil"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_muted())
                            .child(if !n.skill_source.is_empty() {
                                format!("Kaynak: {}", n.skill_source)
                            } else {
                                format!(
                                    "{} · {}",
                                    n.vendor.map(|v| v.title()).unwrap_or("Sistem"),
                                    if n.model.is_empty() {
                                        "default"
                                    } else {
                                        n.model.as_str()
                                    }
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("wf-insp-prompt")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::composer_inner())
                            .border_1()
                            .border_color(ZeronTheme::border())
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(ZeronTheme::text_secondary())
                            .child(if n.system_prompt.is_empty() {
                                "Talimat yok.".to_string()
                            } else {
                                n.system_prompt.clone()
                            }),
                    )
            });

        let has_wf_prompt = !self.wf_prompt.trim().is_empty();

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(14.0))
            .rounded(px(14.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(squircle_layer(
                14.0,
                self.theme_sidebar_bg(),
                Some(ZeronTheme::divider()),
                1.0,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .child(lucide("workflow", 14.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.5))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(graph.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("wf-tpl-btn")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .bg(ZeronTheme::tab_pill_bg())
                                    .border_1()
                                    .border_color(ZeronTheme::border())
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_secondary())
                                    .cursor_pointer()
                                    .hover(|el| {
                                        el.bg(ZeronTheme::hover_bg())
                                            .text_color(ZeronTheme::text_primary())
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut s) = this.shared.lock() {
                                            let next = if s.active_template == "security-audit" {
                                                "default"
                                            } else {
                                                "security-audit"
                                            };
                                            s.apply_template(next);
                                        }
                                        this.selected_node_id = None;
                                        cx.notify();
                                    }))
                                    .child("Şablon Değiştir"),
                            )
                            .child(
                                div()
                                    .id("wf-add-skill")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .bg(ZeronTheme::code_bg())
                                    .border_1()
                                    .border_color(ZeronTheme::wash(ZeronTheme::ACCENT, 0x44))
                                    .text_size(px(11.0))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_skill_from_file(cx);
                                    }))
                                    .child(lucide("plus", 11.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                                    .child("Skill (.md)"),
                            )
                            .child(
                                div()
                                    .id("wf-save")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .bg(ZeronTheme::tab_pill_bg())
                                    .border_1()
                                    .border_color(ZeronTheme::border())
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .cursor_pointer()
                                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.save_workflow();
                                        }
                                        cx.notify();
                                    }))
                                    .child("Save"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .gap(px(10.0))
                    .child(scroll_canvas)
                    .when_some(inspector, |el, insp| el.child(insp)),
            )
            .child(
                div()
                    .h(px(44.0))
                    .pl(px(14.0))
                    .pr(px(8.0))
                    .rounded_full()
                    .bg(gpui::rgba(0x131316d6))
                    .border_1()
                    .border_color(gpui::rgb(0x28282d))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(1.0))
                            .when(has_wf_prompt, |el| {
                                el.child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(ZeronTheme::text_primary())
                                        .child(self.wf_prompt.clone()),
                                )
                                .child(self.render_caret())
                            })
                            .when(!has_wf_prompt, |el| {
                                el.child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(ZeronTheme::placeholder())
                                        .child("Otomasyon akışına görev yaz… (Enter: çalıştır)"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("wf-run-btn")
                            .h(px(28.0))
                            .px(px(14.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .bg(if has_wf_prompt {
                                gpui::rgb(ZeronTheme::CTA_BG)
                            } else {
                                gpui::rgb(0x2a2a30)
                            })
                            .text_size(px(11.5))
                            .text_color(if has_wf_prompt {
                                gpui::rgb(ZeronTheme::CTA_INK)
                            } else {
                                ZeronTheme::text_secondary()
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.submit_active_input(cx);
                            }))
                            .child("Run"),
                    ),
            )
    }

    fn render_council_view(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        let council = self.shared.lock().unwrap().council.clone();
        let mut list = div()
            .id("council-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.0));
        for step in council {
            list = list.child(
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(step.role_title),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(ZeronTheme::code_bg())
                                    .text_size(px(11.0))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .child(format!("{} · {}", step.vendor.title(), step.model)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_secondary())
                            .child(step.system_prompt),
                    ),
            );
        }

        div()
            .id("council-pane")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(14.0))
            .overflow_y_scroll()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(squircle_layer(
                14.0,
                self.theme_sidebar_bg(),
                Some(ZeronTheme::divider()),
                1.0,
            ))
            .child(
                div()
                    .text_size(px(15.0))
                    .text_color(ZeronTheme::text_primary())
                    .child("Council Roles"),
            )
            .child(list)
    }

    fn mcp_buf(&mut self) -> &mut String {
        match self.mcp_focus {
            1 => &mut self.mcp_name_input,
            3 => &mut self.prov_name,
            4 => &mut self.prov_url,
            5 => &mut self.prov_key,
            6 => &mut self.prov_models,
            _ => &mut self.mcp_target_input,
        }
    }

    fn toast(&self, msg: impl Into<String>) {
        if let Ok(mut s) = self.shared.lock() {
            s.status_toast = msg.into();
        }
    }

    fn add_custom_provider(&mut self, cx: &mut Context<Self>) {
        let name = self.prov_name.trim().to_string();
        let base_url = self.prov_url.trim().to_string();
        if name.is_empty() || base_url.is_empty() {
            self.toast("Sağlayıcı adı ve API adresi zorunlu.");
            return;
        }
        let models: Vec<String> = self
            .prov_models
            .split(',')
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .collect();
        if models.is_empty() {
            self.toast("En az bir model adı gir veya \"Modelleri getir\"e bas.");
            return;
        }
        let prov = crate::protocol::CustomLlmProvider {
            id: format!("custom-{}", chrono::Utc::now().timestamp_millis()),
            name: name.clone(),
            base_url,
            api_key: self.prov_key.trim().to_string(),
            models,
        };
        if let Ok(mut s) = self.shared.lock() {
            s.custom_providers.push(prov);
            crate::state::save_json_config("custom_providers.json", &s.custom_providers);
            s.status_toast = format!("{name} sağlayıcısı eklendi.");
        }
        self.prov_name.clear();
        self.prov_url.clear();
        self.prov_key.clear();
        self.prov_models.clear();
        self.mcp_focus = 0;
        cx.notify();
    }

    fn fetch_provider_models(&mut self, cx: &mut Context<Self>) {
        let url = self.prov_url.trim().to_string();
        let key = self.prov_key.trim().to_string();
        if url.is_empty() {
            self.toast("Önce API adresini gir.");
            cx.notify();
            return;
        }
        self.toast("Modeller getiriliyor…");
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { crate::providers::fetch_custom_provider_models(&url, &key).await })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(models) => {
                        app.toast(format!("{} model çekildi.", models.len()));
                        app.prov_models = models.join(", ");
                    }
                    Err(e) => app.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn check_updates(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut s) = self.shared.lock() {
            if s.update_info.checking || s.update_info.installing {
                return;
            }
            s.update_info.checking = true;
        }
        let shared = self.shared.clone();
        self.rt.spawn(async move {
            let info = crate::updater::check_github_release().await;
            if let Ok(mut s) = shared.lock() {
                s.update_info = info;
            }
        });
        cx.notify();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let (url, name) = {
            let Ok(mut s) = self.shared.lock() else { return };
            if s.update_info.installing {
                return;
            }
            let Some(url) = s.update_info.download_url.clone() else {
                s.status_toast = "İndirilebilir kurulum dosyası bulunamadı.".to_string();
                return;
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
        let shared = self.shared.clone();
        self.rt.spawn(async move {
            let res = crate::updater::download_and_launch_installer(&url, &name).await;
            let ok = res.is_ok();
            if let Ok(mut s) = shared.lock() {
                s.update_info.installing = false;
                let msg = match res {
                    Ok(m) | Err(m) => m,
                };
                s.update_info.status_text = msg.clone();
                s.status_toast = msg;
            }
            #[cfg(target_os = "windows")]
            if ok {
                tokio::time::sleep(Duration::from_millis(800)).await;
                std::process::exit(0);
            }
            let _ = ok;
        });
        cx.notify();
    }

    fn settings_field(
        &self,
        id: &'static str,
        focus: u8,
        value: &str,
        placeholder: &'static str,
        secret: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focused = self.mcp_focus == focus;
        let shown = if secret {
            "•".repeat(value.chars().count())
        } else {
            value.to_string()
        };
        let empty = value.is_empty();
        div()
            .id(id)
            .w_full()
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(8.0))
            .bg(ZeronTheme::composer_inner())
            .border_1()
            .border_color(if focused {
                gpui::rgb(0x3a3a42)
            } else {
                ZeronTheme::border()
            })
            .cursor_text()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.mcp_focus = focus;
                this.design_input_focused = false;
                this.composer_focused = false;
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
            .flex()
            .items_center()
            .gap(px(1.0))
            .overflow_hidden()
            .when(!empty, |el| {
                el.child(
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(ZeronTheme::text_primary())
                        .child(shown),
                )
                .when(focused, |el| el.child(self.render_caret()))
            })
            .when(empty, |el| {
                el.when(focused, |el| el.child(self.render_caret())).child(
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(ZeronTheme::placeholder())
                        .child(placeholder),
                )
            })
    }

    fn render_update_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let u = self.shared.lock().unwrap().update_info.clone();
        let status = if u.checking {
            "Kontrol ediliyor…".to_string()
        } else {
            u.status_text.clone()
        };
        let can_install = u.update_available && u.download_url.is_some() && !u.installing;
        div()
            .p(px(14.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::diff_card_bg())
            .border_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(ZeronTheme::text_primary())
                            .child(format!("Synapse IDE · v{}", u.current_version)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(if u.update_available {
                                gpui::rgb(ZeronTheme::SUCCESS)
                            } else {
                                ZeronTheme::text_muted()
                            })
                            .child(status),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        pill_btn(
                            SharedString::from("upd-check"),
                            if u.checking {
                                "Kontrol ediliyor…"
                            } else {
                                "Güncellemeleri kontrol et"
                            },
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.check_updates(cx))),
                    )
                    .when(can_install, |el| {
                        el.child(
                            pill_btn(SharedString::from("upd-install"), "Güncelle ve yeniden başlat", true)
                                .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
                        )
                    })
                    .when(u.installing, |el| {
                        el.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(ZeronTheme::text_muted())
                                .child("İndiriliyor…"),
                        )
                    }),
            )
    }

    fn render_provider_settings(
        &self,
        providers: &[crate::protocol::CustomLlmProvider],
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut presets = div().flex().flex_wrap().gap(px(8.0));
        for (label, url, models) in [
            ("OpenRouter", "https://openrouter.ai/api/v1", "deepseek/deepseek-r1, qwen/qwen3-coder, moonshotai/kimi-k2"),
            ("DeepSeek", "https://api.deepseek.com/v1", "deepseek-reasoner, deepseek-chat"),
            ("Groq", "https://api.groq.com/openai/v1", "llama-3.3-70b-versatile, qwen-qwq-32b"),
            ("Ollama (Yerel)", "http://localhost:11434/v1", "qwen2.5-coder:32b, llama3.3"),
        ] {
            presets = presets.child(
                pill_btn(SharedString::from(format!("prov-preset-{label}")), label, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.prov_name = label.to_string();
                        this.prov_url = url.to_string();
                        this.prov_models = models.to_string();
                        cx.notify();
                    }),
                ),
            );
        }

        let label = |t: &'static str| {
            div()
                .text_size(px(11.0))
                .text_color(ZeronTheme::text_muted())
                .child(t)
        };

        let form = div()
            .p(px(14.0))
            .rounded(px(12.0))
            .bg(ZeronTheme::diff_card_bg())
            .border_1()
            .border_color(ZeronTheme::divider())
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(ZeronTheme::text_primary())
                            .child("Yeni sağlayıcı"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_muted())
                            .child("OpenAI uyumlu bir API bağla veya yerel bir model kullan."),
                    ),
            )
            .child(presets)
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(label("Sağlayıcı adı"))
                            .child(self.settings_field("prov-name", 3, &self.prov_name, "OpenRouter", false, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(label("API adresi"))
                            .child(self.settings_field("prov-url", 4, &self.prov_url, "https://openrouter.ai/api/v1", false, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(label("API anahtarı"))
                    .child(self.settings_field("prov-key", 5, &self.prov_key, "Yerel Ollama için boş bırakabilirsin", true, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(label("Modeller"))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(div().flex_1().min_w_0().child(self.settings_field(
                                "prov-models",
                                6,
                                &self.prov_models,
                                "Model adlarını virgülle ayır",
                                false,
                                cx,
                            )))
                            .child(
                                pill_btn(SharedString::from("prov-fetch"), "Modelleri getir", false)
                                    .h(px(32.0))
                                    .on_click(cx.listener(|this, _, _, cx| this.fetch_provider_models(cx))),
                            ),
                    ),
            )
            .child(
                div().flex().justify_end().child(
                    pill_btn(SharedString::from("prov-add"), "+ Sağlayıcı ekle", true)
                        .on_click(cx.listener(|this, _, _, cx| this.add_custom_provider(cx))),
                ),
            );

        let mut list = div().flex().flex_col().gap(px(6.0));
        for p in providers {
            let id_del = p.id.clone();
            let prov_test = p.clone();
            let shared = self.shared.clone();
            let rt = self.rt.clone();
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(ZeronTheme::composer_inner())
                    .border_1()
                    .border_color(ZeronTheme::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(p.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(format!("{} · {} model", p.base_url, p.models.len())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                pill_btn(SharedString::from(format!("prov-test-{}", p.id)), "Test", false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toast("Test ediliyor…");
                                        let prov = prov_test.clone();
                                        let shared = shared.clone();
                                        rt.spawn(async move {
                                            let (_, msg) = crate::providers::test_custom_provider(&prov).await;
                                            if let Ok(mut s) = shared.lock() {
                                                s.status_toast = msg;
                                            }
                                        });
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_btn(SharedString::from(format!("prov-del-{}", p.id)), "Sil", false)
                                    .text_color(gpui::rgb(ZeronTheme::DANGER))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.custom_providers.retain(|x| x.id != id_del);
                                            if s.direct_custom_id.as_deref() == Some(id_del.as_str()) {
                                                s.direct_custom_id = None;
                                            }
                                            crate::state::save_json_config(
                                                "custom_providers.json",
                                                &s.custom_providers,
                                            );
                                            s.status_toast = "Sağlayıcı silindi.".to_string();
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(form)
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(ZeronTheme::text_primary())
                    .child("Sağlayıcılarım"),
            )
            .child(if providers.is_empty() {
                div()
                    .text_size(px(11.5))
                    .text_color(ZeronTheme::text_muted())
                    .child("Henüz sağlayıcı eklenmedi.")
                    .into_any_element()
            } else {
                list.into_any_element()
            })
    }

    fn render_settings_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (accounts, quotas, custom_providers) = {
            let s = self.shared.lock().unwrap();
            (
                s.accounts.clone(),
                s.quotas.clone(),
                s.custom_providers.clone(),
            )
        };

        let mut cards = div().flex().flex_col().gap(px(8.0));
        for acc in accounts {
            let col = match &acc.state {
                ConnectionState::Connected { .. } => ZeronTheme::SUCCESS,
                ConnectionState::NeedsLogin { .. } => ZeronTheme::AMBER,
                _ => ZeronTheme::DANGER,
            };
            let detail_txt = match &acc.state {
                ConnectionState::Connected { version } => format!("Installed · {version}"),
                ConnectionState::NeedsLogin { version } => format!("Login required · {version}"),
                ConnectionState::CliNotFound => "CLI not found".to_string(),
                ConnectionState::Error(e) => e.clone(),
                ConnectionState::Checking => "Checking…".to_string(),
                ConnectionState::Unknown => "Pending".to_string(),
            };
            let q_text = quotas
                .iter()
                .find(|q| q.vendor == acc.vendor && q.has_live_pct)
                .map(|q| {
                    format!(
                        "5h %{:.0} · 7d %{:.0}",
                        q.window_5h_used_pct, q.weekly_used_pct
                    )
                })
                .unwrap_or_else(|| "No official quota API".to_string());

            let vendor = acc.vendor;
            let action_label = match &acc.state {
                ConnectionState::CliNotFound => Some(self.tr("Kur", "Install")),
                ConnectionState::Connected { .. } => Some(self.tr("Çıkış", "Sign out")),
                ConnectionState::Checking => None,
                _ => Some(self.tr("Bağla", "Connect")),
            };
            let action_btn = action_label.map(|label| {
                let ready = acc.state.is_ready();
                div()
                    .id(SharedString::from(format!("sub-action-{}", vendor.binary_name())))
                    .h(px(24.0))
                    .px(px(10.0))
                    .rounded(px(7.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .when(ready, |el| {
                        el.bg(ZeronTheme::input_bg())
                            .text_color(ZeronTheme::text_secondary())
                    })
                    .when(!ready, |el| {
                        el.bg(ZeronTheme::tab_pill_bg())
                            .text_color(ZeronTheme::text_primary())
                    })
                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.run_subscription_action(vendor, cx);
                    }))
                    .child(label)
            });

            cards = cards.child(
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(acc.vendor.title()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(detail_txt),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_secondary())
                                    .child(q_text),
                            )
                            .when_some(action_btn, |el, btn| el.child(btn))
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(6.0))
                                    .bg(ZeronTheme::wash(col, 0x26))
                                    .text_size(px(10.5))
                                    .text_color(gpui::rgb(col))
                                    .child(if acc.state.is_ready() {
                                        "Connected"
                                    } else {
                                        "Auth"
                                    }),
                            ),
                    ),
            );
        }

        let stab = self.settings_tab;
        let update_card = self.render_update_card(cx);
        let provider_panel = self.render_provider_settings(&custom_providers, cx);
        let tab_bar = {
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .p(px(3.0))
                .rounded(px(10.0))
                .bg(ZeronTheme::input_bg());
            for (t, label) in [
                (SettingsTab::General, self.tr("Genel", "General")),
                (SettingsTab::Providers, self.tr("Sağlayıcılar", "Providers")),
                (SettingsTab::Appearance, self.tr("Görünüm", "Appearance")),
                (SettingsTab::Mcp, "MCP"),
                (SettingsTab::Design, self.tr("Tasarım", "Design")),
            ] {
                let active = stab == t;
                row = row.child(
                    div()
                        .id(SharedString::from(format!("stab-{label}")))
                        .h(px(28.0))
                        .px(px(14.0))
                        .rounded(px(8.0))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(if active {
                            ZeronTheme::text_primary()
                        } else {
                            ZeronTheme::text_secondary()
                        })
                        .when(active, |el| el.bg(ZeronTheme::tab_pill_bg()))
                        .when(!active, |el| el.hover(|el| el.bg(ZeronTheme::hover_bg())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_tab = t;
                            this.mcp_focus = 0;
                            this.design_input_focused = false;
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            row
        };

        div()
            .id("settings-scroll")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(14.0))
            .overflow_y_scroll()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(squircle_layer(
                14.0,
                self.theme_sidebar_bg(),
                Some(ZeronTheme::divider()),
                1.0,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(ZeronTheme::text_primary())
                            .child("Subscriptions & Settings"),
                    )
                    .child(
                        div()
                            .id("refresh-subs-btn")
                            .h(px(28.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .bg(ZeronTheme::tab_pill_bg())
                            .text_size(px(12.0))
                            .text_color(ZeronTheme::text_primary())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                refresh_subscriptions_bg(this.shared.clone(), &this.rt);
                                cx.notify();
                            }))
                            .child("Refresh"),
                    ),
            )
            .child(tab_bar)
            .when(stab == SettingsTab::General, |el| {
                let is_en = self.is_en();
                let lang_card = div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child(self.tr("Dil / Language", "Language / Dil")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child(self.tr(
                                        "IDE arayüz dilini seç",
                                        "Choose the IDE interface language",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("lang-btn-tr")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded(px(8.0))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .bg(if !is_en {
                                        ZeronTheme::active_row_bg()
                                    } else {
                                        ZeronTheme::tab_pill_bg()
                                    })
                                    .border_1()
                                    .border_color(if !is_en {
                                        gpui::rgb(0x888894)
                                    } else {
                                        ZeronTheme::border()
                                    })
                                    .text_color(if !is_en {
                                        ZeronTheme::text_primary()
                                    } else {
                                        ZeronTheme::text_secondary()
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.set_lang("tr");
                                        }
                                        cx.notify();
                                    }))
                                    .child("Türkçe"),
                            )
                            .child(
                                div()
                                    .id("lang-btn-en")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded(px(8.0))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .bg(if is_en {
                                        ZeronTheme::active_row_bg()
                                    } else {
                                        ZeronTheme::tab_pill_bg()
                                    })
                                    .border_1()
                                    .border_color(if is_en {
                                        gpui::rgb(0x888894)
                                    } else {
                                        ZeronTheme::border()
                                    })
                                    .text_color(if is_en {
                                        ZeronTheme::text_primary()
                                    } else {
                                        ZeronTheme::text_secondary()
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.set_lang("en");
                                        }
                                        cx.notify();
                                    }))
                                    .child("English"),
                            ),
                    );
                el.child(lang_card).child(update_card).child(cards)
            })
            .when(stab == SettingsTab::Providers, |el| el.child(provider_panel))
            .when(stab == SettingsTab::Appearance, |el| el.child({
                let (pal, active_acc) = self.active_palette();
                let mut preset_row = div().flex().flex_wrap().gap(px(10.0));
                for p in crate::ui::theme::ThemePalette::presets() {
                    let active = pal.id == p.id;
                    let pid = p.id;
                    preset_row = preset_row.child(
                        div()
                            .id(SharedString::from(format!("theme-pre-{pid}")))
                            .w(px(178.0))
                            .p(px(7.0))
                            .rounded(px(14.0))
                            .cursor_pointer()
                            .bg(gpui::rgb(p.sidebar))
                            .border_1()
                            .border_color(if active {
                                gpui::rgb(p.accent_soft)
                            } else {
                                ZeronTheme::wash(p.accent, 0x33)
                            })
                            .hover(|el| el.border_color(gpui::rgb(p.accent)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.set_theme(pid);
                                }
                                cx.notify();
                            }))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                // Mini dark horizon glow preview (like reference screenshot 7)
                                div()
                                    .w_full()
                                    .h(px(54.0))
                                    .rounded(px(9.0))
                                    .overflow_hidden()
                                    .bg(gpui::linear_gradient(
                                        180.0,
                                        gpui::linear_color_stop(gpui::rgb(p.window), 0.45),
                                        gpui::linear_color_stop(ZeronTheme::wash(p.accent, 0xcc), 0.92),
                                    ))
                                    .border_1()
                                    .border_color(ZeronTheme::wash(p.accent_soft, 0x26)),
                            )
                            .child(
                                div()
                                    .px(px(4.0))
                                    .pb(px(2.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(ZeronTheme::text_primary())
                                            .child(p.label),
                                    )
                                    .when(active, |el| {
                                        el.child(lucide("check", 12.0, gpui::rgb(p.accent_soft)))
                                    }),
                            ),
                    );
                }

                let mut accent_row = div().flex().flex_wrap().gap(px(8.0));
                for (name, hex) in [
                    ("Iris", 0x8b6cf6),
                    ("Blue", 0x3b82f6),
                    ("Aurora", 0x14b8a6),
                    ("Emerald", 0x5dc496),
                    ("Sand", 0xd4a373),
                    ("Coral", 0xd97757),
                    ("Rose", 0xe06c9f),
                    ("Obsidian", 0xd4d4d8),
                ] {
                    let active = active_acc == hex;
                    accent_row = accent_row.child(
                        div()
                            .id(SharedString::from(format!("acc-sw-{name}")))
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(gpui::rgb(hex))
                            .border_2()
                            .border_color(if active {
                                gpui::rgb(0xffffff)
                            } else {
                                gpui::transparent_black().into()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.set_custom_accent(hex);
                                }
                                cx.notify();
                            })),
                    );
                }

                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(ZeronTheme::text_primary())
                            .child("Temalar & Vurgu Rengi"),
                    )
                    .child(preset_row)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child("Özel vurgu:"),
                            )
                            .child(accent_row),
                    )
            })
            .child({
                let transparent = self.is_transparent();
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child("Saydamlık (Buzlu Cam)"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child("Sidebar ve ana panellerde şeffaf masaüstü bulanıklığı"),
                            ),
                    )
                    .child(
                        div()
                            .id("toggle-transparency-btn")
                            .h(px(28.0))
                            .px(px(14.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .bg(if transparent {
                                ZeronTheme::code_bg()
                            } else {
                                ZeronTheme::tab_pill_bg()
                            })
                            .border_1()
                            .border_color(if transparent {
                                ZeronTheme::wash(ZeronTheme::ACCENT, 0x66)
                            } else {
                                ZeronTheme::border()
                            })
                            .text_size(px(11.5))
                            .text_color(if transparent {
                                gpui::rgb(ZeronTheme::ACCENT_SOFT)
                            } else {
                                ZeronTheme::text_secondary()
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                let enabled = if let Ok(mut s) = this.shared.lock() {
                                    s.toggle_transparency()
                                } else {
                                    true
                                };
                                window.set_background_appearance(if enabled {
                                    gpui::WindowBackgroundAppearance::Blurred
                                } else {
                                    gpui::WindowBackgroundAppearance::Opaque
                                });
                                cx.notify();
                            }))
                            .child(if transparent { "Açık" } else { "Kapalı" }),
                    )
            }))
            .when(stab == SettingsTab::Design, |el| el.child({
                let uc = self.ui_custom();
                let (pal, _) = self.active_palette();

                let color_swatches: &[(&str, u32)] = &[
                    ("Obsidian", 0x050506),
                    ("Iris", 0x0a0a0f),
                    ("Midnight", 0x070d18),
                    ("Aurora", 0x071214),
                    ("Graphite", 0x111111),
                    ("Slate", 0x141720),
                    ("Charcoal", 0x18181b),
                    ("Plum", 0x140e1a),
                ];

                let mut win_row = div().flex().flex_wrap().gap(px(8.0));
                for (lbl, hex) in color_swatches {
                    let active = pal.window == *hex;
                    let hex_v = *hex;
                    win_row = win_row.child(
                        div()
                            .id(SharedString::from(format!("ui-win-{lbl}")))
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(gpui::rgb(hex_v))
                            .border_1()
                            .border_color(if active {
                                gpui::rgb(0xffffff)
                            } else {
                                ZeronTheme::border()
                            })
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.custom_window = Some(hex_v);
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(*lbl),
                    );
                }

                let mut sb_row = div().flex().flex_wrap().gap(px(8.0));
                for (lbl, hex) in color_swatches {
                    let active = pal.sidebar == *hex;
                    let hex_v = *hex;
                    sb_row = sb_row.child(
                        div()
                            .id(SharedString::from(format!("ui-sb-{lbl}")))
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(gpui::rgb(hex_v))
                            .border_1()
                            .border_color(if active {
                                gpui::rgb(0xffffff)
                            } else {
                                ZeronTheme::border()
                            })
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.custom_sidebar = Some(hex_v);
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(*lbl),
                    );
                }

                let mut pane_row = div().flex().flex_wrap().gap(px(8.0));
                for (lbl, hex) in color_swatches {
                    let active = pal.pane == *hex;
                    let hex_v = *hex;
                    pane_row = pane_row.child(
                        div()
                            .id(SharedString::from(format!("ui-pane-{lbl}")))
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(gpui::rgb(hex_v))
                            .border_1()
                            .border_color(if active {
                                gpui::rgb(0xffffff)
                            } else {
                                ZeronTheme::border()
                            })
                            .text_size(px(11.0))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.custom_pane = Some(hex_v);
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(*lbl),
                    );
                }

                let mut rad_row = div().flex().gap(px(8.0));
                for (lbl, val) in [("Keskin (8px)", 8.0f32), ("Standart (14px)", 14.0), ("Yumuşak (20px)", 20.0)] {
                    let active = (uc.panel_radius - val).abs() < 0.5;
                    rad_row = rad_row.child(
                        div()
                            .id(SharedString::from(format!("ui-rad-{lbl}")))
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(if active { ZeronTheme::active_row_bg() } else { ZeronTheme::tab_pill_bg() })
                            .border_1()
                            .border_color(if active { gpui::rgb(0x888894) } else { ZeronTheme::border() })
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.panel_radius = val;
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(lbl),
                    );
                }

                let mut font_row = div().flex().gap(px(8.0));
                for (lbl, val) in [("Küçük (12.5px)", 12.5f32), ("Normal (13.5px)", 13.5), ("Büyük (15px)", 15.0)] {
                    let active = (uc.font_size - val).abs() < 0.2;
                    font_row = font_row.child(
                        div()
                            .id(SharedString::from(format!("ui-font-{lbl}")))
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(if active { ZeronTheme::active_row_bg() } else { ZeronTheme::tab_pill_bg() })
                            .border_1()
                            .border_color(if active { gpui::rgb(0x888894) } else { ZeronTheme::border() })
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.font_size = val;
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(lbl),
                    );
                }

                let mut side_row = div().flex().gap(px(8.0));
                for (lbl, val) in [("Dar (224px)", 224.0f32), ("Standart (256px)", 256.0), ("Geniş (296px)", 296.0)] {
                    let active = (uc.sidebar_width - val).abs() < 1.0;
                    side_row = side_row.child(
                        div()
                            .id(SharedString::from(format!("ui-side-{lbl}")))
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(if active { ZeronTheme::active_row_bg() } else { ZeronTheme::tab_pill_bg() })
                            .border_1()
                            .border_color(if active { gpui::rgb(0x888894) } else { ZeronTheme::border() })
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.sidebar_width = val;
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(lbl),
                    );
                }

                let mut glass_row = div().flex().gap(px(8.0));
                for (lbl, val) in [("Şeffaf", 0x55u8), ("Dengeli", 0x82u8), ("Koyu", 0xb8u8), ("Opak", 0xf2u8)] {
                    let active = uc.glass_alpha == val;
                    glass_row = glass_row.child(
                        div()
                            .id(SharedString::from(format!("ui-glass-{lbl}")))
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(if active { ZeronTheme::active_row_bg() } else { ZeronTheme::tab_pill_bg() })
                            .border_1()
                            .border_color(if active { gpui::rgb(0x888894) } else { ZeronTheme::border() })
                            .text_size(px(11.5))
                            .text_color(ZeronTheme::text_primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut s) = this.shared.lock() {
                                    s.ui_custom.glass_alpha = val;
                                    s.save_ui_custom();
                                }
                                cx.notify();
                            }))
                            .child(lbl),
                    );
                }

                div()
                    .p(px(16.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(ZeronTheme::text_primary())
                                            .child("Arayüz & Özel Tema Editörü"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(ZeronTheme::text_muted())
                                            .child("Pencere, panel renkleri, köşe yuvarlaklığı, yazı boyutu ve cam yoğunluğunu canlı düzenle."),
                                    ),
                            )
                            .child(
                                div()
                                    .id("ui-custom-reset")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded(px(8.0))
                                    .bg(ZeronTheme::tab_pill_bg())
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_secondary())
                                    .cursor_pointer()
                                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut s) = this.shared.lock() {
                                            s.reset_ui_custom();
                                        }
                                        cx.notify();
                                    }))
                                    .child("Varsayılana Sıfırla"),
                            ),
                    )
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Pencere Arka Planı")).child(win_row))
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Sol Panel (Sidebar) Rengi")).child(sb_row))
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Ana Panel Rengi")).child(pane_row))
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Köşe Yuvarlaklığı")).child(rad_row))
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Yazı Boyutu")).child(font_row))
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Sol Panel Genişliği")).child(side_row))
                    .child(div().flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.5)).text_color(ZeronTheme::text_secondary()).child("Cam Saydamlık Yoğunluğu")).child(glass_row))
            }))
            .when(stab == SettingsTab::Mcp, |el| el.child({
                let mcps = self.shared.lock().unwrap().mcp_servers.clone();
                let mut mcp_list = div().flex().flex_col().gap(px(6.0));
                for m in &mcps {
                    let mid = m.id.clone();
                    let mname = m.name.clone();
                    let mname_auth = mname.clone();
                    mcp_list = mcp_list.child(
                        div()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(ZeronTheme::composer_inner())
                            .border_1()
                            .border_color(ZeronTheme::border())
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(ZeronTheme::text_primary())
                                                    .child(m.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(ZeronTheme::text_muted())
                                                    .truncate()
                                                    .child(m.target.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                            .truncate()
                                            .child(m.last_status.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("mcp-auth-{mid}")))
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .rounded(px(6.0))
                                            .bg(ZeronTheme::code_bg())
                                            .border_1()
                                            .border_color(ZeronTheme::wash(ZeronTheme::ACCENT, 0x44))
                                            .text_size(px(10.5))
                                            .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let auth_cmd = format!(
                                                    "codex mcp login {name} & echo. & echo Claude icin /mcp yazip yetkilendir & claude",
                                                    name = mname_auth
                                                );
                                                let res = crate::subscriptions::launch_terminal_command(
                                                    "MCP Yetkilendirme",
                                                    &auth_cmd,
                                                );
                                                if let Ok(mut s) = this.shared.lock() {
                                                    s.status_toast = match res {
                                                        Ok(()) => format!("Terminalde `{mname_auth}` yetkilendirmesi açıldı."),
                                                        Err(e) => e,
                                                    };
                                                }
                                                cx.notify();
                                            }))
                                            .child("Yetkilendir"),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("mcp-del-{mid}")))
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .rounded(px(6.0))
                                            .bg(ZeronTheme::wash(ZeronTheme::DANGER, 0x22))
                                            .text_size(px(10.5))
                                            .text_color(gpui::rgb(ZeronTheme::DANGER))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let name_rm = mname.clone();
                                                if let Ok(mut s) = this.shared.lock() {
                                                    s.mcp_servers.retain(|x| x.id != mid);
                                                    crate::mcp::save_mcps(&s.mcp_servers);
                                                    s.status_toast = format!("MCP silindi: {name_rm}");
                                                }
                                                this.rt.spawn_blocking(move || {
                                                    crate::mcp::remove_mcp_from_clis(&name_rm);
                                                });
                                                cx.notify();
                                            }))
                                            .child("Sil"),
                                    ),
                            ),
                    );
                }

                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(ZeronTheme::diff_card_bg())
                    .border_1()
                    .border_color(ZeronTheme::divider())
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child("MCP Sunucuları"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child("Eklediğin MCP sunucuları Codex CLI ve Claude Code'a otomatik kaydedilir."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("mcp-name-box")
                                    .w(px(150.0))
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .bg(ZeronTheme::composer_inner())
                                    .border_1()
                                    .border_color(if self.mcp_focus == 1 {
                                        gpui::rgb(0x3a3a42)
                                    } else {
                                        ZeronTheme::border()
                                    })
                                    .cursor_text()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.mcp_focus = 1;
                                        this.design_input_focused = false;
                                        this.composer_focused = false;
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    }))
                                    .flex()
                                    .items_center()
                                    .gap(px(1.0))
                                    .when(!self.mcp_name_input.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(ZeronTheme::text_primary())
                                                .child(self.mcp_name_input.clone()),
                                        )
                                        .when(self.mcp_focus == 1, |el| {
                                            el.child(self.render_caret())
                                        })
                                    })
                                    .when(self.mcp_name_input.is_empty(), |el| {
                                        el.when(self.mcp_focus == 1, |el| {
                                            el.child(self.render_caret())
                                        })
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(ZeronTheme::placeholder())
                                                .child("Ad (ör. getdesign)"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .id("mcp-target-box")
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .bg(ZeronTheme::composer_inner())
                                    .border_1()
                                    .border_color(if self.mcp_focus == 2 {
                                        gpui::rgb(0x3a3a42)
                                    } else {
                                        ZeronTheme::border()
                                    })
                                    .cursor_text()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.mcp_focus = 2;
                                        this.design_input_focused = false;
                                        this.composer_focused = false;
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    }))
                                    .flex()
                                    .items_center()
                                    .gap(px(1.0))
                                    .when(!self.mcp_target_input.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .truncate()
                                                .text_size(px(11.5))
                                                .text_color(ZeronTheme::text_primary())
                                                .child(self.mcp_target_input.clone()),
                                        )
                                        .when(self.mcp_focus == 2, |el| {
                                            el.child(self.render_caret())
                                        })
                                    })
                                    .when(self.mcp_target_input.is_empty(), |el| {
                                        el.when(self.mcp_focus == 2, |el| {
                                            el.child(self.render_caret())
                                        })
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(11.5))
                                                .text_color(ZeronTheme::placeholder())
                                                .child("URL veya komut (ör. https://getdesign.md/api/mcp)"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .id("mcp-add-btn")
                                    .h(px(32.0))
                                    .px(px(12.0))
                                    .rounded(px(8.0))
                                    .bg(ZeronTheme::code_bg())
                                    .border_1()
                                    .border_color(ZeronTheme::wash(ZeronTheme::ACCENT, 0x55))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(11.5))
                                    .text_color(gpui::rgb(ZeronTheme::ACCENT_SOFT))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_mcp_server(cx);
                                    }))
                                    .child(lucide("plus", 12.0, gpui::rgb(ZeronTheme::ACCENT_SOFT)))
                                    .child("Ekle"),
                            ),
                    )
                    .when(!mcps.is_empty(), |el| el.child(mcp_list))
            }))
    }

    fn filtered_commands(&self) -> Vec<(String, String, String)> {
        let mut all: Vec<(String, String, String)> = vec![
            ("new_chat".into(), "Yeni Sohbet".into(), "CTRL+N".into()),
            ("tab_chat".into(), "Sohbet (Chat)".into(), "Görünüm".into()),
            ("tab_git".into(), "Git & Pull Requests".into(), "Görünüm".into()),
            ("tab_workflow".into(), "Otomasyon (Workflow)".into(), "Görünüm".into()),
            ("tab_council".into(), "Konsey".into(), "Görünüm".into()),
            ("tab_settings".into(), "Ayarlar".into(), "Görünüm".into()),
            ("toggle_sidebar".into(), "Sol Paneli Aç / Kapat".into(), "CTRL+B".into()),
            ("pick_ws".into(), "Klasör Seç (Workspace)".into(), "Eylem".into()),
            ("pick_att".into(), "Fotoğraf / Dosya Ekle".into(), "Eylem".into()),
            ("toggle_blur".into(), "Saydamlığı Aç / Kapat".into(), "Görünüm".into()),
            ("refresh_git".into(), "Git Durumunu Yenile".into(), "Git".into()),
            ("stop_run".into(), "Çalışmayı Durdur".into(), "Eylem".into()),
            ("pm_full".into(), "İzin: Full Access".into(), "Yetki".into()),
            ("pm_ws".into(), "İzin: Workspace Write".into(), "Yetki".into()),
            ("pm_quest".into(), "İzin: Quest (Read-only)".into(), "Yetki".into()),
            ("theme_iris".into(), "Tema: Iris".into(), "Tema".into()),
            ("theme_midnight".into(), "Tema: Midnight Blue".into(), "Tema".into()),
            ("theme_aurora".into(), "Tema: Aurora".into(), "Tema".into()),
            ("theme_graphite".into(), "Tema: Graphite".into(), "Tema".into()),
            ("theme_obsidian".into(), "Tema: Obsidian".into(), "Tema".into()),
            ("lang_tr".into(), "Dil: Türkçe".into(), "Dil".into()),
            ("lang_en".into(), "Language: English".into(), "Language".into()),
        ];

        if let Ok(s) = self.shared.lock() {
            for sess in s.sessions.iter().take(8) {
                all.push((
                    format!("sess:{}", sess.id),
                    sess.title.clone(),
                    "Sohbet".into(),
                ));
            }
        }

        let q = self.cmd_query.trim().to_lowercase();
        if q.is_empty() {
            return all;
        }
        all.into_iter()
            .filter(|(_, label, cat)| {
                label.to_lowercase().contains(&q) || cat.to_lowercase().contains(&q)
            })
            .collect()
    }

    fn execute_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sid) = id.strip_prefix("sess:") {
            if let Ok(mut s) = self.shared.lock() {
                s.load_session(sid);
            }
            self.pending_scroll_bottom.set(true);
            self.tab = ActiveTab::Chat;
            return;
        }
        match id {
            "new_chat" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.new_chat();
                }
                self.tab = ActiveTab::Chat;
            }
            "tab_chat" => self.tab = ActiveTab::Chat,
            "tab_git" => {
                self.tab = ActiveTab::Git;
                refresh_git_bg(self.shared.clone(), &self.rt);
            }
            "tab_workflow" => self.tab = ActiveTab::Workflow,
            "tab_council" => self.tab = ActiveTab::Council,
            "tab_settings" => self.tab = ActiveTab::Settings,
            "toggle_sidebar" => self.show_sidebar = !self.show_sidebar,
            "pick_ws" => self.pick_workspace(cx),
            "pick_att" => self.pick_attachments(cx),
            "toggle_blur" => {
                let enabled = self.shared.lock().unwrap().toggle_transparency();
                window.set_background_appearance(if enabled {
                    gpui::WindowBackgroundAppearance::Blurred
                } else {
                    gpui::WindowBackgroundAppearance::Opaque
                });
            }
            "refresh_git" => refresh_git_bg(self.shared.clone(), &self.rt),
            "stop_run" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.stop_run();
                }
            }
            "pm_full" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.permission_mode = PermissionMode::FullAccess;
                }
            }
            "pm_ws" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.permission_mode = PermissionMode::WorkspaceWrite;
                }
            }
            "pm_quest" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.permission_mode = PermissionMode::Quest;
                }
            }
            "theme_iris" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_theme("iris");
                }
            }
            "theme_midnight" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_theme("midnight-blue");
                }
            }
            "theme_aurora" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_theme("aurora");
                }
            }
            "theme_graphite" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_theme("graphite");
                }
            }
            "theme_obsidian" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_theme("obsidian");
                }
            }
            "lang_tr" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_lang("tr");
                }
            }
            "lang_en" => {
                if let Ok(mut s) = self.shared.lock() {
                    s.set_lang("en");
                }
            }
            _ => {}
        }
    }

    fn render_command_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.filtered_commands();
        let selected = self.cmd_selected.min(items.len().saturating_sub(1));
        let (pal, _) = self.active_palette();

        let mut list = div()
            .id("cmd-palette-list")
            .w_full()
            .max_h(px(340.0))
            .overflow_y_scroll()
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(2.0));

        if items.is_empty() {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(18.0))
                    .text_size(px(12.5))
                    .text_color(ZeronTheme::text_muted())
                    .child("Sonuç bulunamadı."),
            );
        } else {
            for (idx, (id, label, cat)) in items.into_iter().enumerate() {
                let is_sel = idx == selected;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("cmd-item-{idx}")))
                        .px(px(11.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .bg(if is_sel {
                            ZeronTheme::active_row_bg()
                        } else {
                            gpui::transparent_black().into()
                        })
                        .hover(|el| el.bg(ZeronTheme::hover_bg()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.execute_command(&id, window, cx);
                            this.show_cmd_palette = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(if is_sel {
                                    ZeronTheme::text_primary()
                                } else {
                                    ZeronTheme::text_secondary()
                                })
                                .child(label),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .bg(ZeronTheme::wash(pal.pane, 0xaa))
                                .text_size(px(10.0))
                                .text_color(ZeronTheme::text_muted())
                                .child(cat),
                        ),
                );
            }
        }

        div()
            .id("cmd-palette-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000077))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(84.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_cmd_palette = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("cmd-palette-card")
                    .relative()
                    .w(px(540.0))
                    .max_w_full()
                    .mx(px(16.0))
                    .rounded(px(16.0))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(squircle_layer(
                        16.0,
                        ZeronTheme::wash(pal.pane, 0xf2),
                        Some(ZeronTheme::border()),
                        1.0,
                    ))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    .child(
                        div()
                            .px(px(14.0))
                            .py(px(12.0))
                            .border_b_1()
                            .border_color(ZeronTheme::border())
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(lucide("search", 14.0, ZeronTheme::text_muted()))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap(px(1.0))
                                    .when(self.cmd_query.is_empty(), |el| {
                                        el.child(self.render_caret()).child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(ZeronTheme::placeholder())
                                                .child("Command Center — komut veya sohbet ara…"),
                                        )
                                    })
                                    .when(!self.cmd_query.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(ZeronTheme::text_primary())
                                                .child(self.cmd_query.clone()),
                                        )
                                        .child(self.render_caret())
                                    }),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(ZeronTheme::hover_bg())
                                    .text_size(px(10.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .child("ESC"),
                            ),
                    )
                    .child(list),
            )
    }
    fn submit_new_repo_modal(&mut self, cx: &mut Context<Self>) {
        let name = self.new_repo_name.trim().to_string();
        let private = self.new_repo_private;
        let dir_opt = self.shared.lock().unwrap().new_repo_dir.clone();
        if name.is_empty() {
            if let Ok(mut s) = self.shared.lock() {
                s.status_toast = "Repo adı boş olamaz.".to_string();
            }
            cx.notify();
            return;
        }
        let Some(dir) = dir_opt else {
            if let Ok(mut s) = self.shared.lock() {
                s.status_toast = "Önce yereldeki proje klasörünü seç.".to_string();
            }
            cx.notify();
            return;
        };
        let shared = self.shared.clone();
        let rt = self.rt.clone();
        self.show_new_repo_modal = false;
        if let Ok(mut s) = shared.lock() {
            s.status_toast = format!("Oluşturuluyor: {name}…");
        }
        let rt_inner = rt.clone();
        rt.spawn_blocking(move || {
            let msg = match crate::git::create_github_repo(&dir, &name, private) {
                Ok(out) if !out.is_empty() => format!("Repo oluşturuldu: {out}"),
                Ok(_) => format!("Repo oluşturuldu: {name}"),
                Err(e) => e,
            };
            if let Ok(mut s) = shared.lock() {
                s.workspace_root = Some(dir);
                s.status_toast = msg;
            }
            refresh_git_bg(shared, &rt_inner);
        });
        cx.notify();
    }

    fn render_new_repo_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (pal, _) = self.active_palette();
        let selected_dir = self
            .shared
            .lock()
            .unwrap()
            .new_repo_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Klasör seçilmedi".to_string());
        let is_private = self.new_repo_private;

        div()
            .id("new-repo-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000077))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(110.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_new_repo_modal = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("new-repo-card")
                    .relative()
                    .w(px(460.0))
                    .max_w_full()
                    .mx(px(16.0))
                    .p(px(18.0))
                    .rounded(px(16.0))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(squircle_layer(
                        16.0,
                        ZeronTheme::wash(pal.pane, 0xf6),
                        Some(ZeronTheme::border()),
                        1.0,
                    ))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .text_color(ZeronTheme::text_primary())
                                    .child("Yeni GitHub Reposu Oluştur"),
                            )
                            .child(
                                div()
                                    .id("new-repo-close")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(6.0))
                                    .text_size(px(11.0))
                                    .text_color(ZeronTheme::text_muted())
                                    .cursor_pointer()
                                    .hover(|el| el.bg(ZeronTheme::hover_bg()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_new_repo_modal = false;
                                        cx.notify();
                                    }))
                                    .child("ESC"),
                            ),
                    )
                    // Repo name input
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(ZeronTheme::text_secondary())
                                    .child("Repo adı"),
                            )
                            .child(
                                div()
                                    .h(px(36.0))
                                    .px(px(12.0))
                                    .rounded(px(10.0))
                                    .bg(ZeronTheme::wash(ZeronTheme::COMPOSER_INNER, 0xee))
                                    .border_1()
                                    .border_color(gpui::rgb(0x3a3a42))
                                    .flex()
                                    .items_center()
                                    .gap(px(1.0))
                                    .when(self.new_repo_name.is_empty(), |el| {
                                        el.child(self.render_caret()).child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(ZeronTheme::placeholder())
                                                .child("ornek-proje"),
                                        )
                                    })
                                    .when(!self.new_repo_name.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(ZeronTheme::text_primary())
                                                .child(self.new_repo_name.clone()),
                                        )
                                        .child(self.render_caret())
                                    }),
                            ),
                    )
                    // Local folder picker
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(ZeronTheme::text_secondary())
                                    .child("Yerel proje klasörü"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(34.0))
                                            .px(px(10.0))
                                            .rounded(px(9.0))
                                            .bg(ZeronTheme::code_bg())
                                            .border_1()
                                            .border_color(ZeronTheme::border())
                                            .flex()
                                            .items_center()
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(11.5))
                                                    .text_color(ZeronTheme::text_secondary())
                                                    .child(selected_dir),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("new-repo-pick-dir")
                                            .h(px(34.0))
                                            .px(px(12.0))
                                            .rounded(px(9.0))
                                            .bg(ZeronTheme::tab_pill_bg())
                                            .border_1()
                                            .border_color(ZeronTheme::border())
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .text_size(px(11.5))
                                            .text_color(ZeronTheme::text_primary())
                                            .cursor_pointer()
                                            .hover(|el| el.bg(ZeronTheme::hover_bg()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                let shared = this.shared.clone();
                                                std::thread::spawn(move || {
                                                    if let Some(dir) = rfd::FileDialog::new()
                                                        .set_title("Yerel Proje Klasörünü Seç")
                                                        .pick_folder()
                                                    {
                                                        if let Ok(mut s) = shared.lock() {
                                                            s.new_repo_dir = Some(dir);
                                                        }
                                                    }
                                                });
                                                cx.notify();
                                            }))
                                            .child(lucide("folder", 12.0, ZeronTheme::text_primary()))
                                            .child("Seç"),
                                    ),
                            ),
                    )
                    // Visibility toggle + Actions
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .id("new-repo-priv")
                                            .h(px(28.0))
                                            .px(px(10.0))
                                            .rounded(px(8.0))
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .cursor_pointer()
                                            .bg(if is_private {
                                                ZeronTheme::active_row_bg()
                                            } else {
                                                gpui::transparent_black().into()
                                            })
                                            .border_1()
                                            .border_color(if is_private {
                                                gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                            } else {
                                                ZeronTheme::border()
                                            })
                                            .text_color(if is_private {
                                                ZeronTheme::text_primary()
                                            } else {
                                                ZeronTheme::text_muted()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.new_repo_private = true;
                                                cx.notify();
                                            }))
                                            .child("Private"),
                                    )
                                    .child(
                                        div()
                                            .id("new-repo-pub")
                                            .h(px(28.0))
                                            .px(px(10.0))
                                            .rounded(px(8.0))
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .cursor_pointer()
                                            .bg(if !is_private {
                                                ZeronTheme::active_row_bg()
                                            } else {
                                                gpui::transparent_black().into()
                                            })
                                            .border_1()
                                            .border_color(if !is_private {
                                                gpui::rgb(ZeronTheme::ACCENT_SOFT)
                                            } else {
                                                ZeronTheme::border()
                                            })
                                            .text_color(if !is_private {
                                                ZeronTheme::text_primary()
                                            } else {
                                                ZeronTheme::text_muted()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.new_repo_private = false;
                                                cx.notify();
                                            }))
                                            .child("Public"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("new-repo-cancel")
                                            .h(px(30.0))
                                            .px(px(12.0))
                                            .rounded(px(8.0))
                                            .bg(ZeronTheme::tab_pill_bg())
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .text_color(ZeronTheme::text_secondary())
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.show_new_repo_modal = false;
                                                cx.notify();
                                            }))
                                            .child("İptal"),
                                    )
                                    .child(
                                        div()
                                            .id("new-repo-submit")
                                            .h(px(30.0))
                                            .px(px(14.0))
                                            .rounded(px(8.0))
                                            .bg(gpui::rgb(ZeronTheme::CTA_BG))
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .text_color(gpui::rgb(ZeronTheme::CTA_INK))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.submit_new_repo_modal(cx);
                                            }))
                                            .child("Oluştur"),
                                    ),
                            ),
                    ),
            )
    }
}

impl Render for SynapseApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.tab {
            ActiveTab::Chat => self.render_chat_view(cx).into_any_element(),
            ActiveTab::Git => self.render_git_view(cx).into_any_element(),
            ActiveTab::Workflow => self.render_workflow_view(cx).into_any_element(),
            ActiveTab::Council => self.render_council_view(cx).into_any_element(),
            ActiveTab::Settings => self.render_settings_view(cx).into_any_element(),
        };

        let (pal, _active_acc) = self.active_palette();
        let transparent = self.is_transparent();
        let root_bg = if transparent {
            ZeronTheme::wash(pal.window, 0x98)
        } else {
            gpui::rgb(pal.window)
        };
        div()
            .font_family(crate::ui::fonts::UI_FONT)
            .key_context("SynapseRoot")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                if let Some((id, sx_m, sy_m, ox, oy, scale_x, scale_y)) = this.wf_drag.clone() {
                    let mx: f32 = ev.position.x.into();
                    let my: f32 = ev.position.y.into();
                    let dx = (mx - sx_m) / scale_x.max(0.2);
                    let dy = (my - sy_m) / scale_y.max(0.2);
                    if let Ok(mut s) = this.shared.lock() {
                        if let Some(node) = s.workflow.nodes.iter_mut().find(|n| n.id == id) {
                            node.x = (ox + dx).max(10.0);
                            node.y = (oy + dy).max(10.0);
                        }
                    }
                    cx.notify();
                } else if let Some((sx_m, sy_m, opx, opy)) = this.wf_pan_drag {
                    let mx: f32 = ev.position.x.into();
                    let my: f32 = ev.position.y.into();
                    this.wf_pan = (opx + (mx - sx_m), opy + (my - sy_m));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.wf_drag.take().is_some() {
                        if let Ok(mut s) = this.shared.lock() {
                            s.save_workflow();
                        }
                        cx.notify();
                    }
                    if this.wf_pan_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .relative()
            .p(px(6.0))
            .pt(px(2.0))
            .bg(root_bg)
            .text_color(ZeronTheme::text_primary())
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(self.render_topbar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .gap(px(6.0))
                    .when(self.show_sidebar, |el| el.child(self.render_sidebar(cx)))
                    .child(content)
                    .when(self.show_changes && self.tab == ActiveTab::Chat, |el| {
                        el.child(self.render_changes_pane(cx))
                    }),
            )
            .when(self.show_cmd_palette, |el| {
                el.child(self.render_command_palette(cx))
            })
            .when(self.show_new_repo_modal, |el| {
                el.child(self.render_new_repo_modal(cx))
            })
    }
}
