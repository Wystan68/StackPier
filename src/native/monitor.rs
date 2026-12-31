use super::*;
use crate::inventory::Panel;

#[derive(Default)]
pub(super) struct Monitor {
    pub(super) tab: usize,
    filter: String,
    page: usize,
    sort: String,
    ascending: bool,
    next: Option<Instant>,
}
const METRICS: [(&str, Color32); 5] = [
    ("cpu", BLUE),
    ("mem", Color32::from_rgb(131, 84, 212)),
    ("disk", GREEN),
    ("rx", BLUE),
    ("tx", Color32::from_rgb(212, 124, 29)),
];
fn sample(v: &Value, key: &str) -> Option<f64> {
    let n = v[key].as_f64()?;
    match key {
        "disk" | "mem" => Some(n * 100. / v[format!("{key}Total")].as_f64()?.max(1.)),
        _ => Some(n),
    }
}
fn metric(key: &str, n: Option<f64>) -> String {
    match n {
        None => "—".into(),
        Some(x) if matches!(key, "rx" | "tx") => format!("{}/s", size(x)),
        Some(x) => format!("{x:.1}%"),
    }
}
fn graph(ui: &Ui, r: Rect, line: Color32, points: &[Option<f64>], max: f64) {
    let mut prev = None;
    let step = r.width() / 39.;
    for (i, v) in points.iter().enumerate() {
        let Some(y) = v else {
            prev = None;
            continue;
        };
        let point = pos2(
            r.right() - step * (points.len() - 1 - i) as f32,
            r.bottom() - r.height() * (*y / max).clamp(0., 1.) as f32,
        );
        if let Some(a) = prev {
            ui.painter().line_segment([a, point], (1.7, line));
        }
        prev = Some(point);
    }
    if let Some(last) = prev {
        ui.painter().circle_filled(last, 2.5, line);
    }
}
fn limit(key: &str, values: &[Option<f64>]) -> f64 {
    if matches!(key, "rx" | "tx") {
        values.iter().flatten().copied().fold(1., f64::max)
    } else {
        100.
    }
}
fn chart(ui: &mut Ui, title: &str, key: &str, color: Color32, data: Vec<Option<f64>>, height: f32) {
    Frame::new()
        .fill(Color32::from_rgb(246, 249, 253))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(title);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.colored_label(color, metric(key, data.last().copied().flatten()));
                });
            });
            let (r, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            for y in [0., 0.5, 1.] {
                let y = r.top() + r.height() * y;
                ui.painter()
                    .line_segment([pos2(r.left(), y), pos2(r.right(), y)], (1., LINE));
            }
            graph(ui, r, color, &data, limit(key, &data));
            if let Some(pos) = response.hover_pos() {
                let ago = ((r.right() - pos.x) * 39. / r.width()).round() as usize;
                if ago < data.len() {
                    ui.painter().vline(pos.x, r.y_range(), (1., MUTED));
                    response.on_hover_text(metric(key, data[data.len() - 1 - ago]));
                }
            }
        });
}
impl Desktop {
    pub(super) fn mini(&mut self, ui: &mut Ui, id: u64) {
        let p = self.prefs;
        let pane = &self.panes[&id];
        ui.separator();
        let mut open = None;
        if ui
            .link(RichText::new(p.label("运行状态  ↗", "Server stats  ↗")).strong())
            .clicked()
        {
            open = Some(0)
        }
        for (i, (key, color)) in METRICS.iter().enumerate() {
            let values: Vec<_> = pane.history.iter().map(|d| sample(d, key)).collect();
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 23.), Sense::click());
            let label = [
                "CPU",
                p.label("内存", "RAM"),
                p.label("磁盘", "Disk"),
                p.label("↓ 下行", "↓ RX"),
                p.label("↑ 上行", "↑ TX"),
            ][i];
            ui.painter().text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(12.),
                INK,
            );
            let r = Rect::from_min_max(rect.min + vec2(46., 2.), rect.max - vec2(80., 2.));
            graph(ui, r, *color, &values, limit(key, &values));
            let cur = if pane.stats_error.is_empty() {
                metric(key, values.last().copied().flatten())
            } else {
                "—".into()
            };
            ui.painter().text(
                rect.right_center(),
                Align2::RIGHT_CENTER,
                cur,
                FontId::proportional(12.),
                *color,
            );
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                open = Some([1, 2, 3, 5, 5][i])
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 6.;
            for (tab, name) in [
                (3, p.label("挂载", "Disk")),
                (4, "Docker"),
                (6, p.label("进程", "Tasks")),
            ] {
                if ui.button(name).clicked() {
                    open = Some(tab)
                }
            }
        });
        if let Some(tab) = open {
            self.monitor = Monitor {
                tab,
                ..Default::default()
            };
            self.modal = Some(Dialog::Monitor)
        }
    }
    pub(super) fn monitor_view(&mut self, ui: &mut Ui) -> bool {
        let Some(id) = self.active else { return true };
        let p = self.prefs;
        let mut close = false;
        let tabs = [
            p.label("概览", "Overview"),
            p.label("CPU 核心", "CPU cores"),
            p.label("内存", "Memory"),
            p.label("磁盘挂载", "Mounts"),
            "Docker",
            p.label("网络", "Network"),
            p.label("进程", "Processes"),
        ];
        ui.horizontal(|ui| {
            ui.heading(p.label("运行状态", "Server stats"));
            ui.label(
                RichText::new(self.panes[&id].profile.address())
                    .heading()
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("×").clicked()
            });
        });
        ui.horizontal_wrapped(|ui| {
            for (i, name) in tabs.iter().enumerate() {
                if ui.selectable_label(self.monitor.tab == i, *name).clicked() {
                    self.monitor = Monitor {
                        tab: i,
                        ..Default::default()
                    };
                }
            }
        });
        ui.separator();
        let t = self.monitor.tab;
        let mut query = false;
        if matches!(t, 3 | 4 | 6) {
            let mut timer = self.monitor.next;
            ui.horizontal(|ui| {
                query = ui
                    .add(
                        TextEdit::singleline(&mut self.monitor.filter)
                            .desired_width(285.)
                            .hint_text(if t == 6 {
                                p.label("搜索全部进程、用户或 PID", "All processes, users or PID")
                            } else {
                                p.label("搜索", "Filter")
                            }),
                    )
                    .changed();
                if query {
                    self.monitor.page = 0
                }
                if ui.button(p.label("刷新", "Refresh")).clicked() {
                    timer = None
                }
                if t == 6 {
                    let d = &self.panes[&id]
                        .inventory
                        .get("processes")
                        .unwrap_or(&Value::Null)["data"];
                    if let Some(total) = d["total"].as_u64() {
                        ui.label(if self.monitor.filter.trim().is_empty() {
                            format!("{} {} / {total}", p.label("前", "Top"), total.min(30))
                        } else {
                            format!("{} / {total}", d["matches"])
                        });
                        let pages = d["pages"].as_u64().unwrap_or(1) as usize;
                        if pages > 1 {
                            if ui
                                .add_enabled(self.monitor.page > 0, Button::new("‹"))
                                .clicked()
                            {
                                self.monitor.page -= 1;
                                query = true;
                            }
                            ui.label(format!("{} / {pages}", self.monitor.page + 1));
                            if ui
                                .add_enabled(self.monitor.page + 1 < pages, Button::new("›"))
                                .clicked()
                            {
                                self.monitor.page += 1;
                                query = true;
                            }
                        }
                    }
                }
            });
            if timer.is_none_or(|time| time <= Instant::now()) {
                if t == 6 {
                    self.process_query(id)
                }
                let panel = match t {
                    3 => Panel::Mounts,
                    4 => Panel::Docker,
                    _ => Panel::Processes,
                };
                self.send(id, Request::Inspect { panel });
                self.monitor.next =
                    Some(Instant::now() + Duration::from_secs(if t == 6 { 5 } else { 10 }));
            }
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let pane = &self.panes[&id];
        let data = pane.history.back().unwrap_or(&Value::Null);
        let height = (ui.ctx().screen_rect().height() - 246.).clamp(290., 535.);
        ScrollArea::both()
            .id_salt(("monitor", id, t, &self.monitor.filter))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if matches!(t, 0 | 1 | 2 | 5) {
                    if !pane.stats_error.is_empty() {
                        ui.colored_label(Color32::DARK_RED, &pane.stats_error);
                        return;
                    }
                    if data.is_null() {
                        ui.spinner();
                        return;
                    }
                    ui.label(small(format!(
                        "{}    ·    {} {}    ·    {} {}    ·    {} / 40",
                        val(&data["system"]),
                        p.label("负载", "Load"),
                        val(&data["load"]),
                        p.label("已运行", "Uptime"),
                        data["uptime"].as_u64().map_or_else(
                            || "—".to_owned(),
                            |s| format!("{} h {} min", s / 3600, s / 60 % 60)
                        ),
                        pane.history.len()
                    )));
                }
                let plot = |ui: &mut Ui, i: usize, label: &str, h: f32| {
                    let (key, color) = METRICS[i];
                    chart(
                        ui,
                        label,
                        key,
                        color,
                        pane.history.iter().map(|v| sample(v, key)).collect(),
                        h,
                    );
                };
                match t {
                    0 => {
                        ui.columns(2, |col| {
                            plot(&mut col[0], 0, "CPU", 110.);
                            plot(&mut col[1], 1, tabs[2], 110.);
                        });
                        ui.columns(3, |col| {
                            plot(&mut col[0], 2, p.label("根分区", "Root disk"), 90.);
                            plot(&mut col[1], 3, p.label("下行", "Download"), 90.);
                            plot(&mut col[2], 4, p.label("上行", "Upload"), 90.);
                        });
                    }
                    1 => {
                        let mut keys: Vec<_> = data["cores"]
                            .as_object()
                            .into_iter()
                            .flat_map(|v| v.keys())
                            .collect();
                        keys.sort_by_key(|k| k.parse::<usize>().unwrap_or_default());
                        for row in keys.chunks(4) {
                            ui.columns(4, |col| {
                                for (i, k) in row.iter().enumerate() {
                                    chart(
                                        &mut col[i],
                                        &format!("CPU {k}"),
                                        "cpu",
                                        BLUE,
                                        pane.history
                                            .iter()
                                            .map(|v| v["cores"][*k].as_f64())
                                            .collect(),
                                        60.,
                                    );
                                }
                            });
                        }
                    }
                    2 => {
                        let used = data["mem"].as_f64().unwrap_or(0.) * 1024.;
                        let total = data["memTotal"].as_f64().unwrap_or(0.) * 1024.;
                        ui.strong(format!(
                            "{} {}      {} {}      {} {}",
                            p.label("已用", "Used"),
                            size(used),
                            p.label("可用", "Available"),
                            size(total - used),
                            p.label("总量", "Total"),
                            size(total)
                        ));
                        plot(
                            ui,
                            1,
                            p.label("内存使用趋势", "Memory usage"),
                            height - 145.,
                        );
                    }
                    _ => {
                        let (key, columns): (&str, &[(&str, &str)]) = match t {
                            3 => (
                                "mounts",
                                &[
                                    ("path", tabs[3]),
                                    ("device", p.label("设备", "Device")),
                                    ("kind", p.label("类型", "Type")),
                                    ("total", p.label("总量", "Total")),
                                    ("used", p.label("已用", "Used")),
                                    ("free", p.label("可用", "Free")),
                                    ("percent", "%"),
                                ],
                            ),
                            4 => (
                                "docker",
                                &[
                                    ("name", p.label("容器", "Container")),
                                    ("state", p.label("状态", "State")),
                                    ("image", p.label("镜像", "Image")),
                                    ("status", p.label("运行情况", "Status")),
                                    ("ports", p.label("端口", "Ports")),
                                    ("id", "ID"),
                                ],
                            ),
                            5 => {
                                ui.columns(2, |col| {
                                    plot(&mut col[0], 3, p.label("下行", "Download"), 65.);
                                    plot(&mut col[1], 4, p.label("上行", "Upload"), 65.);
                                });
                                (
                                    "network",
                                    &[
                                        ("name", p.label("网卡", "Interface")),
                                        ("rx", "↓ /s"),
                                        ("tx", "↑ /s"),
                                        ("received", p.label("累计接收", "Received")),
                                        ("sent", p.label("累计发送", "Sent")),
                                    ],
                                )
                            }
                            _ => (
                                "processes",
                                &[
                                    ("pid", "PID"),
                                    ("name", p.label("进程名", "Name")),
                                    ("user", p.label("用户", "User")),
                                    ("state", p.label("状态", "State")),
                                    ("cpu", "CPU %"),
                                    ("mem", "RAM %"),
                                    ("rss", "RSS"),
                                    ("elapsed", p.label("已运行", "Elapsed")),
                                ],
                            ),
                        };
                        let reply = pane.inventory.get(key).unwrap_or(&Value::Null);
                        if let Some(e) = reply["error"].as_str() {
                            ui.label(e);
                            return;
                        }
                        let Some(rows) = (if t == 5 {
                            &data["interfaces"]
                        } else {
                            &reply["data"]["rows"]
                        })
                        .as_array() else {
                            ui.spinner();
                            return;
                        };
                        if reply["data"]["partial"] == true {
                            ui.label(p.label("仅显示部分记录", "Partial results"));
                        }
                        let mut rows: Vec<_> = rows
                            .iter()
                            .filter(|r| {
                                t == 6
                                    || self.monitor.filter.is_empty()
                                    || r.to_string()
                                        .to_lowercase()
                                        .contains(&self.monitor.filter.to_lowercase())
                            })
                            .collect();
                        let sort = &self.monitor.sort;
                        if t != 6 && !sort.is_empty() {
                            rows.sort_by(|a, b| {
                                let (a, b) = (&a[sort], &b[sort]);
                                let ord = match (a.as_f64(), b.as_f64()) {
                                    (Some(a), Some(b)) => a.total_cmp(&b),
                                    _ => val(a).cmp(val(b)),
                                };
                                if self.monitor.ascending {
                                    ord
                                } else {
                                    ord.reverse()
                                }
                            });
                        }
                        if rows.is_empty() {
                            ui.label(p.label("暂无记录", "No records"));
                        }
                        let font = TextStyle::Body.resolve(ui.style());
                        let row_height = ui.text_style_height(&TextStyle::Body).max(22.);
                        Grid::new(key)
                            .striped(true)
                            .spacing([14., 9.])
                            .show(ui, |ui| {
                                for &(k, name) in columns {
                                    let m = &mut self.monitor;
                                    let sorted =
                                        m.sort == k || (t == 6 && m.sort.is_empty() && k == "cpu");
                                    let arrow = if sorted {
                                        if m.ascending { " ↑" } else { " ↓" }
                                    } else {
                                        ""
                                    };
                                    if ui.link(format!("{name}{arrow}")).clicked() {
                                        m.ascending = if sorted {
                                            !m.ascending
                                        } else {
                                            !matches!(
                                                k,
                                                "cpu"
                                                    | "mem"
                                                    | "rss"
                                                    | "percent"
                                                    | "total"
                                                    | "used"
                                                    | "free"
                                            )
                                        };
                                        m.sort = k.into();
                                        m.page = 0;
                                        query = true;
                                    }
                                }
                                ui.end_row();
                                for r in rows {
                                    for &(k, _) in columns {
                                        let v = &r[k];
                                        let n = v.as_f64().unwrap_or_default();
                                        let text = match k {
                                            _ if v.is_null() => "—".into(),
                                            "total" | "used" | "free" | "rss" => size(n * 1024.),
                                            "rx" | "tx" | "sent" | "received" => size(n),
                                            _ if v.is_string() => val(v).to_owned(),
                                            _ => v.to_string(),
                                        };
                                        let width = ui
                                            .painter()
                                            .layout_no_wrap(text.clone(), font.clone(), INK)
                                            .size()
                                            .x;
                                        ui.add_sized(
                                            [(width.ceil() + 2.).clamp(36., 216.), row_height],
                                            Label::new(&text).truncate(),
                                        )
                                        .on_hover_text(&text);
                                    }
                                    ui.end_row();
                                }
                            });
                    }
                }
            });
        if query && t == 6 {
            self.process_query(id)
        }
        ui.label(small(if t == 6 {
            p.label(
                "每 5 秒刷新 · CPU 为进程存续期平均值",
                "5 s refresh · CPU averaged over process lifetime",
            )
        } else {
            p.label(
                "趋势图显示最近 40 次采样，约每 3 秒采集一次",
                "Charts show up to 40 samples, about every 3 seconds",
            )
        }));
        close
    }
    fn process_query(&mut self, id: u64) {
        let m = &self.monitor;
        self.send(
            id,
            Request::ProcessView {
                query: crate::processes::Query {
                    needle: m.filter.clone(),
                    sort: m.sort.clone(),
                    ascending: m.ascending,
                    page: m.page,
                },
            },
        );
    }
}
