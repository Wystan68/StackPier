//! Native frontend. Only Rust values cross this UI boundary.
mod assistant;
mod markdown;
mod monitor;
mod terminal;
mod workspace;
use super::{App, Book, Message, Preferences, Profile, Request, agent, model};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use eframe::egui::{self, *};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::mpsc,
    time::{Duration, Instant},
};
use terminal::Terminal;

const BLUE: Color32 = Color32::from_rgb(30, 99, 215);
const INK: Color32 = Color32::from_rgb(24, 42, 65);
const MUTED: Color32 = Color32::from_rgb(94, 114, 139);
const PALE: Color32 = Color32::from_rgb(237, 244, 255);
const GREEN: Color32 = Color32::from_rgb(0, 141, 110);
const LINE: Color32 = Color32::from_rgb(220, 229, 240);
const WHITE: Color32 = Color32::WHITE;

pub(super) struct EventLoopProxy<T>(mpsc::Sender<T>, Context);
impl<T> Clone for EventLoopProxy<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), self.1.clone())
    }
}
impl<T> EventLoopProxy<T> {
    pub(super) fn send_event(&self, m: T) -> Result<(), mpsc::SendError<T>> {
        self.0.send(m)?;
        self.1.request_repaint();
        Ok(())
    }
}
pub(super) fn run() -> Result<()> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../ui/logo.png"))?;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1370., 850.])
            .with_min_inner_size([1050., 680.])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "栈桥 · StackPier Native",
        options,
        Box::new(|cc| Ok(Box::new(Desktop::new(&cc.egui_ctx)?))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    #[cfg(target_os = "macos")]
    let paths = [
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
    ]
    .map(std::path::PathBuf::from);
    #[cfg(windows)]
    let paths = ["msyh.ttc", "simhei.ttf", "simsun.ttc"].map(|file| {
        std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
            .join("Fonts")
            .join(file)
    });
    if let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts
            .font_data
            .insert("cjk".into(), FontData::from_owned(bytes).into());
        // Use one face for Chinese, Latin and digits throughout the UI.
        // Keep the terminal's fixed-width primary face for its cell grid.
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "cjk".into());
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .push("cjk".into());
    }
    let mut strong = fonts.families[&FontFamily::Proportional].clone();
    #[cfg(target_os = "macos")]
    if let Some(data) = fonts.font_data.get("cjk")
        && data.font.get(0..4) == Some(b"ttcf")
        && data.font.get(8..12) == Some(&4u32.to_be_bytes())
    {
        let mut bold = (**data).clone();
        bold.index = 2; // Hiragino Sans GB W6 in the macOS four-face collection
        fonts.font_data.insert("chat-bold".into(), bold.into());
        strong.insert(0, "chat-bold".into());
    }
    #[cfg(windows)]
    if let Ok(bytes) = std::fs::read(paths[0].with_file_name("msyhbd.ttc")) {
        fonts
            .font_data
            .insert("chat-bold".into(), FontData::from_owned(bytes).into());
        strong.insert(0, "chat-bold".into());
    }
    fonts.families.insert(markdown::bold(), strong);
    ctx.set_fonts(fonts);
}
fn style(ctx: &Context, p: Preferences) {
    let mut s = Style {
        visuals: Visuals::light(),
        ..Default::default()
    };
    let size = p.font_size as f32 + 1.;
    for k in [TextStyle::Body, TextStyle::Button] {
        s.text_styles.insert(k, FontId::proportional(size));
    }
    s.text_styles
        .insert(TextStyle::Small, FontId::proportional(size - 2.));
    s.spacing.item_spacing = vec2(8., 8.);
    s.spacing.button_padding = vec2(10., 6.);
    s.spacing.interact_size.y = 28.;
    s.visuals.panel_fill = WHITE;
    s.visuals.window_fill = WHITE;
    s.visuals.window_corner_radius = 12.into();
    s.visuals.window_stroke = Stroke::new(1.0f32, LINE);
    s.visuals.override_text_color = Some(INK);
    s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0f32, LINE);
    s.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(240, 244, 249);
    s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0f32, LINE);
    s.visuals.widgets.hovered.weak_bg_fill = PALE;
    s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0f32, BLUE);
    s.visuals.selection.bg_fill = Color32::from_rgb(184, 214, 255);
    s.visuals.selection.stroke = Stroke::new(1.0f32, BLUE);
    ctx.set_style(s);
}
fn primary(label: &str) -> Button<'_> {
    Button::new(RichText::new(label).color(WHITE).strong())
        .fill(BLUE)
        .corner_radius(6)
}
fn section() -> Frame {
    Frame::new().fill(WHITE).inner_margin(14)
}
fn small(label: impl Into<String>) -> RichText {
    RichText::new(label).small().color(MUTED)
}
fn val(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn size(n: f64) -> String {
    let mut amount = n;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if amount < 1024. || unit == "TB" {
            return format!("{amount:.1} {unit}");
        }
        amount /= 1024.;
    }
    String::new()
}
impl Profile {
    fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.host
        } else {
            &self.name
        }
    }
    fn address(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.port)
    }
}
struct Pane {
    profile: Profile,
    term: Terminal,
    history: VecDeque<Value>,
    stats_error: String,
    inventory: BTreeMap<String, Value>,
    path: String,
    location: String,
    filter: String,
    entries: Vec<Value>,
    transfer: String,
    busy: bool,
}
impl Pane {
    fn new(profile: Profile) -> Self {
        Self {
            profile,
            term: Terminal::default(),
            history: VecDeque::new(),
            stats_error: String::new(),
            inventory: BTreeMap::new(),
            path: ".".into(),
            location: ".".into(),
            filter: String::new(),
            entries: Vec::new(),
            transfer: String::new(),
            busy: false,
        }
    }
    fn ssh(&self) -> bool {
        self.profile.protocol == "ssh"
    }
}
enum Dialog {
    Trust(u64, String),
    Disconnect(u64),
    Remove(Profile),
    Password(u64, String),
    Ftp(Profile, bool),
    Settings,
    Monitor,
    Targets,
    Note(u64, String),
    Clear(Vec<u64>),
}
struct Desktop {
    core: App,
    rx: mpsc::Receiver<Message>,
    logo: TextureHandle,
    panes: BTreeMap<u64, Pane>,
    active: Option<u64>,
    opening: Option<(u64, Profile)>,
    login: workspace::Login,
    search: String,
    modal: Option<Dialog>,
    prefs: Preferences,
    monitor: monitor::Monitor,
    ai: assistant::Assistant,
    files_open: bool,
    chat_open: bool,
    notice: Option<(String, Instant)>,
}
impl Desktop {
    fn new(ctx: &Context) -> Result<Self> {
        let preferences =
            Preferences::load(&super::config_file()?.with_file_name("preferences.json"))
                .unwrap_or_default();
        let mut agent = agent::Agent::load();
        if let Ok(a) = &mut agent {
            a.language(preferences.english())
        }
        let (tx, rx) = mpsc::channel();
        let core = App {
            proxy: EventLoopProxy(tx, ctx.clone()),
            replies: Default::default(),
            book: Book::load(),
            preferences,
            sessions: BTreeMap::new(),
            agent,
            id: 0,
            runtime: tokio::runtime::Runtime::new()?,
        };
        let mut this = Self::setup(ctx, core, rx)?;
        this.send(0, Request::Init);
        this.ask(agent::Action::Settings);
        Ok(this)
    }
    fn setup(ctx: &Context, core: App, rx: mpsc::Receiver<Message>) -> Result<Self> {
        let prefs = core.preferences;
        fonts(ctx);
        style(ctx, prefs);
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../ui/logo.png"))?;
        let image =
            ColorImage::from_rgba_unmultiplied([icon.width as _, icon.height as _], &icon.rgba);
        Ok(Self {
            core,
            rx,
            logo: ctx.load_texture("logo", image, TextureOptions::LINEAR),
            prefs,
            panes: BTreeMap::new(),
            active: None,
            opening: None,
            login: Default::default(),
            search: String::new(),
            modal: None,
            monitor: Default::default(),
            ai: Default::default(),
            files_open: true,
            chat_open: true,
            notice: None,
        })
    }
    fn note(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now()));
    }
    fn send(&mut self, id: u64, request: Request) {
        if let Err(e) = self.core.request(id, request) {
            self.note(format!("{e:#}"));
        }
        self.core.proxy.1.request_repaint();
    }
    fn ask(&mut self, request: agent::Action) {
        self.send(0, Request::Ai { request });
    }
    fn switch(&mut self, id: Option<u64>) {
        self.active = id;
        self.ai.chat = Value::Null;
        self.ai.ids.clear();
        if let Some(id) = id
            && let Some(p) = self.panes.get_mut(&id)
            && p.ssh()
        {
            p.term.focus = true;
            self.ai.ids.push(id);
            self.ask(agent::Action::Read { ids: vec![id] });
        }
    }
    fn drain(&mut self, ctx: &Context) {
        // Limit work on each frame during large terminal transfers.
        for i in 0..256 {
            let Ok(msg) = self.rx.try_recv() else { break };
            if let Err(e) = self.core.handle(msg) {
                self.note(format!("{e:#}"));
            }
            if i == 255 {
                ctx.request_repaint()
            }
        }
        let events = self.core.replies.take();
        for v in events {
            let id = v["id"].as_u64().unwrap_or(0);
            let kind = val(&v["type"]);
            match kind {
                "preferences" => {
                    self.prefs = self.core.preferences;
                    style(ctx, self.prefs);
                }
                "profiles" => (),
                "key" => self.login.profile.key = val(&v["path"]).to_owned(),
                "opening" => {
                    if let Some(s) = self.core.sessions.get(&id) {
                        self.opening = Some((id, s.profile.clone()))
                    }
                }
                "trust" => self.modal = Some(Dialog::Trust(id, val(&v["fingerprint"]).to_owned())),
                "connected" => {
                    if let Some((_, p)) = self.opening.take().filter(|(n, _)| *n == id) {
                        self.panes.insert(id, Pane::new(p));
                        self.login = Default::default();
                        self.switch(Some(id));
                        self.list(id, ".".into());
                    }
                }
                "closed" => {
                    if self.opening.as_ref().is_some_and(|(i, _)| *i == id) {
                        self.opening = None
                    }
                    if matches!(self.modal,Some(Dialog::Trust(n,_)) if n==id) {
                        self.modal = None
                    }
                    self.panes.remove(&id);
                    self.ai.drafts.retain(|ids, _| !ids.contains(&id));
                    if self.active == Some(id) || self.ai.ids.contains(&id) {
                        self.modal = None;
                        self.switch(
                            self.active
                                .filter(|i| *i != id)
                                .or_else(|| self.panes.keys().next_back().copied()),
                        );
                    }
                    if let Some(e) = v["error"].as_str() {
                        self.note(e)
                    }
                }
                "passwordSaved" => self.note(
                    self.prefs
                        .label("登录凭据已更新", "Login credentials updated"),
                ),
                "output" | "stats" | "statsError" | "inventory" | "listing" | "fileError"
                | "cancel" | "progress" | "transferred" => {
                    let Some(p) = self.panes.get_mut(&id) else {
                        continue;
                    };
                    match kind {
                        "output" => {
                            if let Ok(data) = STANDARD.decode(val(&v["bytes"])) {
                                p.term.process(&data);
                                let data = p.term.reports();
                                if !data.is_empty() {
                                    self.send(id, Request::Input { data })
                                }
                            }
                        }
                        "stats" => {
                            p.stats_error.clear();
                            p.history.push_back(v["data"].clone());
                            if p.history.len() > 40 {
                                p.history.pop_front();
                            }
                        }
                        "statsError" => p.stats_error = val(&v["message"]).into(),
                        "inventory" => {
                            p.inventory.insert(val(&v["panel"]).into(), v);
                        }
                        "listing" => {
                            p.busy = false;
                            p.transfer.clear();
                            p.path = val(&v["path"]).into();
                            p.location = p.path.clone();
                            p.entries = v["entries"].as_array().cloned().unwrap_or_default();
                            p.entries.sort_by_cached_key(|f| {
                                (f["dir"] != true, val(&f["name"]).to_lowercase())
                            });
                        }
                        "progress" => p.transfer = size(v["bytes"].as_f64().unwrap_or(0.)),
                        "transferred" => {
                            p.busy = false;
                            let path = p.path.clone();
                            self.list(id, path);
                            self.note(self.prefs.label("文件传输完成", "Transfer complete"));
                        }
                        _ => {
                            p.busy = false;
                            p.location = p.path.clone();
                            p.transfer = val(&v["message"]).into();
                        }
                    }
                }
                _ => self.ai_event(&v),
            }
        }
    }
}
impl eframe::App for Desktop {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

#[cfg(test)]
mod tests;
