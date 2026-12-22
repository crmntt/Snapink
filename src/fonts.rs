use super::*;

const WIDTH: i32 = 360;
const ROW: i32 = 36;
const TOP: i32 = 92;
const BASE: i32 = 166;
const CANCEL: Box4 = (312, 8, 32, 32);
const SEARCH: Box4 = (16, 48, 218, 34);
const RECENT: Box4 = (244, 48, 100, 34);
const CLEAR: Box4 = (200, 48, 34, 34);
pub(super) const MAX_SIZE: i32 = 512;
const ACCENT: u32 = 0xc6b4ff;
const TEXT: u32 = 0xf6f6fc;
const MUTED: u32 = 0xadaec1;

pub(super) fn name(font: &LOGFONTW) -> String {
    let n = font
        .lfFaceName
        .iter()
        .position(|&x| x == 0)
        .unwrap_or(font.lfFaceName.len());
    String::from_utf16_lossy(&font.lfFaceName[..n])
}

// EnumFontFamiliesExW can report one family for multiple scripts and vertical aliases.
unsafe extern "system" fn collect(
    font: *const LOGFONTW,
    _: *const TEXTMETRICW,
    _: u32,
    ctx: LPARAM,
) -> i32 {
    let list = &mut *(ctx as *mut Vec<String>);
    let family = name(&*font);
    if !family.is_empty() && !family.starts_with('@') {
        list.push(family)
    }
    1
}
pub(super) fn installed(dc: HDC, current: &LOGFONTW) -> Vec<String> {
    let mut list = vec![name(current)];
    let query = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    unsafe {
        EnumFontFamiliesExW(
            dc,
            &query,
            Some(collect),
            (&mut list as *mut Vec<String>) as _,
            0,
        );
    }
    list.sort_by_cached_key(|s| s.to_lowercase());
    list.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    list
}
pub(super) fn family(mut font: LOGFONTW, face: &str) -> LOGFONTW {
    font.lfFaceName.fill(0);
    for (dst, unit) in font.lfFaceName.iter_mut().take(31).zip(face.encode_utf16()) {
        *dst = unit
    }
    font
}
fn same(a: &LOGFONTW, b: &LOGFONTW) -> bool {
    a.lfFaceName == b.lfFaceName
        && a.lfHeight == b.lfHeight
        && a.lfWeight == b.lfWeight
        && a.lfItalic == b.lfItalic
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Recent,
    Search,
    Clear,
    Cancel,
    Face(usize),
    Scroll,
    Minus,
    Size,
    Plus,
    Bold,
    Italic,
    Apply,
    Blank,
    Outside,
}

