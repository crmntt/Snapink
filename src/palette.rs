use super::*;

pub const W: i32 = 288;
pub const H: i32 = 272;
const RECENT_Y: i32 = 257;
pub fn height(recent: &[u32]) -> i32 {
    if recent.is_empty() {
        H
    } else {
        H + 64
    }
}
pub const ANCHOR: i32 = 474;
const FIELD: Box4 = (16, 48, 256, 126);
const HUE: Box4 = (16, 191, 256, 12);

const SAMPLE: Box4 = (202, 8, 32, 32);
const CANCEL: Box4 = (240, 8, 32, 32);

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Color,
    Hue,
}
pub struct Palette {
    pub origin: Pt,
    recent: Vec<u32>,
    original: u32,
    dirty: bool,
    h: f32,
    s: f32,
    v: f32,
    drag: Option<Drag>,
    pub sample: bool,
    input: Option<String>,
    select_all: bool,
}

fn hsv(rgb: u32) -> (f32, f32, f32) {
    let [_, r, g, b] = rgb.to_be_bytes().map(|v| v as f32 / 255.);
    let max = r.max(g).max(b);
    let diff = max - r.min(g).min(b);
    if diff == 0. {
        return (0., 0., max);
    }
    let hue = if max == r {
        (g - b) / diff
    } else if max == g {
        2. + (b - r) / diff
    } else {
        4. + (r - g) / diff
    };
    (hue.rem_euclid(6.) / 6., diff / max, max)
}
fn rgb(h: f32, s: f32, v: f32) -> u32 {
    let channel = |offset: f32| {
        let k = (h * 6. + offset) % 6.;
        (255. * v * (1. - s * k.min(4. - k).clamp(0., 1.))).round() as u8
    };
    u32::from_be_bytes([0, channel(5.), channel(3.), channel(1.)])
}

pub fn wheel(color: u32) -> Canvas {
    let mut tile = Canvas::new(24, 24);
    for (i, p) in tile.pixels_mut().iter_mut().enumerate() {
        let dx = (i % 24) as f32 - 11.5;
        let dy = (i / 24) as f32 - 11.5;
        let radius = dx.hypot(dy);
        let hue = dy.atan2(dx) / std::f32::consts::TAU + 1.;
        let ring = rgb(hue, 0.78, 1.);
        let coverage = ((11.5 - radius).min(radius - 6.5).clamp(0., 1.) * 256.) as u32;
        let base = mix(0x161720, ring, coverage);
        *p = mix(base, color, ((6. - radius).clamp(0., 1.) * 256.) as u32);
    }
    if COLORS.contains(&color) {
        tile.disc((12, 12), 7, 0x161720);
        tile.stroke(&[(8, 12), (16, 12)], WHITE, 2);
        tile.stroke(&[(12, 8), (12, 16)], WHITE, 2);
    }
    tile
}

