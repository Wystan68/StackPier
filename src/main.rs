#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod agent;
mod credentials;
mod files;
mod inventory;
#[cfg(all(target_os = "macos", not(feature = "native")))]
mod menu;
mod metrics;
mod model;
mod preferences;
use preferences::Preferences;
mod processes;
mod ssh;
mod vault;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[cfg(feature = "native")]
mod native;
#[cfg(feature = "native")]
use native::EventLoopProxy;
#[cfg(not(feature = "native"))]
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::WindowBuilder,
};
use tokio::sync::{mpsc, oneshot};
#[cfg(not(feature = "native"))]
use wry::{WebView, WebViewBuilder};

#[derive(Clone, Deserialize, Serialize)]
struct Profile {
    name: String,
    host: String,
    port: u16,
    user: String,
    protocol: String,
    key: String,
    #[serde(default)]
    login_pin: Option<String>,
}
impl Profile {
    fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.protocol.as_str(), "ssh" | "ftp"),
            "请选择 SSH 或 FTP"
        );
        ensure!(
            !self.host.is_empty()
                && !self.host.contains(['/', '\0', '\r', '\n', ' '])
                && self.port > 0,
            "请检查主机地址和端口"
        );
        ensure!(
            !self.user.is_empty() && !self.user.contains(['\0', '\r', '\n']),
            "请检查用户名"
        );
        Ok(())
    }
    fn id(&self) -> String {
        json!([
            self.protocol,
            self.user,
            self.host.to_lowercase(),
            self.port
        ])
        .to_string()
    }
    fn server(&self) -> String {
        format!("[{}]:{}", self.host.to_lowercase(), self.port)
    }
}
#[derive(Deserialize, Serialize, Default)]
struct Book {
    profiles: Vec<Profile>,
    hosts: BTreeMap<String, String>,
}
#[cfg(windows)]
fn config_file() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("APPDATA").context("找不到 AppData 目录")?)
            .join("StackPier")
            .join("connections.json"),
    )
}

