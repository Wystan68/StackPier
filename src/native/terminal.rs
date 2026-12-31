use super::*;
const BG: Color32 = Color32::from_rgb(19, 30, 47);
const FG: Color32 = Color32::from_rgb(224, 233, 245);
type Cell = (u16, u16);
// Answer fixed VT status queries from interactive editors, never arbitrary text.
#[derive(Default)]
struct Reports(String);
impl vt100::Callbacks for Reports {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if first.is_some() || self.0.len() > 1024 {
            return;
        }
        match (c, params) {
            ('n', [[6]]) => {
                let (y, x) = screen.cursor_position();
                self.0.push_str(&format!("\x1b[{};{}R", y + 1, x + 1));
            }
            ('n', [[5]]) => self.0.push_str("\x1b[0n"),
            ('c', [] | [[0]]) => self.0.push_str("\x1b[?1;2c"),
            _ => (),
        }
    }
}
pub(super) struct Terminal {
    parser: vt100::Parser<Reports>,
    pub focus: bool,
    selection: Option<(Cell, Cell)>,
    composition: String,
    offset: f32,
}
impl Default for Terminal {
    fn default() -> Self {
        Self {
            parser: vt100::Parser::new_with_callbacks(26, 100, 5000, Reports::default()),
            focus: false,
            selection: None,
            composition: String::new(),
            offset: 0.,
        }
    }
}
fn color(c: vt100::Color, default: Color32) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) if i < 16 => {
            let [r, g, b] = [
                [19, 30, 47],
                [240, 111, 119],
                [91, 212, 157],
                [245, 202, 111],
                [98, 163, 252],
                [197, 151, 247],
                [95, 207, 223],
                [215, 225, 238],
                [124, 145, 170],
                [255, 146, 154],
                [122, 239, 176],
                [255, 225, 148],
                [142, 189, 255],
                [216, 181, 255],
                [125, 234, 243],
                [255, 255, 255],
            ][i as usize];
            Color32::from_rgb(r, g, b)
        }
        vt100::Color::Idx(i) if i >= 232 => Color32::from_gray(8 + (i - 232) * 10),
        vt100::Color::Idx(i) => {
            let n = i - 16;
            let rgb = |x: u8| if x == 0 { 0 } else { 55 + 40 * x };
            Color32::from_rgb(rgb(n / 36), rgb(n / 6 % 6), rgb(n % 6))
        }
    }
}
fn sequence(k: Key, m: Modifiers, app: bool) -> String {
    if m.ctrl && !m.mac_cmd {
        if k == Key::Space {
            return "\0".into();
        }
        let code = k.name().as_bytes();
        if code.len() == 1 && code[0].is_ascii_uppercase() {
            return char::from(code[0] - 64).to_string();
        }
    }
    let prefix = if app { "\x1bO" } else { "\x1b[" };
    match k {
        Key::ArrowUp => return format!("{prefix}A"),
        Key::ArrowDown => return format!("{prefix}B"),
        Key::ArrowRight => return format!("{prefix}C"),
        Key::ArrowLeft => return format!("{prefix}D"),
        Key::Enter => "\r",
        Key::Backspace => "\x7f",
        Key::Escape => "\x1b",
        Key::Tab if m.shift => "\x1b[Z",
        Key::Tab => "\t",
        Key::Delete => "\x1b[3~",
        Key::Insert => "\x1b[2~",
        Key::Home => "\x1b[H",
        Key::End => "\x1b[F",
        Key::PageUp => "\x1b[5~",
        Key::PageDown => "\x1b[6~",
        Key::F1 => "\x1bOP",
        Key::F2 => "\x1bOQ",
        Key::F3 => "\x1bOR",
        Key::F4 => "\x1bOS",
        Key::F5 => "\x1b[15~",
        Key::F6 => "\x1b[17~",
        Key::F7 => "\x1b[18~",
        Key::F8 => "\x1b[19~",
        Key::F9 => "\x1b[20~",
        Key::F10 => "\x1b[21~",
        Key::F11 => "\x1b[23~",
        Key::F12 => "\x1b[24~",
        _ => "",
    }
    .into()
}
impl Terminal {
    pub fn process(&mut self, bytes: &[u8]) {
        self.parser.process(bytes)
    }
    pub fn reports(&mut self) -> String {
        std::mem::take(&mut self.parser.callbacks_mut().0)
    }
    pub fn selected(&self) -> String {
        let Some((a, b)) = self.selection else {
            return String::new();
        };
        let ((y, x), (r, c)) = (a.min(b), a.max(b));
        self.parser.screen().contents_between(y, x, r, c + 1)
    }
    fn input(&mut self, ui: &Ui) -> String {
        let mut out = String::new();
        for event in ui.input(|i| i.events.clone()) {
            match event {
                Event::Text(s) => out.push_str(&s),
                Event::Ime(ImeEvent::Commit(s)) => {
                    self.composition.clear();
                    out.push_str(&s)
                }
                Event::Ime(ImeEvent::Preedit(s)) => self.composition = s,
                Event::Ime(ImeEvent::Disabled) => self.composition.clear(),
                Event::Copy if self.selection.is_some() => ui.ctx().copy_text(self.selected()),
                Event::Copy if cfg!(windows) => out.push('\x03'),
                Event::Cut if cfg!(windows) => out.push('\x18'),
                Event::Paste(s) => {
                    let text = s.replace("\r\n", "\n").replace('\x1b', "");
                    if self.parser.screen().bracketed_paste() {
                        out.push_str(&format!("\x1b[200~{text}\x1b[201~"))
                    } else {
                        out.push_str(&text.replace('\n', "\r"))
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if self.composition.is_empty() => out.push_str(&sequence(
                    key,
                    modifiers,
                    self.parser.screen().application_cursor(),
                )),
                _ => (),
            }
        }
        if !out.is_empty() {
            self.selection = None;
            self.parser.screen_mut().set_scrollback(0)
        }
        out
    }
    pub fn show(&mut self, ui: &mut Ui, px: f32, enabled: bool) -> Vec<Request> {
        let mut cmds = vec![];
        let font = FontId::monospace(px);
        let w = ui.fonts(|f| f.glyph_width(&font, 'M'));
        let h = (px * 1.4).ceil();
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let cols = (rect.width() / w).floor().clamp(2., 600.) as u16;
        let rows = (rect.height() / h).floor().clamp(1., 300.) as u16;
        if self.parser.screen().size() != (rows, cols) {
            self.parser.screen_mut().set_size(rows, cols);
            self.selection = None;
            cmds.push(Request::Resize {
                cols: cols.into(),
                rows: rows.into(),
            });
        }
        if response.hovered() && enabled {
            self.offset += ui.input(|i| i.smooth_scroll_delta.y) / h;
            let steps = self.offset.trunc() as isize;
            if steps != 0 {
                self.offset -= steps as f32;
                let pos = self
                    .parser
                    .screen()
                    .scrollback()
                    .saturating_add_signed(steps);
                self.parser.screen_mut().set_scrollback(pos);
                self.selection = None;
            }
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let at = |p: Pos2| {
            (
                ((p.y - rect.top()) / h)
                    .floor()
                    .clamp(0., (rows - 1) as f32) as u16,
                ((p.x - rect.left()) / w)
                    .floor()
                    .clamp(0., (cols - 1) as f32) as u16,
            )
        };
        if enabled && (self.focus || response.clicked() || response.drag_started()) {
            self.focus = false;
            response.request_focus();
            self.selection = None;
        }
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
            self.selection = Some((at(origin), at(p)));
        }
        let focused = enabled && response.has_focus();
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                )
            });
            let data = self.input(ui);
            if !data.is_empty() {
                cmds.push(Request::Input { data });
            }
        }
        let screen = self.parser.screen();
        let painter = ui.painter_at(rect);
        let pos = |r: u16, c: u16| rect.min + vec2(w * c as f32, h * r as f32);
        for r in 0..rows {
            for c in 0..cols {
                let Some(cell) = screen.cell(r, c) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let width = if cell.is_wide() { w * 2. } else { w };
                let bounds = Rect::from_min_size(pos(r, c), vec2(width, h));
                let mut fg = color(cell.fgcolor(), FG);
                let mut bg = color(cell.bgcolor(), BG);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg)
                }
                if self
                    .selection
                    .is_some_and(|(a, b)| a.min(b) <= (r, c) && (r, c) <= a.max(b))
                {
                    bg = Color32::from_rgb(50, 87, 138)
                }
                if bg != BG {
                    painter.rect_filled(bounds, 0, bg);
                }
                if cell.has_contents() {
                    painter.text(
                        bounds.left_center(),
                        Align2::LEFT_CENTER,
                        cell.contents(),
                        font.clone(),
                        fg,
                    );
                    if cell.bold() {
                        painter.text(
                            bounds.left_center() + vec2(0.5, 0.),
                            Align2::LEFT_CENTER,
                            cell.contents(),
                            font.clone(),
                            fg,
                        );
                    }
                }
                if cell.underline() {
                    painter.line_segment([bounds.left_bottom(), bounds.right_bottom()], (1., fg));
                }
            }
        }
        if focused && screen.scrollback() == 0 {
            let (r, c) = screen.cursor_position();
            let cursor = Rect::from_min_size(pos(r, c), vec2(2., h));
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    rect,
                    cursor_rect: cursor,
                })
            });
            if !screen.hide_cursor() {
                painter.rect_filled(cursor, 0, FG);
            }
            if !self.composition.is_empty() {
                painter.text(
                    cursor.left_top(),
                    Align2::LEFT_TOP,
                    &self.composition,
                    font,
                    Color32::YELLOW,
                );
            }
        }
        cmds
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terminal_stream_and_keys() {
        let mut t = Terminal::default();
        for byte in "\x1b[31m栈桥\x1b[0m\r\nSSH".as_bytes() {
            t.process(&[*byte]);
        }
        assert_eq!(t.parser.screen().contents(), "栈桥\nSSH");
        assert_eq!(
            t.parser.screen().cell(0, 0).unwrap().fgcolor(),
            vt100::Color::Idx(1)
        );
        t.selection = Some(((1, 0), (1, 2)));
        assert_eq!(t.selected(), "SSH");
        t.process(b"\x1b[6n");
        assert_eq!(t.reports(), "\x1b[2;4R");
        assert_eq!(sequence(Key::C, Modifiers::CTRL, false), "\x03");
        assert_eq!(sequence(Key::ArrowLeft, Modifiers::NONE, true), "\x1bOD");
    }
}
