use super::*;
use agent::Action;

#[derive(Default)]
pub(super) struct Assistant {
    pub expanded: bool,
    reveal_latest: bool,
    pub ids: Vec<u64>,
    pub targets: Vec<u64>,
    pub drafts: BTreeMap<Vec<u64>, String>,
    pub chat: Value,
    pub key: String,
    config: model::Settings,
    has_key: bool,
    clear: bool,
    testing: bool,
    tab: usize,
    prompt: String,
    default_prompt: String,
}
impl Desktop {
    pub(super) fn ai_event(&mut self, v: &Value) {
        let p = self.prefs;
        let ai = &mut self.ai;
        let ids = ai.ids.clone();
        match val(&v["type"]) {
            "settings" => {
                ai.config = serde_json::from_value(v["config"].clone()).unwrap_or_default();
                ai.has_key = v["hasKey"] == true;
                ai.default_prompt = val(&v["defaultPrompt"]).into();
                ai.prompt = val(&v["prompt"]).into();
                ai.clear = false;
                if v["saved"] == true {
                    if ai.testing {
                        self.ask(Action::Test)
                    } else {
                        self.note(p.label("模型设置已保存", "Model saved"))
                    }
                }
            }
            "promptSaved" => {
                ai.prompt = val(&v["prompt"]).into();
                self.note(p.label("操作规范已保存", "Instructions saved"))
            }
            "tested" => {
                ai.testing = false;
                self.note(
                    v["error"]
                        .as_str()
                        .unwrap_or(p.label("模型测试成功", "Model responded")),
                )
            }
            "noteSaved" => {
                self.ask(Action::Read { ids });
            }
            "chat" if v["ids"] == serde_json::json!(ids) => {
                ai.reveal_latest = ai.chat["turns"] != v["turns"] || ai.chat["job"] != v["job"];
                ai.chat = v.clone();
            }
            "chatChanged" => {
                let changed: Vec<u64> =
                    serde_json::from_value(v["ids"].clone()).unwrap_or_default();
                if v["started"] == true {
                    ai.drafts.remove(&changed);
                }
                if let Some(question) = v["retry"].as_str() {
                    let draft = ai.drafts.entry(changed.clone()).or_default();
                    if draft.is_empty() {
                        *draft = question.into()
                    }
                }
                if changed == ids {
                    self.ask(Action::Read { ids })
                }
                if let Some(msg) = v["error"].as_str().or(v["warning"].as_str()) {
                    self.note(msg)
                }
            }
            "aiError" => {
                ai.testing = false;
                self.note(val(&v["message"]))
            }
            _ => (),
        }
    }
    pub(super) fn settings(&mut self, ui: &mut Ui) -> bool {
        let p = self.prefs;
        let mut close = false;
        ui.horizontal(|ui| {
            for (i, label) in [
                p.label("界面", "Appearance"),
                p.label("模型设置", "AI model"),
                p.label("服务器操作规范", "System prompt"),
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.ai.tab, i, *label);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("×").clicked()
            });
        });
        ui.separator();
        let ai = &mut self.ai;
        match ai.tab {
            0 => {
                use crate::preferences::Language;
                ui.horizontal(|ui| {
                    ui.label("Language");
                    ui.radio_value(&mut self.prefs.language, Language::Chinese, "简体中文");
                    ui.radio_value(&mut self.prefs.language, Language::English, "English");
                });
                ui.add(
                    Slider::new(&mut self.prefs.font_size, 11..=17)
                        .text(p.label("界面字号", "Interface font size")),
                );
                ui.add(
                    Slider::new(&mut self.prefs.terminal_size, 10..=26)
                        .text(p.label("终端字号", "Terminal font size")),
                );
                ui.label(
                    RichText::new("user@stackpier:~$")
                        .monospace()
                        .size(self.prefs.terminal_size as _),
                );
                if ui.add(primary(p.label("保存", "Save"))).clicked() {
                    self.send(
                        0,
                        Request::SavePreferences {
                            preferences: self.prefs,
                        },
                    );
                    self.ask(Action::Settings);
                    close = true;
                }
            }
            1 => {
                ui.label("OpenAI Chat Completions API");
                ui.add(
                    TextEdit::singleline(&mut ai.config.endpoint)
                        .hint_text("https://…/v1")
                        .desired_width(f32::INFINITY),
                );
                ui.label(p.label("模型名称", "Model ID"));
                ui.add(TextEdit::singleline(&mut ai.config.model).desired_width(f32::INFINITY));
                ui.label("API Key");
                ui.add(
                    TextEdit::singleline(&mut ai.key)
                        .password(true)
                        .desired_width(f32::INFINITY)
                        .hint_text(if ai.has_key {
                            p.label("已配置 · 留空保留", "Configured · leave blank to keep")
                        } else {
                            ""
                        }),
                );
                ui.checkbox(
                    &mut ai.config.remember,
                    p.label("保存到系统凭据库", "Remember key in system vault"),
                );
                if ai.has_key
                    && ui
                        .checkbox(
                            &mut ai.clear,
                            p.label("清除已保存的密钥", "Clear stored key"),
                        )
                        .changed()
                    && ai.clear
                {
                    ai.config.remember = false
                }
                ui.checkbox(
                    &mut ai.config.persist,
                    p.label("在本机保存对话记录", "Save conversations locally"),
                );
                ui.label(small(p.label("模型会收到所选主机的地址、登录名、监控摘要、备注和相关对话。","The model receives selected hosts’ addresses, users, metrics, notes and related chat history.")));
                let (save, test) = ui
                    .horizontal(|ui| {
                        (
                            ui.add_enabled(!ai.testing, primary(p.label("保存", "Save")))
                                .clicked(),
                            ui.add_enabled(
                                !ai.testing,
                                Button::new(p.label("保存并测试", "Save & test")),
                            )
                            .clicked(),
                        )
                    })
                    .inner;
                if save || test {
                    ai.testing = test;
                    let action = Action::Save {
                        config: ai.config.clone(),
                        key: std::mem::take(&mut ai.key),
                        clear: ai.clear,
                    };
                    self.ask(action)
                }
            }
            _ => {
                ui.label(small(p.label(
                    "适用于所有服务器。检查范围与确认步骤由程序控制。",
                    "Global instructions. The application enforces check permissions and approval.",
                )));
                ScrollArea::vertical().max_height(365.).show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut ai.prompt)
                            .desired_rows(14)
                            .desired_width(f32::INFINITY),
                    );
                });
                let mut save = false;
                ui.horizontal(|ui| {
                    if ui.button(p.label("恢复默认", "Restore default")).clicked() {
                        ai.prompt = ai.default_prompt.clone();
                    }
                    save = ui
                        .add(primary(p.label("保存规范", "Save instructions")))
                        .clicked();
                });
                if save {
                    let prompt = ai.prompt.clone();
                    self.ask(Action::SavePrompt { prompt });
                }
            }
        }
        close
    }
    pub(super) fn chat(&mut self, ui: &mut Ui) {
        ui.set_min_height(ui.available_height());
        let p = self.prefs;
        let ids = self.ai.ids.clone();
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(p.label("运维助手", "Assistant"))
                    .family(markdown::bold())
                    .size(15.),
            );
            let names = ids
                .iter()
                .filter_map(|id| self.panes.get(id).map(|pane| pane.profile.title()))
                .collect::<Vec<_>>()
                .join(", ");
            if ui
                .button(format!(
                    "{} ↓",
                    if ids.len() == 1 {
                        names.chars().take(15).collect()
                    } else {
                        format!("{} {}", ids.len(), p.label("台服务器", "hosts"))
                    }
                ))
                .on_hover_text(names)
                .clicked()
            {
                self.ai.targets = ids.clone();
                self.modal = Some(Dialog::Targets)
            }
            ui.menu_button("⋯", |ui| {
                if ui.button(p.label("模型设置", "AI model")).clicked() {
                    self.ai.tab = 1;
                    self.ask(Action::Settings);
                    self.modal = Some(Dialog::Settings);
                    ui.close_menu();
                }
                if let Some(notes) = self.ai.chat["notes"].as_array() {
                    for note in notes {
                        if ui
                            .button(format!(
                                "{} · {}",
                                p.label("备注", "Note"),
                                val(&note["name"])
                            ))
                            .clicked()
                        {
                            self.modal = Some(Dialog::Note(
                                note["id"].as_u64().unwrap_or(0),
                                val(&note["text"]).into(),
                            ));
                            ui.close_menu();
                        }
                    }
                }
                if ui
                    .button(p.label("清空对话", "Clear conversation"))
                    .clicked()
                {
                    self.modal = Some(Dialog::Clear(ids.clone()));
                    ui.close_menu()
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = if self.ai.expanded {
                    p.label("恢复分栏", "Split view")
                } else {
                    p.label("展开", "Expand")
                };
                if ui.button(name).clicked() {
                    self.ai.expanded = !self.ai.expanded;
                }
                ui.add(Label::new(small(&self.ai.config.model)).truncate());
            });
        });
        let reveal = std::mem::take(&mut self.ai.reveal_latest);
        let job = &self.ai.chat["job"];
        let run = job["run"].as_u64();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            ui.cursor().top() - 3.,
            (1., LINE),
        );
        let height = (ui.available_height() - 68.).max(40.);
        ScrollArea::vertical()
            .id_salt(("chat", &ids))
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false])
            .drag_to_scroll(false)
            .show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 11.).max(120.));
                ui.add_space(5.);
                if let Some(turns) = self.ai.chat["turns"].as_array() {
                    if turns.is_empty() && run.is_none() {
                        ui.add_space(5.);
                        ui.label(p.label(
                            "可以询问当前主机的负载、内存和磁盘情况。",
                            "Ask about CPU, memory or disk usage on the selected hosts.",
                        ));
                        ui.label(small(p.label(
                            "仅发送所选主机的上下文。终端内容需手动引用。",
                            "Only selected contexts are shared. Quote terminal text manually.",
                        )));
                    }
                    for (i, turn) in turns.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            if reveal && run.is_none() && i + 1 == turns.len() {
                                ui.scroll_to_cursor_animation(
                                    Some(Align::TOP),
                                    style::ScrollAnimation::none(),
                                );
                            }
                            question(ui, val(&turn["question"]), p);
                            let answer = val(&turn["answer"]);
                            reply(ui, p, Some(answer), |ui| markdown::show(ui, answer, p));
                            ui.add_space(6.);
                        });
                    }
                }
                if let Some(run) = run {
                    if reveal {
                        ui.scroll_to_cursor_animation(
                            Some(Align::TOP),
                            style::ScrollAnimation::none(),
                        );
                    }
                    question(ui, val(&job["question"]), p);
                    reply(ui, p, None, |ui| {
                        let review = &job["review"];
                        if let Some(checks) = review["checks"].as_array() {
                            markdown::show(ui, val(&review["answer"]), p);
                            for c in checks {
                                ui.strong(val(&c["host"]));
                                ui.monospace(val(&c["command"]));
                                ui.label(val(&c["reason"]));
                            }
                            if ui
                                .add(primary(
                                    p.label("批准以上只读检查", "Approve read-only checks"),
                                ))
                                .clicked()
                            {
                                action = Some(Action::Approve { run })
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(small(p.label("正在分析…", "Analyzing…")));
                            });
                        }
                    });
                }
            });
        let draft = self.ai.drafts.entry(ids.clone()).or_default();
        let mut send = false;
        ui.horizontal(|ui| {
            let id = ui.make_persistent_id(("compose", &ids));
            if ui.memory(|m| m.has_focus(id)) && run.is_none() {
                send = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            }
            let width = (ui.available_width() - 78.).max(64.);
            Frame::new()
                .fill(Color32::from_rgb(249, 251, 254))
                .stroke((1., LINE))
                .corner_radius(9)
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(width - 22.);
                    ScrollArea::vertical()
                        .id_salt(id.with("editor"))
                        .max_height(42.)
                        .min_scrolled_height(42.)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::multiline(draft)
                                    .id(id)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(small(p.label(
                                        "提问…   Shift + Enter 换行",
                                        "Ask…   Shift + Enter for a new line",
                                    )))
                                    .desired_rows(2)
                                    .char_limit(6000),
                            );
                        });
                });
            if let Some(run) = run {
                if ui
                    .add_sized([68., 36.], Button::new(p.label("停止", "Stop")))
                    .clicked()
                {
                    action = Some(Action::Cancel { run })
                }
            } else if ui
                .add_sized([68., 36.], primary(p.label("发送", "Send")))
                .clicked()
            {
                send = true;
            }
        });
        if send && !draft.trim().is_empty() {
            if self.ai.config.model.is_empty() {
                self.ai.tab = 1;
                self.modal = Some(Dialog::Settings);
                self.ask(Action::Settings);
            } else {
                action = Some(Action::Send {
                    ids,
                    text: draft.clone(),
                })
            }
        }
        if let Some(a) = action {
            self.ask(a)
        }
    }
}