#[cfg(target_os = "macos")]
fn config_file() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("HOME").context("找不到用户目录")?)
            .join("Library/Application Support/Portlight/connections.json"),
    )
}
impl Book {
    fn load() -> Result<Self> {
        let path = config_file()?;
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }
    fn save(&self) -> Result<()> {
        let path = config_file()?;
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Request {
    Init,
    SavePreferences {
        preferences: Preferences,
    },
    ProcessView {
        query: processes::Query,
    },
    Inspect {
        panel: inventory::Panel,
    },
    Ai {
        request: agent::Action,
    },
    Connect {
        profile: Profile,
        password: String,
        save: bool,
        #[serde(default)]
        remember: bool,
    },
    Reconnect {
        profile: Profile,
    },
    SavePassword {
        password: String,
    },
    ForgetPassword {
        profile: Profile,
    },
    Disconnect,
    Trust {
        accept: bool,
    },
    Forget {
        profile: Profile,
    },
    PickKey,
    Input {
        data: String,
    },
    Resize {
        cols: u32,
        rows: u32,
    },
    List {
        path: String,
    },
    Upload {
        path: String,
    },
    Download {
        path: String,
        name: String,
    },
}
enum Command {
    Inspect(inventory::Panel),
    Check(agent::Check, oneshot::Sender<Result<Value>>),
    Input(String),
    Resize(u32, u32),
    Files(files::Job),
}
enum Message {
    Processes(u64, processes::Snapshot),
    Agent(agent::Event),
    #[cfg_attr(feature = "native", allow(dead_code))]
    Request(String),
    Reply(u64, Value),
    Trust(u64, String, oneshot::Sender<bool>),
}
#[derive(Clone)]
struct Ui {
    dispatch: Arc<dyn Fn(Message) + Send + Sync>,
    id: u64,
    cancel: Arc<AtomicBool>,
}
impl Ui {
    fn post(&self, msg: Message) {
        (self.dispatch)(msg)
    }
    fn send(&self, v: Value) {
        self.post(Message::Reply(self.id, v));
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    fn done(&self, res: Result<()>) {
        self.send(json!({"type":"closed","error":res.err().map(|e|format!("{e:#}"))}))
    }
}
struct Session {
    online: bool,
    identity: String,
    stats: Option<(std::time::Instant, Value)>,
    ui: Ui,
    profile: Profile,
    save: bool,
    process_snapshot: Option<processes::Snapshot>,
    process_query: processes::Query,
    pending_password: Option<zeroize::Zeroizing<String>>,
    sender: mpsc::UnboundedSender<Command>,
    trust: Option<(String, oneshot::Sender<bool>)>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.ui.cancel.store(true, Ordering::Relaxed);
        self.task.abort();
    }
}
struct App {
    #[cfg(all(windows, not(feature = "native")))]
    startup_deadline: Option<std::time::Instant>,
    #[cfg(not(feature = "native"))]
    view: WebView,
    #[cfg(feature = "native")]
    replies: std::cell::RefCell<Vec<Value>>,
    proxy: EventLoopProxy<Message>,
    book: Result<Book>,
    preferences: Preferences,
    sessions: BTreeMap<u64, Session>,
    agent: Result<agent::Agent>,
    id: u64,
    runtime: tokio::runtime::Runtime,
}
impl App {
    fn send(&self, v: Value) {
        #[cfg(feature = "native")]
        self.replies.borrow_mut().push(v);
        #[cfg(not(feature = "native"))]
        let _ = self.view.evaluate_script(&format!("window.receive({v})"));
    }
    fn book(&mut self) -> Result<&mut Book> {
        self.book
            .as_mut()
            .map_err(|e| anyhow::anyhow!("连接配置读取失败，未覆盖原文件。{e}"))
    }
    fn profiles(&mut self) -> Result<()> {
        let v = json!({"type":"profiles","items":self.book()?.profiles});
        self.send(v);
        Ok(())
    }
    fn command(&self, id: u64, cmd: Command) -> Result<()> {
        self.sessions
            .get(&id)
            .context("会话已断开")?
            .sender
            .send(cmd)
            .map_err(|_| anyhow::anyhow!("会话已结束"))
    }
    fn remove(&mut self, id: u64) {
        self.sessions.remove(&id);
        if let Ok(agent) = &mut self.agent {
            agent.disconnect(id);
        }
    }
    fn agent_result(&self, result: Result<Value>) {
        match result {
            Ok(v) if !v.is_null() => self.send(v),
            Err(e) => self.send(json!({"type":"aiError","message":format!("{e:#}")})),
            _ => (),
        }
    }
    fn handle(&mut self, msg: Message) -> Result<()> {
        let (id, req) = match msg {
            Message::Processes(id, snapshot) => {
                if let Some(s) = self.sessions.get_mut(&id) {
                    let data = snapshot.view(&s.process_query);
                    s.process_snapshot = Some(snapshot);
                    self.send(json!({"type":"inventory","id":id,"panel":"processes","data":data}));
                }
                return Ok(());
            }
            Message::Agent(event) => {
                let result = self
                    .agent
                    .as_mut()
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .event(event);
                self.agent_result(result);
                return Ok(());
            }
            Message::Request(text) => {
                let data: Value = serde_json::from_str(&text)?;
                let id = data["id"].as_u64().unwrap_or(0);
                (id, serde_json::from_value::<Request>(data)?)
            }
            Message::Trust(id, fp, reply) => {
                if let Some(s) = self.sessions.get_mut(&id) {
                    s.trust = Some((fp.clone(), reply));
                    self.send(json!({"type":"trust","id":id,"fingerprint":fp}));
                }
                return Ok(());
            }
            Message::Reply(id, mut v) => {
                let Some(s) = self.sessions.get_mut(&id) else {
                    return Ok(());
                };
                v["id"] = json!(id);
                let mut save = None;
                if v["type"] == "connected" {
                    s.online = true;
                    let p = &s.profile;
                    let fp = self
                        .book
                        .as_ref()
                        .ok()
                        .and_then(|b| b.hosts.get(&p.server()));
                    s.identity =
                        json!([p.protocol, p.user, p.host.to_lowercase(), p.port, fp]).to_string();
                    if s.save {
                        save = Some((p.clone(), s.pending_password.take()))
                    }
                } else if v["type"] == "inventory"
                    && v["panel"] == "processes"
                    && v["error"].is_string()
                {
                    s.process_snapshot = None;
                } else if v["type"] == "stats" {
                    // Keep per-interface details local, alongside mount and process inventories.
                    let mut summary = v["data"].clone();
                    if let Some(fields) = summary.as_object_mut() {
                        fields.remove("interfaces");
                        fields.remove("cores");
                    }
                    s.stats = Some((std::time::Instant::now(), summary));
                } else if v["type"] == "statsError" {
                    s.stats = None
                } else if v["type"] == "closed" {
                    self.remove(id)
                }
                self.send(v);
                if let Some((p, password)) = save {
                    let value = password.as_ref().map(|v| v.as_str());
                    self.book()?
                        .save_profile(p, value)
                        .context("连接已建立，保存登录信息失败")?;
                    self.profiles()?;
                }
                return Ok(());
            }
        };
        self.request(id, req)
    }
    fn request(&mut self, id: u64, req: Request) -> Result<()> {
        let req = if let Request::Reconnect { profile } = req {
            let (profile, password) = self.book()?.reconnect(&profile)?;
            Request::Connect {
                profile,
                password,
                save: false,
                remember: false,
            }
        } else {
            req
        };
        match req {
            Request::Reconnect { .. } => unreachable!(),
            Request::SavePassword { password } => {
                let p = self
                    .sessions
                    .get(&id)
                    .filter(|s| s.online)
                    .context("会话已结束")?
                    .profile
                    .clone();
                self.book()?.save_profile(p, Some(&password))?;
                self.profiles()?;
                self.send(json!({"type":"passwordSaved","saved":true}));
            }
            Request::ForgetPassword { profile } => {
                let book = self.book()?;
                let p = book
                    .profiles
                    .iter()
                    .find(|p| p.id() == profile.id())
                    .context("连接已移除")?
                    .clone();
                book.save_profile(p, None)?;
                self.profiles()?;
                self.send(json!({"type":"passwordSaved","saved":false}));
            }
            Request::Init => {
                #[cfg(all(windows, not(feature = "native")))]
                {
                    self.startup_deadline = None;
                }
                self.send(json!({"type":"preferences","preferences":self.preferences}));
                self.profiles()?;
            }
            Request::SavePreferences { preferences } => {
                preferences.save(&config_file()?.with_file_name("preferences.json"))?;
                #[cfg(all(target_os = "macos", not(feature = "native")))]
                if preferences.language != self.preferences.language {
                    menu::install(preferences);
                }
                self.preferences = preferences;
                if let Ok(agent) = &mut self.agent {
                    agent.language(preferences.english());
                }
                self.send(json!({"type":"preferences","preferences":preferences,"saved":true}));
            }
            Request::ProcessView { query } => {
                let s = self.sessions.get_mut(&id).context("会话已断开")?;
                s.process_query = query;
                if let Some(snapshot) = &s.process_snapshot {
                    let data = snapshot.view(&s.process_query);
                    self.send(json!({"type":"inventory","id":id,"panel":"processes","cached":true,"data":data}));
                }
            }
            Request::Inspect { panel } => {
                ensure!(
                    self.sessions
                        .get(&id)
                        .is_some_and(|s| s.online && s.profile.protocol == "ssh"),
                    "运行状态需要在线 SSH 会话"
                );
                self.command(id, Command::Inspect(panel))?;
            }
            Request::Ai { request } => {
                let result = match self.agent.as_mut() {
                    Ok(agent) => agent.handle(request, &self.sessions, &self.proxy, &self.runtime),
                    Err(e) => Err(anyhow::anyhow!("无法读取 AI 配置，保留原文件。{e}")),
                };
                self.agent_result(result);
            }
            Request::Connect {
                profile: mut p,
                password,
                save,
                remember,
            } => {
                p.validate()?;
                p.login_pin = None;
                ensure!(
                    !remember || (save && p.key.is_empty() && !password.is_empty()),
                    "记住密码需要保存连接并填写登录密码"
                );
                let pending_password = remember.then(|| zeroize::Zeroizing::new(password.clone()));
                ensure!(
                    !self.sessions.values().any(|s| s.profile.id() == p.id()),
                    "此账户已有会话，请从顶部标签切换"
                );
                ensure!(
                    !self.sessions.values().any(|s| !s.online),
                    "请等待上一次连接完成"
                );
                let known = self.book()?.hosts.get(&p.server()).cloned();
                self.id += 1;
                let proxy = self.proxy.clone();
                let ui = Ui {
                    dispatch: Arc::new(move |msg| {
                        let _ = proxy.send_event(msg);
                    }),
                    id: self.id,
                    cancel: Arc::default(),
                };
                let (sender, rx) = mpsc::unbounded_channel();
                let (profile, sink) = (p.clone(), ui.clone());
                let task = if p.protocol == "ssh" {
                    self.runtime.spawn(async move {
                        sink.done(ssh::run(p, password, known, rx, &sink).await)
                    })
                } else {
                    ensure!(
                        !password.contains(['\0', '\r', '\n']),
                        "FTP 密码不能包含换行符"
                    );
                    self.runtime
                        .spawn_blocking(move || sink.done(files::ftp(p, password, rx, &sink)))
                };
                self.send(json!({"type":"opening","id":self.id,"profile":profile}));
                self.sessions.insert(
                    self.id,
                    Session {
                        online: false,
                        identity: String::new(),
                        stats: None,
                        ui,
                        profile,
                        save,
                        process_snapshot: None,
                        process_query: Default::default(),
                        pending_password,
                        sender,
                        trust: None,
                        task,
                    },
                );
            }
            Request::Trust { accept } => {
                let a = self.sessions.get_mut(&id).context("连接已结束")?;
                let (fp, reply) = a.trust.take().context("没有待确认的指纹")?;
                let server = a.profile.server();
                if accept {
                    let book = self.book()?;
                    book.hosts.insert(server.clone(), fp);
                    if let Err(e) = book.save() {
                        book.hosts.remove(&server);
                        return Err(e);
                    }
                }
                let _ = reply.send(accept);
            }
            Request::Forget { profile } => {
                self.book()?.forget(&profile)?;
                self.profiles()?;
            }
            Request::Disconnect => {
                self.remove(id);
                self.send(json!({"type":"closed","id":id}));
            }
            Request::Input { data } => self.command(id, Command::Input(data))?,
            Request::Resize { cols, rows } => {
                self.command(id, Command::Resize(cols.clamp(2, 1000), rows.clamp(1, 500)))?
            }
            Request::PickKey => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(
                        self.preferences
                            .label("选择 SSH 私钥", "Select SSH private key"),
                    )
                    .pick_file()
                {
                    self.send(json!({"type":"key","path":path}));
                }
            }
            Request::List { path } => self.command(id, Command::Files(files::Job::List(path)))?,
            Request::Upload { path } => {
                if let Some(local) = rfd::FileDialog::new()
                    .set_title(
                        self.preferences
                            .label("选择要上传的文件", "Select a file to upload"),
                    )
                    .pick_file()
                {
                    let name = local
                        .file_name()
                        .and_then(|s| s.to_str())
                        .context("文件名需要使用 UTF-8")?;
                    let remote = files::join(&path, name)?;
                    self.command(id, Command::Files(files::Job::Upload(remote, local)))?;
                } else {
                    self.send(json!({"type":"cancel","id":id}))
                }
            }
            Request::Download { path, name } => {
                let remote = files::join(&path, &name)?;
                if let Some(local) = rfd::FileDialog::new()
                    .set_title(self.preferences.label("下载到本地", "Save download as"))
                    .set_file_name(&name)
                    .save_file()
                {
                    self.command(id, Command::Files(files::Job::Download(remote, local)))?;
                } else {
                    self.send(json!({"type":"cancel","id":id}))
                }
            }
        }
        Ok(())
    }
}

#[cfg(not(feature = "native"))]
fn html() -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    include_str!("../ui/index.html")
        .replace(
            "/*LOGO*/",
            &STANDARD.encode(include_bytes!("../ui/logo.png")),
        )
        .replace("/*I18N*/", include_str!("../ui/i18n.js"))
        .replace("/*EN*/", include_str!("../ui/en.json"))
        .replace(
            "{{ENVAULT}}",
            if cfg!(windows) {
                "Windows Credential Manager"
            } else {
                "macOS Keychain"
            },
        )
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("/*XCSS*/", include_str!("../ui/vendor/xterm.css"))
        .replace("<!--ICONS-->", include_str!("../ui/icons.svg"))
        .replace("/*XTERM*/", include_str!("../ui/vendor/xterm.js"))
        .replace("/*FIT*/", include_str!("../ui/vendor/addon-fit.js"))
        .replace(
            "/*MARKDOWN*/",
            include_str!("../ui/vendor/markdown-it.min.js"),
        )
        .replace("/*PANELS*/", include_str!("../ui/panels.js"))
        .replace("/*APP*/", include_str!("../ui/app.js"))
        .replace(
            "{{VAULT}}",
            if cfg!(windows) {
                "Windows 凭据管理器"
            } else {
                "macOS 钥匙串"
            },
        )
}