impl Palette {
    pub fn new(origin: Pt, original: u32, dirty: bool, recent: &[u32]) -> Self {
        let (h, s, v) = hsv(original);
        Self {
            origin,
            recent: recent.to_vec(),
            original,
            dirty,
            h,
            s,
            v,
            drag: None,
            sample: false,
            input: None,
            select_all: false,
        }
    }
    pub fn height(&self) -> i32 {
        height(&self.recent)
    }
    fn hex_box(&self) -> Box4 {
        (16, self.height() - 52, 152, 36)
    }
    fn apply_box(&self) -> Box4 {
        (180, self.height() - 52, 92, 36)
    }
    fn recent_at(&self, p: Pt) -> Option<u32> {
        if !inside((16, RECENT_Y - 14, 256, 28), p) {
            return None;
        }
        self.recent.get(((p.0 - 16) / 32) as usize).copied()
    }
    fn value(&self) -> u32 {
        rgb(self.h, self.s, self.v)
    }
    fn change(&mut self, c: u32) {
        (self.h, self.s, self.v) = hsv(c);
        self.input = None;
        self.select_all = false;
    }
    fn set_position(&mut self, p: Pt) {
        let x = ((p.0 - FIELD.0) as f32 / (FIELD.2 - 1) as f32).clamp(0., 1.);
        match self.drag {
            Some(Drag::Hue) => self.h = x,
            Some(Drag::Color) => {
                self.s = x;
                self.v = 1. - ((p.1 - FIELD.1) as f32 / (FIELD.3 - 1) as f32).clamp(0., 1.)
            }
            None => return,
        }
        self.input = None;
        self.select_all = false;
    }
    fn local(&self, p: Pt) -> Pt {
        (p.0 - self.origin.0, p.1 - self.origin.1)
    }
    fn valid(&self) -> bool {
        self.input.as_ref().is_none_or(|s| s.len() == 6)
    }
    pub fn draw(&self, mouse: Pt) -> Canvas {
        let h = self.height();
        let mut canvas = Canvas::new(W, h);
        let p = self.local(mouse);
        let col = self.value();
        canvas.ui((0, 0, W, h), 2, |c| {
            c.panel((0, 0, W, h), 0x191a24, 0);
            if !self.recent.is_empty() {
                c.label(
                    (16, 215, 150, 24),
                    "Recent colors",
                    14,
                    0xc9cada,
                    true,
                    false,
                );
                if let Some(rgb) = self.recent_at(p) {
                    c.label(
                        (197, 215, 75, 24),
                        &format!("#{rgb:06X}"),
                        13,
                        0xc5b4ff,
                        true,
                        true,
                    );
                }
            }
            c.label((16, 6, 182, 36), "Custom color", 16, WHITE, true, false);
            for (r, g) in [(SAMPLE, Glyph::Picker), (CANCEL, Glyph::Close)] {
                if inside(r, p) {
                    c.panel(r, 0x303342, 9)
                }
                c.glyph(g, r.0 + 4, r.1 + 4, 0xc9cada)
            }
            c.card(
                self.hex_box(),
                0x232531,
                if self.input.is_some() {
                    0xa28bff
                } else {
                    0x454756
                },
                10,
            );
            if self.select_all {
                c.panel((54, self.hex_box().1 + 6, 82, 24), 0x5b4399, 4)
            }
            let text = self.input.clone().unwrap_or_else(|| format!("{col:06X}"));
            c.label(
                (56, self.hex_box().1, 108, 36),
                &format!("#{text}{}", if self.valid() { "" } else { "|" }),
                16,
                WHITE,
                true,
                false,
            );
            c.panel(
                self.apply_box(),
                if !self.valid() {
                    0x393a49
                } else if inside(self.apply_box(), p) {
                    0x8664ff
                } else {
                    0x7350ee
                },
                10,
            );
            c.label(
                self.apply_box(),
                "Apply",
                15,
                if self.valid() { WHITE } else { 0x9799aa },
                true,
                true,
            )
        });
        let pixels = canvas.pixels_mut();
        for (x, y, w, h) in [FIELD, HUE] {
            let r = if y == FIELD.1 { 9. } else { 6. };
            for i in 0..w {
                let u = i as f32 / (w - 1) as f32;
                let bright = if y == FIELD.1 {
                    rgb(self.h, u, 1.)
                } else {
                    rgb(u, 1., 1.)
                };
                let dx = (r - 0.5 - i.min(w - 1 - i) as f32).max(0.);
                for j in 0..h {
                    let dy = (r - 0.5 - j.min(h - 1 - j) as f32).max(0.);
                    let alpha =
                        ((r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.) * 256.) as u32;
                    let shade = if y == FIELD.1 {
                        mix(bright, 0, (j * 256 / (h - 1)) as u32)
                    } else {
                        bright
                    };
                    let pixel = &mut pixels[((y + j) * W + x + i) as usize];
                    *pixel = mix(*pixel, shade, alpha);
                }
            }
        }
        let target = (
            16 + (255. * self.s).round() as i32,
            48 + (125. * (1. - self.v)).round() as i32,
        );
        let knob = (16 + (255. * self.h).round() as i32, 197);
        for (center, r, color) in [(target, 8, col), (knob, 9, rgb(self.h, 1., 1.))] {
            canvas.disc(center, r + 1, 0x242530);
            canvas.disc(center, r, WHITE);
            canvas.disc(center, r - 2, color);
        }
        for (i, &rgb) in self.recent.iter().enumerate() {
            let center = (32 + i as i32 * 32, RECENT_Y);
            let over = self.recent_at(p) == Some(rgb);
            if rgb == col || over {
                canvas.disc(center, 14, if rgb == col { WHITE } else { 0x9481db });
                canvas.disc(center, 12, 0x191a24);
            }
            canvas.disc(center, 10, mix(rgb, WHITE, 68));
            canvas.disc(center, 9, rgb);
        }
        canvas.disc((35, h - 34), 12, 0x77798b);
        canvas.disc((35, h - 34), 11, col);
        canvas
    }
}

