use super::*;
use serde_json::json;
#[test]
fn native_layout() -> Result<()> {
    let ctx = Context::default();
    let (tx, rx) = mpsc::channel();
    let core = App {
        proxy: EventLoopProxy(tx, ctx.clone()),
        replies: Default::default(),
        book: Ok(Book::default()),
        preferences: Default::default(),
        sessions: BTreeMap::new(),
        agent: Ok(agent::Agent::default()),
        id: 0,
        runtime: tokio::runtime::Runtime::new()?,
    };
    let mut d = Desktop::setup(&ctx, core, rx)?;

    let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();

    for step in 0..12 {
        if step == 1 {
            let profile = Profile {
                name: "应用服务器".into(),
                host: "app.local".into(),
                user: "deploy".into(),
                port: 22,
                protocol: "ssh".into(),
                key: String::new(),
                login_pin: None,
            };
            d.core.sessions.insert(
                1,
                crate::Session {
                    online: true,
                    identity: profile.id(),
                    profile: profile.clone(),
                    stats: None,
                    save: false,
                    ui: crate::Ui {
                        dispatch: std::sync::Arc::new(|_| {}),
                        id: 1,
                        cancel: Default::default(),
                    },
                    process_snapshot: None,
                    process_query: Default::default(),
                    pending_password: None,
                    sender: sender.clone(),
                    trust: None,
                    task: d.core.runtime.spawn(async {}),
                },
            );
            let mut pane = Pane::new(profile);
            pane.term.focus = true;
            pane.term.process(b"Ubuntu Linux 24.04\r\n\x1b[32mdeploy@app\x1b[0m:~$ ls\r\napp    docs   tests\r\ndeploy@app:~$ ");
            for i in 0..40 {
                pane.history.push_back(json!({"cpu":(i*47)%80,"mem":4_200_000 + i*13_000 + (i*37)%71*2000,"memTotal":16_777_216,"disk":512,"diskTotal":1024,"rx":i*2500,"tx":1500,"cores":{"0":25,"1":41},"system":"Linux","load":"0.56","uptime":672412}));
            }
            pane.entries = vec![
                json!({"name":"docs","dir":true}),
                json!({"name":"部署说明-v2.md","size":4815}),
            ];
            pane.path = "/home/deploy".into();
            pane.location = pane.path.clone();
            d.panes.insert(1, pane);
            d.active = Some(1);
            d.ai.ids = vec![1];
            d.ai.chat = json!({"turns":[{"question":"检查服务器的系统版本","answer":"## 结论\n当前主机运行 **Linux**，内核版本为 `6.8.0-155-generic`。仅凭内核版本还不能确定发行版。\n\n## 观测事实\n\n| 项目 | 值 | 来源与时效 |\n|---|---|---|\n| 内核与主机 | `Linux app 6.8.0-155-generic` | metrics.system · 1 秒前 |\n| 运行时长 | 672,412 秒，约 7.8 天 | metrics.uptime |\n| 内存 | 已用 **4.6 GiB** / 总计 33.3 GiB | metrics.mem，单位换算 |\n\n- 根分区位于 `/dev/mapper/ubuntu--vg-ubuntu--lv`。\n- 请核对发行版信息。\n\n```sh\ncat /etc/os-release\n```"}]});
        }
        if (2..9).contains(&step) {
            d.modal = Some(Dialog::Monitor);
            d.monitor.tab = step - 2
        }
        if step == 9 {
            d.modal = Some(Dialog::Settings)
        }
        if step == 10 {
            d.ai.expanded = true;
            d.ai.chat["turns"].as_array_mut().unwrap().push(json!({
                "question":"内存占用了多少？",
                "answer":"已用 **4.6 GiB**，总计 33.3 GiB，当前使用率约为 **13.8%**。"
            }));
            d.modal = None
        }
        if step == 11 {
            d.ai.expanded = false;
            d.ai.chat["turns"][0]["answer"] = json!(
                "## 观测事实\n\n| 服务器 | 状态 | 路径 | CPU | 内存 | 运行时间 |\n|---|---|---|---|---|---|\n| alpha | 正常 | /a/very/long/path/with/nested/directories | 3% | 43% | 5h |"
            );
        }
        let [w, h] = if step == 10 {
            [1160, 872]
        } else if step == 11 {
            [1050, 680]
        } else {
            [1300, 800]
        };
        for pass in 0..4 {
            let out = ctx.run(
                RawInput {
                    events: if step == 1 && pass == 3 {
                        vec![Event::Text("echo hello".into())]
                    } else {
                        vec![]
                    },
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w as _, h as _))),
                    time: Some((step * 5 + pass) as f64),
                    ..Default::default()
                },
                |ctx| d.draw(ctx),
            );
            let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
            assert!(!meshes.is_empty());
        }
    }
    let mut typed = String::new();
    while let Ok(cmd) = commands.try_recv() {
        if let crate::Command::Input(data) = cmd {
            typed.push_str(&data)
        }
    }
    assert_eq!(typed, "echo hello");
    assert!(d.notice.is_none());
    Ok(())
}

#[test]
fn interface_text_shares_a_baseline() {
    let ctx = Context::default();
    fonts(&ctx);
    let _ = ctx.run(Default::default(), |ctx| {
        for px in [10., 11., 11.5, 12., 13., 14., 15., 16., 17., 18., 20.] {
            let mut baseline = None;
            for text in [
                "内存",
                "已用 4.6 GB / 总量 33.3 GB",
                "CPU 核心 2",
                "13.8%",
                "应用服务器01.log",
            ] {
                let line =
                    ctx.fonts(|f| f.layout_no_wrap(text.to_owned(), FontId::proportional(px), INK));
                for glyph in &line.rows[0].glyphs {
                    let y = glyph.pos.y - line.size().y / 2.;
                    assert_eq!(*baseline.get_or_insert(y), y, "{text} at {px}px");
                }
            }
        }
    });
}