// Wry maps stackpier://localhost/ to this virtual origin on WebView2.
// No listener or files on disk are involved.
#[cfg(windows)]
#[cfg(not(feature = "native"))]
const UI_ORIGIN: &str = "https://stackpier.localhost/";

#[cfg(any(windows, test))]
#[cfg(not(feature = "native"))]
fn ui_response(
    request: &wry::http::Request<Vec<u8>>,
) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    use wry::http::{Method, Response};
    let ok = request.method() == Method::GET && request.uri() == "stackpier://localhost/";
    Response::builder()
        .status(if ok { 200 } else { 404 })
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Cache-Control", "no-store")
        .body(if ok {
            html().into_bytes().into()
        } else {
            Vec::new().into()
        })
        .unwrap()
}

#[test]
#[cfg(not(feature = "native"))]
fn embedded_interface_is_limited_to_the_app_document() {
    use wry::http::Request;
    let get = |url| ui_response(&Request::get(url).body(Vec::new()).unwrap());
    let page = get("stackpier://localhost/");
    assert_eq!(page.status(), 200);
    let body = std::str::from_utf8(page.body()).unwrap();
    assert!(body.contains("id=\"connect\"") && body.contains("post('init')"));
    for url in [
        "stackpier://localhost/secret",
        "stackpier://localhost/?next=1",
        "stackpier://other/",
    ] {
        assert_eq!(get(url).status(), 404);
    }
    assert_eq!(
        ui_response(
            &Request::post("stackpier://localhost/")
                .body(Vec::new())
                .unwrap()
        )
        .status(),
        404
    );
}