unsafe fn paste_hex(owner: HWND) -> Option<u32> {
    use windows_sys::Win32::System::Memory::*;
    if OpenClipboard(owner) == 0 {
        return None;
    }
    let handle = GetClipboardData(13);
    let mut value = None;
    if !handle.is_null() {
        let size = (GlobalSize(handle) / 2).min(16);
        let p = GlobalLock(handle);
        if !p.is_null() {
            let data = std::slice::from_raw_parts(p.cast::<u16>(), size);
            if let Some(end) = data.iter().position(|&v| v == 0) {
                let s = String::from_utf16_lossy(&data[..end]);
                let s = s.trim().trim_start_matches('#');
                if s.len() == 6 {
                    value = u32::from_str_radix(s, 16).ok()
                }
            }
            GlobalUnlock(handle);
        }
    }
    CloseClipboard();
    value
}

impl App {
    pub unsafe fn palette_input(&mut self, msg: u32, k: u16, mouse: Pt) {
        let mut edit = self.palette.take().unwrap();
        let prev = edit.local(self.mouse);
        let p = edit.local(mouse);
        let mut close = false;
        let mut cancel = false;
        let mut repaint = true;
        let was_sampling = edit.sample;
        let hw = self.overlay;
        if matches!(msg, WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP) {
            self.mouse = mouse
        }
        match msg {
            WM_MOUSEMOVE | WM_LBUTTONUP if edit.sample => self.precision_cursor(false),
            WM_KEYDOWN if edit.sample && k == VK_ESCAPE => edit.sample = false,
            WM_LBUTTONDOWN | WM_CHAR if edit.sample && (msg == WM_LBUTTONDOWN || k == 13) => {
                let img = &self.desktop.as_ref().unwrap().image;
                if inside((0, 0, img.w, img.h), self.mouse) {
                    edit.change(img.pixel(self.mouse))
                }
                edit.sample = false;
            }
            WM_KEYDOWN if k == VK_ESCAPE => cancel = true,
            WM_RBUTTONDOWN | CLOSE => cancel = true,
            WM_KEYDOWN if GetKeyState(VK_CONTROL as i32) < 0 && k == VK_V => {
                if let Some(rgb) = paste_hex(hw) {
                    edit.change(rgb)
                }
            }
            WM_KEYDOWN if GetKeyState(VK_CONTROL as i32) < 0 && k == VK_C => {
                overlay::copy_hex(hw, &format!("#{:06X}", edit.value()));
            }
            WM_CHAR if k == 13 => close = edit.valid(),
            WM_CHAR
                if k == 8
                    || k == 1
                    || k == 35
                    || char::from_u32(k as u32).is_some_and(|ch| ch.is_ascii_hexdigit()) =>
            {
                edit.sample = false;
                let mut text = edit.input.take().unwrap_or_default();
                if k == 1 {
                    edit.select_all = true;
                    text = format!("{:06X}", edit.value());
                } else if k == 8 {
                    if edit.select_all {
                        text.clear()
                    } else if text.is_empty() {
                        text = format!("{:06X}", edit.value())
                    }
                    text.pop();
                } else if k == 35 {
                    text.clear()
                } else {
                    if text.len() == 6 {
                        text.clear()
                    }
                    text.push((k as u8 as char).to_ascii_uppercase());
                }
                if k != 1 {
                    edit.select_all = false
                }
                if text.len() == 6 && k != 1 {
                    edit.change(u32::from_str_radix(&text, 16).unwrap())
                }
                edit.input = Some(text);
            }
            WM_LBUTTONDOWN => {
                if inside(CANCEL, p) {
                    cancel = true
                } else if inside(SAMPLE, p) {
                    edit.sample = true;
                    self.precision_cursor(false);
                } else if let Some(rgb) = edit.recent_at(p) {
                    edit.change(rgb);
                } else if inside(edit.apply_box(), p) {
                    close = edit.valid()
                } else if !inside((0, 0, W, edit.height()), p) {
                    if let Some((_, Action::Color(rgb))) =
                        self.buttons.iter().find(|(r, _)| inside(*r, mouse))
                    {
                        edit.change(*rgb)
                    }
                    cancel = !edit.valid();
                    close = true
                } else if inside(edit.hex_box(), p) {
                    edit.select_all = true;
                    edit.input = Some(format!("{:06X}", edit.value()))
                } else {
                    edit.drag = if inside(FIELD, p) {
                        Some(Drag::Color)
                    } else if inside((10, 183, 268, 28), p) {
                        Some(Drag::Hue)
                    } else {
                        None
                    };
                    if edit.drag.is_some() {
                        SetCapture(hw);
                        edit.set_position(p)
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                if edit.drag.is_some() && GetCapture() == hw {
                    edit.set_position(p);
                    if msg == WM_LBUTTONUP {
                        edit.drag = None;
                        ReleaseCapture();
                    }
                } else {
                    edit.drag = None;
                    repaint = edit.recent_at(p) != edit.recent_at(prev)
                        || [SAMPLE, CANCEL, edit.apply_box()]
                            .iter()
                            .any(|&r| inside(r, p) != inside(r, prev));
                }
                if edit.sample || inside(FIELD, p) {
                    self.precision_cursor(false)
                } else {
                    let id = if inside(edit.hex_box(), p) {
                        IDC_IBEAM
                    } else if edit.recent_at(p).is_some()
                        || [HUE, SAMPLE, CANCEL, edit.apply_box()]
                            .iter()
                            .any(|&r| inside(r, p))
                    {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    };
                    SetCursor(LoadCursorW(null_mut(), id));
                }
            }
            _ => repaint = false,
        }
        if was_sampling != edit.sample || close || cancel {
            self.lens = None
        }
        let value = if cancel { edit.original } else { edit.value() };
        if self.color != value {
            self.color = value;
            if let Some(s) = &mut self.shot {
                if let Some(m) = &mut s.active {
                    m.color = value;
                    s.edit.dirty = edit.dirty || value != edit.original;
                    s.render();
                }
            }
        }
        if close && !cancel {
            self.remember(|styles, _| styles.ink(value))
        }
        if close || cancel {
            if GetCapture() == hw {
                ReleaseCapture();
            }
            self.motion.play(self.main, Track::Swatch, 0., 1., 170);
        } else {
            self.palette = Some(edit)
        }
        if repaint {
            if !close
                && !cancel
                && !was_sampling
                && self.shot.as_ref().is_some_and(|s| s.active.is_none())
            {
                let dc = GetDC(hw);
                self.draw_overlay(dc, true);
                ReleaseDC(hw, dc);
            } else {
                self.paint(hw)
            }
        }
    }
}

#[test]
fn roundtrip_and_edges() {
    for c in COLORS.into_iter().chain([0x05e3ff, 0x404040, 0, 0xfe02ab]) {
        let mut palette = Palette::new((0, 0), c, false, &[]);
        assert_eq!(palette.value(), c);
        palette.drag = Some(Drag::Color);
        palette.set_position((-1, 0));
        assert_eq!(palette.value(), WHITE);
        palette.set_position((500, 500));
        assert_eq!(palette.value(), 0)
    }
}

#[test]
fn preview() {
    let mut palette = Palette::new(
        (0, 0),
        0x3c83ed,
        false,
        &[
            0x3c83ed, 0x9062f2, 0xd43c89, 0xff723a, 0xffcf53, 0x23c79d, 0x131524, WHITE,
        ],
    );
    let c = palette.draw((64, RECENT_Y));
    let recent = palette.recent_at((64, RECENT_Y)).unwrap();
    palette.change(recent);
    assert_eq!(palette.value(), 0x9062f2);
    assert_eq!(c.pixel((64, RECENT_Y)), recent);
    println!(
        "{}",
        output::save(
            &PathBuf::from("target"),
            "palette",
            false,
            W as _,
            c.h as _,
            &c.rgb()
        )
        .unwrap()
        .display()
    )
}