pub struct Picker {
    pub origin: Pt,
    pub height: i32,
    original: LOGFONTW,
    dirty: bool,
    font: LOGFONTW,
    families: Vec<String>,
    recent: Vec<usize>,
    recent_only: bool,
    matches: Vec<usize>,
    first: usize,
    query: String,
    size: Option<String>,
    replace: bool,
    wheel: i32,
    dragging: Option<i32>,
}
impl Picker {
    fn new(
        dc: HDC,
        origin: Pt,
        height: i32,
        font: LOGFONTW,
        dirty: bool,
        history: &[String],
    ) -> Self {
        let families = installed(dc, &font);
        let recent = history
            .iter()
            .filter_map(|face| families.iter().position(|v| v.eq_ignore_ascii_case(face)))
            .collect();
        let matches = (0..families.len()).collect();
        let mut picker = Self {
            origin,
            height,
            original: font,
            dirty,
            font,
            families,
            recent,
            recent_only: false,
            matches,
            first: 0,
            query: String::new(),
            size: None,
            replace: false,
            wheel: 0,
            dragging: None,
        };
        picker.center();
        picker
    }
    fn rows(&self) -> usize {
        ((self.height - BASE) / ROW) as usize
    }
    fn max_first(&self) -> usize {
        self.matches.len().saturating_sub(self.rows())
    }
    fn selected(&self) -> Option<usize> {
        let face = name(&self.font);
        self.matches
            .iter()
            .position(|&i| self.families[i].eq_ignore_ascii_case(&face))
    }
    fn center(&mut self) {
        self.first = self
            .selected()
            .unwrap_or(0)
            .saturating_sub(self.rows() / 2)
            .min(self.max_first())
    }
    fn filter(&mut self) {
        let needle = self.query.trim().to_lowercase();
        let matches = |i: &usize| self.families[*i].to_lowercase().contains(&needle);
        self.matches = if self.recent_only {
            self.recent.iter().copied().filter(matches).collect()
        } else {
            (0..self.families.len()).filter(matches).collect()
        };
        self.first = 0;
        if needle.is_empty() {
            self.center()
        }
    }
    fn toggle_recent(&mut self) {
        self.recent_only = !self.recent_only;
        self.query.clear();
        self.size = None;
        self.replace = false;
        self.filter();
    }
    fn choose(&mut self, row: usize) {
        let Some(&index) = self.matches.get(row) else {
            return;
        };
        self.font = family(self.font, &self.families[index]);
        if self.font.lfWeight < 700 {
            self.font.lfWeight = self.normal_weight();
        }
        if row < self.first {
            self.first = row
        }
        if row >= self.first + self.rows() {
            self.first = row + 1 - self.rows()
        }
    }
    fn normal_weight(&self) -> i32 {
        if self.original.lfWeight < 700 && self.original.lfFaceName == self.font.lfFaceName {
            self.original.lfWeight
        } else {
            400
        }
    }
    fn step(&mut self, delta: i32) {
        self.font.lfHeight = -(-self.font.lfHeight + delta).clamp(1, MAX_SIZE);
        self.size = Some((-self.font.lfHeight).to_string());
        self.replace = true;
    }
    fn controls(&self) -> [(Hit, Box4); 6] {
        let y = self.height - 52;
        [
            (Hit::Minus, (16, y, 34, 36)),
            (Hit::Size, (50, y, 68, 36)),
            (Hit::Plus, (118, y, 34, 36)),
            (Hit::Bold, (164, y, 36, 36)),
            (Hit::Italic, (206, y, 36, 36)),
            (Hit::Apply, (254, y, 90, 36)),
        ]
    }
    fn thumb(&self) -> (i32, i32) {
        let track = ROW * self.rows() as i32;
        let length =
            (track * self.rows() as i32 / self.matches.len().max(1) as i32).clamp(20, track);
        (
            TOP + (track - length) * self.first as i32 / self.max_first().max(1) as i32,
            length,
        )
    }
    fn scroll_to(&mut self, y: i32, offset: i32) {
        let travel = ROW * self.rows() as i32 - self.thumb().1;
        if travel > 0 {
            self.first = (((y - TOP - offset).clamp(0, travel) * self.max_first() as i32
                + travel / 2)
                / travel) as usize;
        }
    }
    fn local(&self, p: Pt) -> Pt {
        (p.0 - self.origin.0, p.1 - self.origin.1)
    }
    fn hit(&self, p: Pt) -> Hit {
        if !inside((0, 0, WIDTH, self.height), p) {
            return Hit::Outside;
        }
        if inside(CANCEL, p) {
            return Hit::Cancel;
        }
        if !self.query.is_empty() && inside(CLEAR, p) {
            return Hit::Clear;
        }
        if !self.recent.is_empty() && inside(RECENT, p) {
            return Hit::Recent;
        }
        if inside(SEARCH, p) {
            return Hit::Search;
        }
        if inside((16, TOP, 328, ROW * self.rows() as i32), p) {
            if p.0 >= 332 && self.max_first() > 0 {
                return Hit::Scroll;
            }
            let i = self.first + ((p.1 - TOP) / ROW) as usize;
            if i < self.matches.len() {
                return Hit::Face(i);
            }
        }
        self.controls()
            .into_iter()
            .find(|(_, r)| inside(*r, p))
            .map_or(Hit::Blank, |(hit, _)| hit)
    }
    fn valid(&self) -> bool {
        self.size
            .as_ref()
            .is_none_or(|s| s.parse::<i32>().is_ok_and(|v| (1..=MAX_SIZE).contains(&v)))
    }
    fn confirm(&mut self) -> bool {
        if !self.valid() || self.matches.is_empty() {
            return false;
        }
        if !self.query.is_empty() && self.selected().is_none() {
            self.choose(self.first);
        }
        true
    }
    fn type_char(&mut self, k: u16) {
        if k == 1 {
            self.replace = true;
            return;
        }
        let Some(ch) = char::from_u32(k as u32) else {
            return;
        };
        if k != 8 && ch.is_control() {
            return;
        }
        if let Some(size) = &mut self.size {
            if k != 8 && !ch.is_ascii_digit() {
                return;
            }
            if self.replace {
                size.clear()
            }
            if k == 8 {
                size.pop();
            } else if size.len() < 3 {
                size.push(ch)
            }
            if let Ok(px) = size.parse::<i32>() {
                if (1..=MAX_SIZE).contains(&px) {
                    self.font.lfHeight = -px
                }
            }
        } else {
            if self.replace {
                self.query.clear()
            }
            if k == 8 {
                self.query.pop();
            } else if self.query.len() < 96 {
                self.query.push(ch)
            }
            self.filter();
        }
        self.replace = false;
    }

