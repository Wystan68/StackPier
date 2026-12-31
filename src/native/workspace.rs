use super::*;

pub(super) struct Login {
    pub profile: Profile,
    secret: String,
    use_key: bool,
    save: bool,
    remember: bool,
}
impl Default for Login {
    fn default() -> Self {
        Self {
            profile: Profile {
                name: String::new(),
                host: String::new(),
                user: String::new(),
                key: String::new(),
                protocol: "ssh".into(),
                port: 22,
                login_pin: None,
            },
            secret: String::new(),
            use_key: false,
            save: true,
            remember: false,
        }
    }
}

impl Desktop {
    pub(super) fn draw(&mut self, ctx: &Context) {
        self.drain(ctx);
        let p = self.prefs;
        SidePanel::left("hosts")
            .default_width(228.)
            .width_range(205. ..=340.)
            .frame(section().fill(Color32::from_rgb(246, 249, 253)))
            .show(ctx, |ui| self.sidebar(ui));
        if !self.panes.is_empty() {
            TopBottomPanel::top("tabs")
                .frame(Frame::new().fill(WHITE).inner_margin(8))
                .show(ctx, |ui| {
                    ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut switch = None;
                            for (&id, pane) in &self.panes {
                                ui.push_id(id, |ui| {
                                    if ui
                                        .selectable_label(
                                            self.active == Some(id),
                                            pane.profile.title(),
                                        )
                                        .on_hover_text(pane.profile.address())
                                        .clicked()
                                    {
                                        switch = Some(id);
                                    }
                                    if ui
                                        .small_button("×")
                                        .on_hover_text(p.label("断开连接", "Disconnect"))
                                        .clicked()
                                    {
                                        self.modal = Some(Dialog::Disconnect(id))
                                    }
                                });
                                ui.separator();
                            }
                            if let Some(id) = switch {
                                self.switch(Some(id))
                            }
                        })
                    });
                });
        }
        if let Some(id) = self.active {
            if self.panes[&id].ssh() && self.chat_open && self.ai.expanded {
                CentralPanel::default()
                    .frame(section())
                    .show(ctx, |ui| self.chat(ui));
            } else if self.panes[&id].ssh() {
                if self.files_open {
                    SidePanel::right("remote")
                        .default_width(286.)
                        .width_range(234. ..=460.)
                        .frame(section())
                        .show(ctx, |ui| self.files(ui, id));
                }
                if self.chat_open {
                    TopBottomPanel::bottom("assistant")
                        .default_height(338.)
                        .height_range(218. ..=ctx.screen_rect().height() - 300.)
                        .resizable(true)
                        .frame(section())
                        .show(ctx, |ui| self.chat(ui));
                }
                TopBottomPanel::top("session")
                    .frame(
                        Frame::new()
                            .inner_margin(Margin::symmetric(12, 5))
                            .fill(Color32::from_rgb(30, 46, 68)),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(86, 225, 174), "●");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(p.label("文件", "Files")).clicked() {
                                    self.files_open = !self.files_open
                                }
                                if ui.small_button("AI").clicked() {
                                    self.chat_open = !self.chat_open
                                }
                                let selected = self.panes[&id].term.selected();
                                if ui
                                    .add_enabled(
                                        !selected.is_empty(),
                                        Button::new(p.label("引用选区", "Quote")).small(),
                                    )
                                    .clicked()
                                {
                                    let draft =
                                        self.ai.drafts.entry(self.ai.ids.clone()).or_default();
                                    draft.push_str(&format!(
                                        "\n{}\n{}\n",
                                        self.panes[&id].profile.title(),
                                        selected
                                    ));
                                    self.chat_open = true;
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(self.panes[&id].profile.address())
                                                .color(WHITE),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        });
                    });
                CentralPanel::default()
                    .frame(section().fill(Color32::from_rgb(19, 30, 47)))
                    .show(ctx, |ui| {
                        let commands = ui
                            .push_id(id, |ui| {
                                self.panes.get_mut(&id).unwrap().term.show(
                                    ui,
                                    p.terminal_size as f32,
                                    self.modal.is_none(),
                                )
                            })
                            .inner;
                        for command in commands {
                            self.send(id, command)
                        }
                    });
            } else {
                CentralPanel::default()
                    .frame(section())
                    .show(ctx, |ui| self.files(ui, id));
            }
        } else {
            CentralPanel::default()
                .frame(Frame::new().fill(Color32::from_rgb(237, 242, 249)))
                .show(ctx, |ui| self.login_form(ui));
        }
        if self.modal.is_some() {
            self.dialog(ctx)
        }
        if let Some((text, time)) = &self.notice {
            if time.elapsed() < Duration::from_secs(6) {
                Area::new("notice".into())
                    .order(Order::Tooltip)
                    .anchor(Align2::CENTER_TOP, [0., 16.])
                    .show(ctx, |ui| {
                        ui.set_max_width(650.);
                        Frame::new()
                            .fill(INK)
                            .inner_margin(12)
                            .corner_radius(9)
                            .show(ui, |ui| ui.colored_label(WHITE, text));
                    });
                ctx.request_repaint_after(Duration::from_secs(6).saturating_sub(time.elapsed()));
            } else {
                self.notice = None
            }
        }
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        let p = self.prefs;
        ui.horizontal(|ui| {
            ui.image((self.logo.id(), vec2(32., 32.)));
            ui.label(RichText::new("StackPier").size(21.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(self.opening.is_none(), primary("+"))
                    .on_hover_text(p.label("新建连接", "New connection"))
                    .clicked()
                {
                    self.login = Login::default();
                    self.switch(None);
                }
            });
        });
        ui.add_space(12.);
        ui.horizontal(|ui| {
            ui.strong(p.label("服务器", "Servers"));
            ui.label(small(format!(
                "{} {}",
                self.panes.len(),
                p.label("在线", "online")
            )));
        });
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text(p.label("搜索服务器", "Find a server"))
                .desired_width(f32::INFINITY),
        );
        let mut profiles = self
            .core
            .book
            .as_ref()
            .map(|b| b.profiles.clone())
            .unwrap_or_default();
        for pane in self.panes.values() {
            if !profiles.iter().any(|p| p.id() == pane.profile.id()) {
                profiles.push(pane.profile.clone())
            }
        }
        let monitor = self.active.filter(|id| self.panes[id].ssh());
        let height = (ui.available_height() - if monitor.is_some() { 300. } else { 63. }).max(88.);
        ScrollArea::vertical()
            .id_salt("assets")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if profiles.is_empty() {
                    ui.add_space(6.);
                    ui.label(small(
                        p.label("保存的连接会显示在这里", "Saved servers appear here"),
                    ));
                }
                for host in profiles {
                    let name = format!("{} {}", host.title(), host.address());
                    if !name.to_lowercase().contains(&self.search.to_lowercase()) {
                        continue;
                    }
                    let live = self
                        .panes
                        .iter()
                        .find(|(_, s)| s.profile.id() == host.id())
                        .map(|(&id, _)| id);
                    let selected = live.is_some() && live == self.active;
                    ui.push_id(host.id(), |ui| {
                        ui.horizontal(|ui| {
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width() - 52., 48.),
                                Sense::click(),
                            );
                            if selected || resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    7,
                                    if selected {
                                        Color32::from_rgb(222, 234, 255)
                                    } else {
                                        WHITE
                                    },
                                );
                            }
                            let painter = ui.painter_at(rect.shrink(3.));
                            painter.circle_filled(
                                rect.min + vec2(11., 15.),
                                4.,
                                if live.is_some() {
                                    GREEN
                                } else {
                                    Color32::from_gray(175)
                                },
                            );
                            for (text, offset, px, color) in [
                                (
                                    host.title().to_owned(),
                                    vec2(23., 6.),
                                    p.font_size as f32 + 1.,
                                    if selected { BLUE } else { INK },
                                ),
                                (host.address(), vec2(9., 26.), 11.5, MUTED),
                            ] {
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    text,
                                    FontId::proportional(px),
                                    color,
                                );
                                job.wrap.max_rows = 1;
                                job.wrap.max_width = (rect.width() - offset.x - 6.).max(1.);
                                job.wrap.break_anywhere = true;
                                let line = ui.fonts(|f| f.layout_job(job));
                                painter.galley(rect.min + offset, line, color);
                            }
                            if resp.on_hover_text(&name).clicked() {
                                if let Some(id) = live {
                                    self.switch(Some(id))
                                } else if self.opening.is_none() {
                                    self.edit_host(&host);
                                    if host.login_pin.is_some() {
                                        self.connect(true)
                                    }
                                }
                            }
                            ui.menu_button("⋯", |ui| {
                                if let Some(id) = live {
                                    if self.panes[&id].profile.key.is_empty()
                                        && ui.button(p.label("保存密码", "Save password")).clicked()
                                    {
                                        self.modal = Some(Dialog::Password(id, String::new()));
                                        ui.close_menu();
                                    }
                                    if ui.button(p.label("断开连接", "Disconnect")).clicked() {
                                        self.modal = Some(Dialog::Disconnect(id));
                                        ui.close_menu();
                                    }
                                } else if ui.button(p.label("手动登录", "Manual login")).clicked()
                                {
                                    self.edit_host(&host);
                                    ui.close_menu();
                                }
                                if host.login_pin.is_some()
                                    && ui.button(p.label("忘记密码", "Forget password")).clicked()
                                {
                                    self.send(
                                        0,
                                        Request::ForgetPassword {
                                            profile: host.clone(),
                                        },
                                    );
                                    ui.close_menu();
                                }
                                if live.is_none()
                                    && ui.button(p.label("移除连接", "Remove server")).clicked()
                                {
                                    self.modal = Some(Dialog::Remove(host.clone()));
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                }
            });
        if let Some(id) = monitor {
            self.mini(ui, id)
        }
        ui.separator();
        if ui
            .add_sized(
                [ui.available_width(), 33.],
                Button::new(p.label("界面与模型设置", "Appearance & AI")),
            )
            .clicked()
        {
            self.ask(agent::Action::Settings);
            self.modal = Some(Dialog::Settings)
        }
    }
    fn edit_host(&mut self, host: &Profile) {
        self.switch(None);
        self.login = Login {
            profile: host.clone(),
            secret: String::new(),
            use_key: !host.key.is_empty(),
            remember: host.login_pin.is_some(),
            save: true,
        };
    }
    fn connect(&mut self, reconnect: bool) {
        let mut host = self.login.profile.clone();
        host.host = host.host.trim().trim_matches(['[', ']']).into();
        host.user = host.user.trim().into();
        if !self.login.use_key {
            host.key.clear()
        }
        if self.login.use_key && host.key.is_empty() {
            self.note(self.prefs.label("请选择私钥", "Choose a private key"));
            return;
        }
        if host.protocol == "ftp" {
            self.modal = Some(Dialog::Ftp(host, reconnect));
        } else {
            self.start(host, reconnect)
        }
    }
    fn start(&mut self, profile: Profile, reconnect: bool) {
        let request = if reconnect {
            Request::Reconnect { profile }
        } else {
            Request::Connect {
                profile,
                password: std::mem::take(&mut self.login.secret),
                save: self.login.save,
                remember: self.login.remember,
            }
        };
        self.send(0, request);
    }
    fn login_form(&mut self, ui: &mut Ui) {
        let p = self.prefs;
        ui.add_space(((ui.available_height() - 552.) / 2.).max(8.));
        ui.vertical_centered(|ui| {
            Frame::new()
                .fill(WHITE)
                .corner_radius(16)
                .inner_margin(30)
                .stroke((1., LINE))
                .show(ui, |ui| {
                    ui.set_width(446.);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            ui.image((self.logo.id(), vec2(46., 46.)));
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(p.label("连接服务器", "Connect to server"))
                                        .size(23.)
                                        .strong(),
                                );
                                ui.label(small("StackPier   /   Native"));
                            });
                        });
                        ui.add_space(9.);
                        ui.add_enabled_ui(self.opening.is_none(), |ui| {
                            let mut pick = false;
                            let l = &mut self.login;
                            ui.columns(2, |cols| {
                                for (col, (protocol, name)) in cols
                                    .iter_mut()
                                    .zip([("ssh", "SSH  +  SFTP"), ("ftp", "FTP")])
                                {
                                    let selected = l.profile.protocol == protocol;
                                    if col
                                        .add_sized(
                                            [col.available_width(), 34.],
                                            Button::new(name).selected(selected),
                                        )
                                        .clicked()
                                        && !selected
                                    {
                                        l.profile.protocol = protocol.into();
                                        l.profile.port = if protocol == "ssh" { 22 } else { 21 };
                                        l.use_key = false;
                                        l.secret.clear();
                                        l.remember = false;
                                    }
                                }
                            });
                            field(
                                ui,
                                p.label("连接名称", "Name"),
                                &mut l.profile.name,
                                p.label("选填", "Optional"),
                                false,
                            );
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(338.);
                                    field(
                                        ui,
                                        p.label("主机地址", "Host"),
                                        &mut l.profile.host,
                                        "IP / hostname",
                                        false,
                                    );
                                });
                                ui.vertical(|ui| {
                                    ui.label(p.label("端口", "Port"));
                                    ui.add_sized(
                                        [90., 32.],
                                        DragValue::new(&mut l.profile.port).range(1..=65535),
                                    );
                                });
                            });
                            field(
                                ui,
                                p.label("用户名", "Username"),
                                &mut l.profile.user,
                                "user",
                                false,
                            );
                            ui.horizontal(|ui| {
                                ui.label(if l.use_key {
                                    p.label("私钥口令", "Passphrase")
                                } else {
                                    p.label("密码", "Password")
                                });
                                if l.profile.protocol == "ssh" {
                                    if ui
                                        .checkbox(
                                            &mut l.use_key,
                                            p.label("使用私钥", "Private key"),
                                        )
                                        .changed()
                                    {
                                        l.secret.clear();
                                        l.remember = false
                                    }
                                    if l.use_key
                                        && ui
                                            .button(p.label("选择文件", "Choose file"))
                                            .on_hover_text(&l.profile.key)
                                            .clicked()
                                    {
                                        pick = true;
                                    }
                                }
                            });
                            if pick {
                                self.send(0, Request::PickKey);
                            }
                            let l = &mut self.login;
                            let response = ui.add_sized(
                                [ui.available_width(), 32.],
                                TextEdit::singleline(&mut l.secret)
                                    .password(true)
                                    .hint_text(if l.use_key {
                                        l.profile.key.as_str()
                                    } else {
                                        ""
                                    }),
                            );
                            ui.horizontal(|ui| {
                                if ui
                                    .checkbox(&mut l.save, p.label("保存连接", "Save profile"))
                                    .changed()
                                    && !l.save
                                {
                                    l.remember = false
                                }
                                if !l.use_key
                                    && ui
                                        .checkbox(
                                            &mut l.remember,
                                            p.label("记住密码", "Remember password"),
                                        )
                                        .changed()
                                    && l.remember
                                {
                                    l.save = true
                                }
                            });
                            if ui
                                .add_sized(
                                    [ui.available_width(), 40.],
                                    primary(p.label("连接服务器  →", "Connect  →")),
                                )
                                .clicked()
                                || (response.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter)))
                            {
                                self.connect(false);
                            }
                        });
                        if let Some((id, _)) = self.opening
                            && ui
                                .button(p.label("连接中… 取消", "Connecting… Cancel"))
                                .clicked()
                        {
                            self.send(id, Request::Disconnect);
                        }
                    });
                });
        });
    }
    pub(super) fn list(&mut self, id: u64, path: String) {
        if let Some(p) = self.panes.get_mut(&id) {
            p.busy = true;
            p.filter.clear();
            p.transfer = "…".into()
        }
        self.send(id, Request::List { path });
    }
    fn files(&mut self, ui: &mut Ui, id: u64) {
        let prefs = self.prefs;
        let p = self.panes.get_mut(&id).unwrap();
        let mut list = None;
        let mut command = None;
        ui.horizontal(|ui| {
            ui.strong(if p.ssh() { "SFTP" } else { "FTP" });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !p.busy && p.path.starts_with('/'),
                        primary(prefs.label("上传", "Upload")),
                    )
                    .clicked()
                {
                    command = Some(Request::Upload {
                        path: p.path.clone(),
                    })
                }
                if ui.add_enabled(!p.busy, Button::new("↻")).clicked() {
                    list = Some(p.path.clone())
                }
            });
        });
        ui.add_enabled_ui(!p.busy, |ui| {
            ui.horizontal(|ui| {
                if ui.button("↑").clicked() {
                    let parent = p
                        .path
                        .trim_end_matches('/')
                        .rsplit_once('/')
                        .map(|(a, _)| a)
                        .unwrap_or("");
                    list = Some(if parent.is_empty() {
                        "/".into()
                    } else {
                        parent.into()
                    });
                }
                let loc =
                    ui.add(TextEdit::singleline(&mut p.location).desired_width(f32::INFINITY));
                if loc.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    list = Some(p.location.clone())
                }
            });
            ui.add(
                TextEdit::singleline(&mut p.filter)
                    .hint_text(prefs.label("筛选文件", "Filter files"))
                    .desired_width(f32::INFINITY),
            );
        });
        ui.label(small(format!(
            "{} {}    {}",
            p.entries.len(),
            prefs.label("项", "items"),
            p.transfer
        )));
        ui.separator();
        let filter = p.filter.to_lowercase();
        ScrollArea::vertical()
            .id_salt(("files", id, &p.path))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for f in &p.entries {
                    let name = val(&f["name"]);
                    if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    let is_dir = f["dir"] == true;
                    let (rect, r) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 5, PALE);
                    }
                    let color = if is_dir {
                        Color32::from_rgb(238, 168, 42)
                    } else {
                        MUTED
                    };
                    let icon = Rect::from_center_size(
                        rect.left_center() + vec2(10., 0.),
                        if is_dir {
                            vec2(16., 11.)
                        } else {
                            vec2(10., 14.)
                        },
                    );
                    ui.painter().rect_filled(icon, 2, color);
                    if is_dir {
                        ui.painter().rect_filled(
                            Rect::from_min_size(icon.min - vec2(0., 2.), vec2(7., 4.)),
                            1,
                            color,
                        );
                    }
                    let font = FontId::proportional(prefs.font_size as f32);
                    let detail = ui.painter().text(
                        rect.right_center(),
                        Align2::RIGHT_CENTER,
                        if is_dir {
                            "›".into()
                        } else {
                            format!("{} ↓", size(f["size"].as_f64().unwrap_or_default()))
                        },
                        font.clone(),
                        MUTED,
                    );
                    let mut clip = rect;
                    clip.max.x = detail.left() - 8.;
                    ui.painter_at(clip).text(
                        rect.left_center() + vec2(25., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        font,
                        INK,
                    );
                    if r.on_hover_text(name).clicked() && !p.busy {
                        if is_dir {
                            list = Some(format!("{}/{}", p.path.trim_end_matches('/'), name))
                        } else {
                            command = Some(Request::Download {
                                path: p.path.clone(),
                                name: name.into(),
                            })
                        }
                    }
                }
            });
        if let Some(cmd) = command {
            p.busy = true;
            self.send(id, cmd)
        }
        if let Some(path) = list {
            self.list(id, path)
        }
    }
}
fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool) {
    ui.label(label);
    ui.add_sized(
        [ui.available_width(), 32.],
        TextEdit::singleline(value).password(secret).hint_text(hint),
    );
}