#[cfg(not(feature = "native"))]
fn main() -> Result<()> {
    let result = run();
    #[cfg(windows)]
    if let Err(error) = &result {
        if check_ui() {
            return result;
        }
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let msg: Vec<_> =
            format!("栈桥无法启动。请检查 WebView2 运行时和用户目录权限。\n\n{error:#}")
                .encode_utf16()
                .chain([0])
                .collect();
        let title: Vec<_> = "栈桥-StackPier".encode_utf16().chain([0]).collect();
        // Both NUL-terminated strings live through the synchronous dialog.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                msg.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    result
}
#[cfg(windows)]
#[cfg(not(feature = "native"))]
fn check_ui() -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-ui"))
}

#[cfg(not(feature = "native"))]
fn run() -> Result<()> {
    let events = EventLoopBuilder::<Message>::with_user_event().build();
    let preferences =
        Preferences::load(&config_file()?.with_file_name("preferences.json")).unwrap_or_default();
    let mut agent = agent::Agent::load();
    if let Ok(a) = &mut agent {
        a.language(preferences.english());
    }
    #[cfg(target_os = "macos")]
    menu::install(preferences);
    let proxy = events.create_proxy();
    let channel = proxy.clone();
    let builder = WindowBuilder::new();
    #[cfg(windows)]
    let builder = {
        use tao::{platform::windows::IconExtWindows, window::Icon};
        builder.with_window_icon(Icon::from_resource(1, None).ok())
    };
    let window = builder
        .with_title("栈桥-StackPier")
        .with_inner_size(LogicalSize::new(1360, 840))
        .with_min_inner_size(LogicalSize::new(1040, 670))
        .build(&events)?;
    #[cfg(windows)]
    let mut context = {
        let data = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("找不到本地应用目录")?)
            .join("StackPier")
            .join("WebView2");
        std::fs::create_dir_all(&data)?;
        wry::WebContext::new(Some(data))
    };
    #[cfg(windows)]
    let web = {
        use wry::WebViewBuilderExtWindows;
        WebViewBuilder::new_with_web_context(&mut context)
            .with_https_scheme(true)
            .with_custom_protocol("stackpier".into(), |_, request| ui_response(&request))
            .with_url("stackpier://localhost/")
            .with_navigation_handler(|url| url == UI_ORIGIN)
            // Avoid a blank compositor surface on remote desktops and older drivers.
            .with_additional_browser_args("--disable-gpu")
    };
    #[cfg(not(windows))]
    let web = WebViewBuilder::new()
        .with_html(html())
        .with_navigation_handler(|url| url == "about:blank");
    let view = web
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            #[cfg(windows)]
            if req.uri() != UI_ORIGIN {
                return;
            }
            let _ = channel.send_event(Message::Request(req.into_body()));
        })
        .build(&window)?;
    let mut app = App {
        #[cfg(windows)]
        startup_deadline: Some(std::time::Instant::now() + std::time::Duration::from_secs(25)),
        view,
        proxy,
        book: Book::load(),
        sessions: BTreeMap::new(),
        agent,
        preferences,
        id: 0,
        runtime: tokio::runtime::Runtime::new()?,
    };
    #[cfg(windows)]
    let diagnostic = check_ui();
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _ = &window;
        #[cfg(windows)]
        if let Some(deadline) = app.startup_deadline {
            if std::time::Instant::now() >= deadline {
                app.startup_deadline = None;
                if diagnostic {
                    *flow = ControlFlow::ExitWithCode(20);
                    return;
                }
                rfd::MessageDialog::new()
                    .set_title("栈桥-StackPier")
                    .set_level(rfd::MessageLevel::Error)
                    .set_description(app.preferences.label(
                        "界面加载超时。请修复或更新 Microsoft Edge WebView2 运行时，然后重试。",
                        "The interface did not load. Repair or update Microsoft Edge WebView2 Runtime and try again.",
                    )).show();
                *flow = ControlFlow::Exit;
                return;
            }
            *flow = ControlFlow::WaitUntil(deadline);
        }
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                app.sessions.clear();
                #[cfg(windows)]
                if diagnostic {
                    *flow = ControlFlow::ExitWithCode(21);
                    return;
                }
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(msg) => {
                let (id, action) = match &msg {
                    Message::Request(text) => {
                        let data: Value = serde_json::from_str(text).unwrap_or_default();
                        (data["id"].clone(), data["action"].clone())
                    }
                    _ => (Value::Null, Value::Null),
                };
                #[cfg(windows)]
                if diagnostic && action == "uiCheck" {
                    *flow = ControlFlow::ExitWithCode(if id == 0 { 0 } else { 22 });
                    return;
                }
                if let Err(e) = app.handle(msg) {
                    app.send(
                        json!({"type":"error","id":id,"action":action,"message":format!("{e:#}")}),
                    );
                }
                #[cfg(windows)]
                if diagnostic && action == "init" {
                    // Run inside the shipping WebView after its normal preferences reply.
                    app.startup_deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(10));
                    if app.view.evaluate_script(include_str!("../tests/check-ui.js")).is_err() {
                        *flow = ControlFlow::ExitWithCode(23);
                    }
                }
            }
            _ => (),
        }
    })
}

#[cfg(test)]
mod loopback;

#[cfg(feature = "native")]
fn main() -> Result<()> {
    native::run()
}