    pub fn draw(&self, mouse: Pt) -> Canvas {
        let out = Canvas::new(WIDTH, self.height);
        let hover = self.hit(self.local(mouse));
        let selected = self.selected();
        out.ui((0, 0, WIDTH, self.height), 2, |c| {
            c.panel((0, 0, WIDTH, self.height), 0x191a24, 0);
            c.label((16, 6, 46, 36), "Font", 16, WHITE, true, false);
            if self.valid() {
                c.label((68, 6, 238, 36), &name(&self.font), 15, ACCENT, true, false);
            } else {
                c.label(
                    (68, 6, 238, 36),
                    &format!("Enter a size from 1 to {MAX_SIZE} px"),
                    14,
                    0xff96a7,
                    true,
                    false,
                );
            }
            if hover == Hit::Cancel {
                c.panel(CANCEL, 0x303342, 9)
            }
            c.glyph(Glyph::Close, 316, 12, 0xc9cada);
            let search = self.size.is_none();
            c.card(
                SEARCH,
                0x232531,
                if search { 0x8066c9 } else { 0x454756 },
                10,
            );
            let color = if self.recent.is_empty() {
                0x808294
            } else if self.recent_only {
                0xe3d9ff
            } else {
                TEXT
            };
            let clock = if self.recent_only {
                0x49396f
            } else if hover == Hit::Recent {
                0x383a4b
            } else {
                0x262835
            };
            c.card(
                RECENT,
                clock,
                if self.recent_only { 0x9477e5 } else { 0x454756 },
                10,
            );
            c.panel((257, 57, 16, 16), color, 8);
            c.panel((259, 59, 12, 12), clock, 6);
            c.line(&[(265, 61), (265, 65), (268, 67)], color, 1);
            c.label((280, 48, 60, 34), "Recent", 14, color, true, false);
            c.panel((29, 58, 12, 12), MUTED, 6);
            c.panel((31, 60, 8, 8), 0x232531, 4);
            c.line(&[(39, 68), (43, 72)], MUTED, 2);
            if self.query.is_empty() {
                c.label(
                    (54, 48, 165, 34),
                    if self.recent_only {
                        "Search recent"
                    } else {
                        "Search fonts"
                    },
                    15,
                    MUTED,
                    false,
                    false,
                );
            } else {
                if search && self.replace {
                    c.panel((52, 53, 148, 24), 0x57408c, 4)
                }
                c.label((55, 48, 143, 34), &self.query, 15, TEXT, false, false);
                c.glyph(
                    Glyph::Close,
                    205,
                    53,
                    if hover == Hit::Clear { WHITE } else { MUTED },
                );
            }
            if self.matches.is_empty() {
                c.label(
                    (16, TOP, 328, self.rows() as i32 * ROW),
                    "No matching fonts",
                    15,
                    MUTED,
                    false,
                    true,
                );
            }
            for (i, &index) in self
                .matches
                .iter()
                .enumerate()
                .skip(self.first)
                .take(self.rows())
            {
                let y = TOP + ROW * (i - self.first) as i32;
                let active = selected == Some(i);
                if active || hover == Hit::Face(i) {
                    c.panel(
                        (16, y + 1, 314, ROW - 2),
                        if active { 0x40345f } else { 0x292b39 },
                        9,
                    );
                }
                let face = &self.families[index];
                c.label(
                    (26, y, 175, ROW),
                    face,
                    14,
                    if active { WHITE } else { TEXT },
                    active,
                    false,
                );
                let mut sample = family(self.font, face);
                if sample.lfWeight < 700 && sample.lfFaceName != self.original.lfFaceName {
                    sample.lfWeight = 400;
                }
                sample.lfHeight = -18;
                c.font_label(
                    (205, y, 94, ROW),
                    "Aa 123",
                    &sample,
                    if active { 0xe3d9ff } else { 0xc7cada },
                    true,
                );
                if active {
                    c.glyph(Glyph::Check, 300, y + 6, ACCENT)
                }
            }
            if self.max_first() > 0 {
                let (y, h) = self.thumb();
                c.panel((338, TOP, 4, ROW * self.rows() as i32), 0x2e303e, 2);
                c.panel(
                    (338, y, 4, h),
                    if hover == Hit::Scroll {
                        ACCENT
                    } else {
                        0x73758a
                    },
                    2,
                )
            }
            let y = self.height - 52;
            c.panel((16, y - 13, 328, 1), 0x363844, 0);
            let border = if !self.valid() {
                0xff738f
            } else if !search {
                0xa28bff
            } else {
                0x454756
            };
            c.card((16, y, 136, 36), 0x232531, border, 10);
            for (hit, r) in self.controls() {
                let over = hover == hit;
                let x = r.0;
                match hit {
                    Hit::Minus | Hit::Plus => {
                        if over {
                            c.panel((x + 3, y + 4, 28, 28), 0x383a4b, 7)
                        }
                        c.line(&[(x + 12, y + 18), (x + 22, y + 18)], TEXT, 2);
                        if hit == Hit::Plus {
                            c.line(&[(x + 17, y + 13), (x + 17, y + 23)], TEXT, 2)
                        }
                    }
                    Hit::Size => {
                        if self.size.is_some() && self.replace {
                            c.panel((x + 4, y + 6, 60, 24), 0x57408c, 5)
                        }
                        let number = self
                            .size
                            .clone()
                            .unwrap_or_else(|| (-self.font.lfHeight).to_string());
                        let caret = if self.size.is_some() && !self.replace {
                            "|"
                        } else {
                            ""
                        };
                        c.label(r, &format!("{number}{caret} px"), 14, WHITE, true, true);
                    }
                    Hit::Bold | Hit::Italic => {
                        let bold = hit == Hit::Bold;
                        let on = if bold {
                            self.font.lfWeight >= 700
                        } else {
                            self.font.lfItalic != 0
                        };
                        let tint = if on {
                            0x49396f
                        } else if over {
                            0x383a4b
                        } else {
                            0x262835
                        };
                        c.card(r, tint, if on { 0x9477e5 } else { 0x454756 }, 10);
                        let ink = if on { 0xe3d9ff } else { TEXT };
                        if bold {
                            let style = LOGFONTW {
                                lfHeight: -18,
                                lfWeight: 700,
                                ..editor::default_font()
                            };
                            c.font_label(r, "B", &style, ink, true)
                        } else {
                            c.line(&[(x + 17, y + 12), (x + 25, y + 12)], ink, 2);
                            c.line(&[(x + 21, y + 12), (x + 15, y + 24)], ink, 2);
                            c.line(&[(x + 11, y + 24), (x + 19, y + 24)], ink, 2);
                        }
                    }
                    Hit::Apply => {
                        c.panel(
                            r,
                            if !self.valid() || self.matches.is_empty() {
                                0x393a49
                            } else if over {
                                0x8664ff
                            } else {
                                0x7350ee
                            },
                            10,
                        );
                        c.label(
                            r,
                            "Apply",
                            15,
                            if self.valid() && !self.matches.is_empty() {
                                WHITE
                            } else {
                                MUTED
                            },
                            true,
                            true,
                        )
                    }
                    _ => unreachable!(),
                }
            }
        });
        out
    }
}

