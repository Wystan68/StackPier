//! Render CommonMark as native blocks. Remote URLs and raw HTML are never opened.
use super::*;
use egui::text::LayoutJob;
use pulldown_cmark::{CodeBlockKind, Event as E, Options, Parser, Tag, TagEnd};

pub(super) fn bold() -> FontFamily {
    FontFamily::Name("chat-strong".into())
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<LayoutJob>>,
}
#[derive(Default)]
struct Line {
    job: LayoutJob,
    heading: u8,
    marker: String,
    quote: bool,
    strong: bool,
    italic: bool,
}
impl Line {
    fn append(&mut self, s: &str, base: f32, code: bool, header: bool) {
        let title = self.heading > 0;
        let strong = title || self.strong || header;
        let px = if title {
            base + [0., 7., 5., 3., 2., 1., 0.][self.heading as usize]
        } else {
            base
        };
        // Inline code shares the paragraph's metrics. Only fenced code uses a monospace face.
        let family = if strong {
            bold()
        } else {
            FontFamily::Proportional
        };
        let fmt = TextFormat {
            font_id: FontId::new(px, family),
            line_height: Some((px.max(base) * 1.6).ceil()),
            valign: Align::Center,
            italics: self.italic,
            color: if code {
                Color32::from_rgb(25, 84, 155)
            } else if strong {
                Color32::from_rgb(14, 32, 57)
            } else if self.quote {
                MUTED
            } else {
                Color32::from_rgb(46, 63, 84)
            },
            ..Default::default()
        };
        self.job.append(s, 0., fmt);
    }
    fn flush(&mut self, ui: &mut Ui, depth: usize) {
        if self.job.text.is_empty() {
            return;
        }
        let job = std::mem::take(&mut self.job);
        let marker = std::mem::take(&mut self.marker);
        let job_size = job.sections[0].format.font_id.size;
        if self.heading > 0 {
            ui.add_space(3.);
        }
        if depth > 0 || self.quote {
            let start = ui.next_widget_position();
            let width = if self.quote {
                12.
            } else {
                (depth as f32 * 22.).min(ui.available_width() / 3.)
            };
            let response = Frame::new()
                .inner_margin(Margin {
                    left: width as i8,
                    ..Default::default()
                })
                .show(ui, |ui| ui.add(Label::new(job).wrap().selectable(true)))
                .response;
            if self.quote {
                ui.painter()
                    .vline(start.x + 2., response.rect.y_range(), (3., LINE));
            }
            if !marker.is_empty() {
                ui.painter().text(
                    start + vec2(width - 6., 0.),
                    Align2::RIGHT_TOP,
                    marker,
                    FontId::proportional(job_size),
                    BLUE,
                );
            }
        } else {
            ui.add(Label::new(job).wrap().selectable(true));
        }
        self.heading = 0;
    }
}
impl Table {
    fn show(self, ui: &mut Ui) {
        let n = self.rows.first().map_or(0, Vec::len);
        if n == 0 {
            return;
        }
        ui.add_space(3.);
        let available = ui.available_width() - 4.;
        let mut weights = vec![0f32; n];
        for row in &self.rows {
            for (width, job) in weights.iter_mut().zip(row) {
                let len = job
                    .text
                    .chars()
                    .map(|c| if c.is_ascii() { 7.5 } else { 14. })
                    .sum::<f32>();
                *width = width.max(len.clamp(70., 340.));
            }
        }
        let total = weights.iter().sum::<f32>();
        let min = (available / n as f32 * 0.55).clamp(94., 160.);
        let extra = (available - min * n as f32).max(0.);
        let widths = weights
            .iter()
            .map(|w| min + extra * w / total)
            .collect::<Vec<_>>();
        let width = widths.iter().sum::<f32>();
        ScrollArea::horizontal()
            .id_salt(ui.next_auto_id())
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let start = ui.next_widget_position();
                for (i, row) in self.rows.into_iter().enumerate() {
                    let bg = ui.painter().add(Shape::Noop);
                    let top = ui.next_widget_position();
                    let mut height = 32.;
                    let mut x = top.x;
                    for (cell, &w) in row.into_iter().zip(&widths) {
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .max_rect(Rect::from_min_size(
                                    pos2((x + 10.).round(), top.y.round() + 9.),
                                    vec2(w - 20., 0.),
                                ))
                                .layout(Layout::top_down(Align::Min)),
                        );
                        let label = child.add(Label::new(cell).wrap().selectable(true));
                        height = f32::max(height, label.rect.height() + 10.);
                        x += w;
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    let fill = if i == 0 {
                        Color32::from_rgb(232, 239, 249)
                    } else if i % 2 == 0 {
                        Color32::from_rgb(247, 249, 253)
                    } else {
                        WHITE
                    };
                    ui.painter().set(bg, Shape::rect_filled(r, 0, fill));
                    ui.painter().hline(r.x_range(), r.bottom(), (1., LINE));
                }
                let end = ui.next_widget_position().y;
                let mut x = start.x;
                for w in widths {
                    ui.painter().vline(x, start.y..=end, (1., LINE));
                    x += w;
                }
                ui.painter().vline(x, start.y..=end, (1., LINE));
            });
        ui.add_space(5.);
    }
}