fn question(ui: &mut Ui, text: &str, p: Preferences) {
    let px = p.font_size as f32 + 1.;
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            color: WHITE,
            font_id: FontId::proportional(px),
            line_height: Some((px * 1.55).ceil()),
            ..Default::default()
        },
    );
    job.wrap.max_width = (ui.available_width() * 0.80 - 48.).max(80.);
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let (row, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + 16.),
        Sense::hover(),
    );
    let avatar = row.right_top() + vec2(-15., 15.);
    ui.painter()
        .circle_filled(avatar, 15., Color32::from_rgb(225, 235, 253));
    ui.painter().text(
        avatar + vec2(0., 2.),
        Align2::CENTER_CENTER,
        p.label("我", "Me"),
        FontId::new(13., markdown::bold()),
        BLUE,
    );
    let bubble = Rect::from_min_size(
        pos2(row.right() - 40. - galley.size().x - 28., row.top()),
        galley.size() + vec2(28., 16.),
    );
    ui.painter().rect_filled(
        bubble,
        CornerRadius {
            ne: 3,
            ..CornerRadius::same(12)
        },
        BLUE,
    );
    let mut body = ui.new_child(
        UiBuilder::new()
            .max_rect(
                bubble
                    .shrink2(vec2(14., 8.))
                    .translate(vec2(0., (px * 0.25).round())),
            )
            .layout(Layout::top_down(Align::Min)),
    );
    body.add(Label::new(galley).selectable(true));
    ui.add_space(4.);
}

fn reply(ui: &mut Ui, p: Preferences, answer: Option<&str>, body: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let avatar = ui.next_widget_position() + vec2(15., 15.);
    ui.painter()
        .circle_filled(avatar, 15., Color32::from_rgb(8, 127, 116));
    ui.painter().text(
        avatar + vec2(0., 2.),
        Align2::CENTER_CENTER,
        "AI",
        FontId::new(13., markdown::bold()),
        WHITE,
    );
    Frame::new()
        .outer_margin(Margin {
            left: 40,
            right: (width * 0.04) as i8,
            ..Default::default()
        })
        .fill(Color32::from_rgb(244, 247, 251))
        .stroke((1., Color32::from_rgb(227, 234, 244)))
        .inner_margin(Margin::symmetric(15, 11))
        .corner_radius(CornerRadius {
            nw: 3,
            ..CornerRadius::same(12)
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("StackPier")
                        .family(markdown::bold())
                        .size(14.)
                        .color(Color32::from_rgb(5, 105, 96)),
                );
                if let Some(answer) = answer {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(small(p.label("复制回复", "Copy reply")))
                                    .frame(false)
                                    .small(),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(answer.to_owned());
                        }
                    });
                }
            });
            body(ui);
        });
}