impl Desktop {
    fn dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.modal.take() else {
            return;
        };
        let p = self.prefs;
        let mut close = false;
        let mut accept = false;
        let modal=Modal::new(Id::new("modal")).show(ctx,|ui|{
            ui.set_width(match dialog{Dialog::Monitor=>(ctx.screen_rect().width()-126.).min(1040.),Dialog::Settings=>630.,_=>420.});
            let mut ok=p.label("确定","Confirm");
            match &mut dialog{
                Dialog::Trust(_,fp)=>{
                    ui.heading(p.label("确认服务器指纹","Verify host key"));
                    if let Some((_,host))=&self.opening{ui.strong(host.address());}
                    ui.label(p.label("请通过可信渠道核对 SHA-256 指纹，确认一致后再继续。","Verify the SHA-256 fingerprint with your administrator before connecting."));
                    ui.monospace(fp.as_str());ok=p.label("信任并连接","Trust and connect");
                }
                Dialog::Disconnect(id)=>{
                    ui.heading(p.label("断开连接","Disconnect"));
                    if let Some(pane)=self.panes.get(id){ui.label(pane.profile.address());}
                    ui.label(p.label("此会话的传输与 AI 请求也会结束。","This will stop transfers and AI requests for this session."));
                }
                Dialog::Remove(host)=>{ui.heading(p.label("移除连接及保存的密码？","Remove profile and saved password?"));ui.label(host.address());}
                Dialog::Ftp(host,_)=>{
                    ui.heading(host.address());
                    ui.label(p.label("FTP 明文传输密码和文件。请确认当前网络可信。","FTP sends passwords and files in clear text. Only continue on a trusted network."));
                }
                Dialog::Password(id,value)=>{
                    if let Some(host)=self.panes.get(id){ui.heading(host.profile.address());}
                    field(ui,p.label("保存到系统凭据库，供下次登录使用","Store password for next login"),value,"",true);
                }
                Dialog::Settings=>{close=self.settings(ui);return}
                Dialog::Monitor=>{close=self.monitor_view(ui);return}
                Dialog::Targets=>{
                    ui.heading(p.label("选择 AI 分析的服务器","Choose AI targets"));
                    ui.label(small(p.label("仅提供勾选主机的资料和对应历史。","Share only selected hosts and their histories.")));
                    ScrollArea::vertical().max_height(320.).show(ui,|ui|{
                        for (&id,pane) in &self.panes{
                            if pane.ssh(){
                                let mut checked=self.ai.targets.contains(&id);
                                if ui.checkbox(&mut checked,format!("{} · {}",pane.profile.title(),pane.profile.address())).changed(){
                                    if checked{self.ai.targets.push(id)}else{self.ai.targets.retain(|&k|k!=id)}
                                }
                            }
                        }
                    });
                }
                Dialog::Note(id,value)=>{
                    if let Some(pane)=self.panes.get(id){ui.heading(pane.profile.address());}
                    ui.label(p.label("服务器备注 · 请勿填写凭据","Server notes · do not enter credentials"));
                    ui.add(TextEdit::multiline(value).desired_rows(6).desired_width(f32::INFINITY).char_limit(1600));
                }
                Dialog::Clear(_)=>{ui.heading(p.label("清空当前对话？","Clear this conversation?"));}
            }
            ui.separator();
            ui.horizontal(|ui|{
                if ui.add(primary(ok)).clicked(){accept=true;}
                if ui.button(p.label("取消","Cancel")).clicked(){close=true;}
            });
        });
        if accept {
            match dialog {
                Dialog::Trust(id, _) => self.send(id, Request::Trust { accept: true }),
                Dialog::Disconnect(id) => self.send(id, Request::Disconnect),
                Dialog::Remove(profile) => self.send(0, Request::Forget { profile }),
                Dialog::Password(id, password) => self.send(id, Request::SavePassword { password }),
                Dialog::Ftp(host, reconnect) => self.start(host, reconnect),
                Dialog::Targets => {
                    if self.ai.targets.is_empty() || self.ai.targets.len() > 12 {
                        self.note(p.label("请选择 1 到 12 台服务器", "Select 1–12 servers"));
                        self.modal = Some(Dialog::Targets);
                        return;
                    }
                    self.ai.ids = self.ai.targets.clone();
                    self.ai.ids.sort_unstable();
                    self.ai.chat = Value::Null;
                    self.ask(agent::Action::Read {
                        ids: self.ai.ids.clone(),
                    });
                }
                Dialog::Note(id, text) => self.ask(agent::Action::Note { id, text }),
                Dialog::Clear(ids) => self.ask(agent::Action::Clear { ids }),
                _ => (),
            }
        } else if close || modal.should_close() {
            if let Dialog::Trust(id, _) = dialog {
                self.send(id, Request::Disconnect)
            }
            if matches!(dialog, Dialog::Settings) {
                self.ai.key.clear();
                self.prefs = self.core.preferences;
            }
        } else {
            self.modal = Some(dialog)
        }
    }
}