pub(super) fn show(ui: &mut Ui, text: &str, p: Preferences) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        let base = p.font_size as f32 + 1.;
        let mut line = Line::default();
        let mut lists = vec![];
        let mut table = None::<Table>;
        let mut block = None::<(String, String)>;
        for e in Parser::new_ext(text, Options::ENABLE_TABLES) {
            match e {
                E::Start(Tag::Heading { level, .. }) => line.heading = level as u8,
                E::Start(Tag::Strong) => line.strong = true,
                E::End(TagEnd::Strong) => line.strong = false,
                E::Start(Tag::Emphasis) => line.italic = true,
                E::End(TagEnd::Emphasis) => line.italic = false,
                E::Start(Tag::BlockQuote(_)) => line.quote = true,
                E::End(TagEnd::BlockQuote(_)) => line.quote = false,
                E::Start(Tag::List(start)) => {
                    line.flush(ui, lists.len());
                    lists.push(start);
                }
                E::End(TagEnd::List(_)) => {
                    lists.pop();
                }
                E::Start(Tag::Item) => {
                    line.marker = match lists.last_mut() {
                        Some(Some(n)) => {
                            let label = format!("{n}.");
                            *n = n.saturating_add(1);
                            label
                        }
                        _ => "•".into(),
                    };
                }
                E::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => {
                    line.flush(ui, lists.len())
                }
                E::Start(Tag::Table(_)) => table = Some(Table::default()),
                E::Start(Tag::TableHead | Tag::TableRow) => {
                    if let Some(t) = &mut table {
                        t.rows.push(vec![])
                    }
                }
                E::End(TagEnd::TableCell) => {
                    if let Some(row) = table.as_mut().and_then(|t| t.rows.last_mut()) {
                        row.push(std::mem::take(&mut line.job));
                    }
                }
                E::End(TagEnd::Table) => {
                    if let Some(t) = table.take() {
                        t.show(ui)
                    }
                }
                E::Start(Tag::CodeBlock(kind)) => {
                    let lang = if let CodeBlockKind::Fenced(s) = kind {
                        s.to_string()
                    } else {
                        String::new()
                    };
                    block = Some((lang, String::new()));
                }
                E::End(TagEnd::CodeBlock) => {
                    if let Some((lang, code)) = block.take() {
                        Frame::new()
                            .fill(Color32::from_rgb(230, 237, 246))
                            .inner_margin(10)
                            .corner_radius(7)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if ui.small_button(p.label("复制代码", "Copy code")).clicked()
                                    {
                                        ui.ctx().copy_text(code.trim_end_matches('\n').to_owned());
                                    }
                                    ui.add(Label::new(small(lang)).truncate());
                                });
                                ScrollArea::horizontal().id_salt(ui.next_auto_id()).show(
                                    ui,
                                    |ui| {
                                        ui.add(
                                            Label::new(
                                                RichText::new(code.trim_end_matches('\n'))
                                                    .monospace()
                                                    .size(base - 1.),
                                            )
                                            .extend()
                                            .selectable(true),
                                        );
                                    },
                                );
                            });
                    }
                }
                E::Text(s) => {
                    if let Some((_, code)) = &mut block {
                        code.push_str(&s)
                    } else {
                        let header = table.as_ref().is_some_and(|t| t.rows.len() == 1);
                        line.append(&s, base, false, header)
                    }
                }
                E::Code(s) => line.append(&s, base, true, false),
                E::HardBreak | E::SoftBreak => line.append("\n", base, false, false),
                E::Rule => {
                    ui.separator();
                }
                _ => (),
            }
        }
        line.flush(ui, 0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_text_has_one_baseline() {
        let ctx = Context::default();
        super::super::fonts(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            for px in 12..=18 {
                let mut line = Line::default();
                for (s, strong, code) in [
                    ("内存已用 ", false, false),
                    ("4.6 GiB", true, false),
                    (" / 33.3 GiB，内核 ", false, false),
                    ("6.8.0-155", false, true),
                    (" 正常", false, false),
                ] {
                    line.strong = strong;
                    line.append(s, px as f32, code, false);
                }
                let galley = ctx.fonts(|f| f.layout_job(line.job));
                let glyphs = &galley.rows[0].glyphs;
                for g in glyphs {
                    assert_eq!(g.pos.y, glyphs[0].pos.y, "{} at {}px", g.chr, px);
                }
            }
        });
    }
}