impl App {
    pub unsafe fn open_fonts(&mut self) {
        let Some(s) = &self.shot else { return };
        let Some((x, y, _, h)) = self.popup_area(FONT_CENTER, WIDTH, BASE + ROW, BASE + 6 * ROW)
        else {
            return;
        };
        let rows = ((h - BASE) / ROW).clamp(1, 6);
        let height = BASE + rows * ROW;
        let top = if y < self.bar.1 { y + h - height } else { y };
        self.fonts = Some(Picker::new(
            s.work.dc,
            (x, top),
            height,
            self.font,
            s.edit.dirty,
            &self.prefs.styles.faces,
        ));
    }

    pub unsafe fn font_input(&mut self, msg: u32, param: usize, mouse: Pt) {
        let mut picker = self.fonts.take().unwrap();
        let hw = self.overlay;
        let k = param as u16;
        let mut apply = false;
        let mut cancel = false;
        let mut repaint = true;
        let old = picker.hit(picker.local(self.mouse));
        if matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP) {
            self.mouse = mouse
        }
        let local = picker.local(self.mouse);
        let hit = picker.hit(local);
        match msg {
            WM_RBUTTONDOWN | CLOSE => cancel = true,
            WM_KEYDOWN if k == VK_ESCAPE => cancel = true,
            WM_MOUSEWHEEL => {
                picker.wheel += (param >> 16) as i16 as i32;
                let steps = picker.wheel / 120;
                picker.wheel %= 120;
                if steps == 0 {
                    repaint = false
                } else if matches!(hit, Hit::Minus | Hit::Size | Hit::Plus) {
                    picker.step(steps)
                } else {
                    picker.first = (picker.first as i32 - steps * 3)
                        .clamp(0, picker.max_first() as i32)
                        as usize
                }
            }
            WM_LBUTTONUP => {
                if picker.dragging.take().is_some() {
                    ReleaseCapture();
                } else {
                    repaint = false
                }
            }
            WM_MOUSEMOVE => {
                if let Some(offset) = picker.dragging.filter(|_| GetCapture() == hw) {
                    picker.scroll_to(local.1, offset);
                } else {
                    picker.dragging = None;
                    repaint = old != hit;
                }
                let cursor = match hit {
                    Hit::Search | Hit::Size => IDC_IBEAM,
                    Hit::Outside | Hit::Blank => IDC_ARROW,
                    _ => IDC_HAND,
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
            }
            WM_LBUTTONDOWN | WM_KEYDOWN => {
                let target = if msg == WM_LBUTTONDOWN {
                    hit
                } else {
                    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                    match k {
                        VK_B if ctrl => Hit::Bold,
                        VK_I if ctrl => Hit::Italic,
                        VK_TAB if !ctrl => {
                            if picker.size.is_some() {
                                Hit::Search
                            } else {
                                Hit::Size
                            }
                        }
                        VK_UP | VK_DOWN if picker.size.is_some() => {
                            if k == VK_UP {
                                Hit::Plus
                            } else {
                                Hit::Minus
                            }
                        }
                        VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if !picker.matches.is_empty() => {
                            let step = if k == VK_PRIOR || k == VK_NEXT {
                                picker.rows() as i32
                            } else {
                                1
                            };
                            let step = if k == VK_UP || k == VK_PRIOR {
                                -step
                            } else {
                                step
                            };
                            let i = picker
                                .selected()
                                .map_or(picker.first as i32, |i| i as i32 + step);
                            Hit::Face(i.clamp(0, picker.matches.len() as i32 - 1) as usize)
                        }
                        _ => {
                            repaint = false;
                            Hit::Blank
                        }
                    }
                };
                match target {
                    Hit::Recent => picker.toggle_recent(),
                    Hit::Cancel => cancel = true,
                    Hit::Outside => {
                        apply = picker.valid();
                        cancel = !apply
                    }
                    Hit::Apply => apply = picker.confirm(),
                    Hit::Clear => {
                        picker.size = None;
                        picker.query.clear();
                        picker.filter();
                        picker.replace = false
                    }
                    Hit::Search => {
                        picker.size = None;
                        picker.replace = true
                    }
                    Hit::Size => {
                        picker.size = Some((-picker.font.lfHeight).to_string());
                        picker.replace = true
                    }
                    Hit::Face(i) => {
                        picker.choose(i);
                        picker.size = None;
                        picker.replace = false
                    }
                    Hit::Plus => picker.step(1),
                    Hit::Minus => picker.step(-1),
                    Hit::Bold => {
                        picker.font.lfWeight = if picker.font.lfWeight >= 700 {
                            picker.normal_weight()
                        } else {
                            700
                        }
                    }
                    Hit::Italic => picker.font.lfItalic ^= 1,
                    Hit::Scroll => {
                        let (y, h) = picker.thumb();
                        let offset = if (y..y + h).contains(&local.1) {
                            local.1 - y
                        } else {
                            h / 2
                        };
                        picker.dragging = Some(offset);
                        SetCapture(hw);
                        picker.scroll_to(local.1, offset);
                    }
                    Hit::Blank => (),
                }
            }
            WM_CHAR if k == 13 => apply = picker.confirm(),
            WM_CHAR => picker.type_char(k),
            _ => repaint = false,
        }
        let font = if cancel { picker.original } else { picker.font };
        let mut redraw_shot = false;
        if !same(&self.font, &font) {
            self.font = font;
            if let Some(s) = &mut self.shot {
                if let Some(m) = s.active.as_mut().filter(|m| m.tool == Tool::Text) {
                    m.font = font;
                    s.edit.dirty = picker.dirty || !same(&picker.original, &font);
                    s.render();
                    redraw_shot = true;
                }
            }
        }
        if apply {
            self.remember(|style, _| style.font(font))
        }
        if apply || cancel {
            if GetCapture() == hw {
                ReleaseCapture();
            }
            if apply
                && !self
                    .shot
                    .as_ref()
                    .is_some_and(|s| s.active.as_ref().is_some_and(|m| m.tool == Tool::Text))
            {
                self.act(Action::Pick(Tool::Text))
            }
            self.paint(hw);
        } else {
            self.fonts = Some(picker);
            if redraw_shot {
                self.paint(hw)
            } else if repaint {
                let dc = GetDC(hw);
                self.draw_overlay(dc, true);
                ReleaseDC(hw, dc);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_size() {
        let dc = Canvas::new(100, 100);
        let mut p = Picker::new(
            dc.dc,
            (0, 0),
            BASE + ROW * 6,
            editor::default_font(),
            false,
            &[],
        );
        println!("{} font families", p.families.len());
        assert!(p.families.len() > 1);
        assert!(!p.families.iter().any(|s| s.starts_with('@')));
        let original = p.selected().unwrap();
        assert!((p.first..p.first + p.rows()).contains(&original));
        for k in "sEgOe".encode_utf16() {
            p.type_char(k)
        }
        assert!(p.selected().is_some());
        assert!(p
            .matches
            .iter()
            .all(|&i| p.families[i].to_lowercase().contains("segoe")));
        p.type_char(1);
        for k in "no such font family exists here".encode_utf16() {
            p.type_char(k)
        }
        assert!(p.matches.is_empty());
        assert!(!p.confirm());
        p.draw((-1, -1));
        p.size = Some(String::new());
        for k in "999".encode_utf16() {
            p.type_char(k)
        }
        assert!(!p.valid());
        p.type_char(1);
        for k in "72".encode_utf16() {
            p.type_char(k)
        }
        assert_eq!(p.font.lfHeight, -72);
        p.step(1);
        assert_eq!(p.font.lfHeight, -73);
        p.step(-90);
        assert_eq!(p.font.lfHeight, -1);
        p.size = None;
        p.query = p.families.last().unwrap().clone();
        p.filter();
        assert!(p.confirm());
        assert!(p.selected().is_some());
        p.query.clear();
        p.filter();
        p.scroll_to(TOP + ROW * 6, 0);
        assert_eq!(p.first, p.max_first());
        p.scroll_to(TOP, 0);
        assert_eq!(p.first, 0);
    }

    #[test]
    fn preview_on_overlay() {
        let (w, h) = (860, 530);
        let image = Canvas::new(w, h);
        image.panel((0, 0, w, h), 0xf2f3fa, 0);
        for x in (10..w).step_by(20) {
            for y in (10..h).step_by(20) {
                image.panel((x, y, 2, 2), 0xd2d5e6, 1);
            }
        }
        let mut app = App::new();
        app.desktop = Some(Desktop {
            image,
            frame: Canvas::new(w, h),
            origin: (0, 0),
            picker: false,
            start: None,
            end: (w - 2, h - 2),
        });
        unsafe { app.edit_region((0, 0, w, h)) }
        app.bar = (50, 440);
        app.tool = Tool::Text;
        app.font = family(app.font, "Georgia");
        app.font.lfItalic = 1;
        app.font.lfHeight = -54;
        app.font.lfWeight = 700;
        for family in [
            "Segoe UI",
            "Courier New",
            "Arial",
            "Impact",
            "Calibri",
            "Georgia",
        ] {
            app.prefs.styles.faces.insert(0, family.into());
        }
        let s = app.shot.as_mut().unwrap();
        s.marks.push(Mark {
            font: app.font,
            tool: Tool::Text,
            pts: vec![(518, 186)],
            outline: OutlineStyle::default(),
            color: 0x7254e6,
            size: 4,
            text: "Snapink".encode_utf16().collect(),
        });
        s.render();
        let clean = s.work.rgb();
        let out = Canvas::new(w, h);
        unsafe {
            app.open_fonts();
            let picker = app.fonts.as_mut().unwrap();
            picker.toggle_recent();
            assert_eq!(picker.selected(), Some(0));
            assert!(picker.matches.len() <= styles::FONT_COUNT);
            app.paint_overlay(out.dc)
        }
        assert_eq!(app.shot.as_ref().unwrap().work.rgb(), clean);
        println!(
            "{}",
            output::save(
                &PathBuf::from("target"),
                "font-picker",
                false,
                w as _,
                h as _,
                &out.rgb()
            )
            .unwrap()
            .display()
        );
        for bar in [(0, 0), (w - app.bar_width, h - BAR_H), (30, 220)] {
            app.bar = bar;
            unsafe {
                app.open_fonts();
            }
            let picker = app.fonts.as_ref().unwrap();
            let (x, y) = picker.origin;
            assert!(x >= 8 && y >= 8 && x + WIDTH <= w - 8 && y + picker.height <= h - 8);
            assert!(y >= bar.1 + BAR_H || y + picker.height <= bar.1);
        }
    }
}
