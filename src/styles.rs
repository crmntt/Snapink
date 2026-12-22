use super::*;

pub const COLOR_COUNT: usize = 8;
pub const FONT_COUNT: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutlineStyle {
    pub enabled: bool,
    pub color: Option<u32>,
    pub width: Option<i32>,
}
impl OutlineStyle {
    pub const MAX_WIDTH: i32 = 8;
    pub fn contrast(ink: u32) -> u32 {
        let lum = (ink >> 16) * 299 + ((ink >> 8) & 255) * 587 + (ink & 255) * 114;
        if lum > 150000 {
            0x151622
        } else {
            WHITE
        }
    }
    pub fn auto_width(tool: Tool, size: i32, font: &LOGFONTW) -> i32 {
        if tool == Tool::Text {
            ((font.lfHeight.abs() + 8) / 16).clamp(1, 6)
        } else {
            (1 + size / 4).clamp(1, 4)
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Styles {
    pub outline: OutlineStyle,
    pub colors: Vec<u32>,
    pub faces: Vec<String>,
    color: u32,
    width: i32,
    px: i32,
    weight: i32,
    italic: u8,
}

impl Default for Styles {
    fn default() -> Self {
        let font = editor::default_font();
        Self {
            outline: OutlineStyle::default(),
            colors: vec![],
            faces: vec![],
            color: COLORS[0],
            width: 4,
            px: -font.lfHeight,
            weight: font.lfWeight,
            italic: font.lfItalic,
        }
    }
}

fn rgb(value: &str) -> Option<u32> {
    if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(value, 16).ok()
}

impl Styles {
    // Keep one per-user value so a restart cannot split the current style from its history.
    // Only scalar settings, RGB codes and family names are stored, never annotation text.
    pub fn encode(&self) -> String {
        let colors = self
            .colors
            .iter()
            .map(|c| format!("{c:06X}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "{} {} {} {} {:06X} {} {} {}\n{}\n{}",
            self.px,
            self.weight,
            self.italic,
            self.width,
            self.color,
            u8::from(self.outline.enabled),
            self.outline
                .color
                .map_or_else(|| "auto".into(), |c| format!("{c:06X}")),
            self.outline.width.unwrap_or(0),
            colors,
            self.faces.join("\n")
        )
    }
    pub fn decode(value: &str) -> Self {
        let mut lines = value.lines();
        let mut settings = lines.next().unwrap_or_default().split_whitespace();
        let mut style = Self::default();
        let mut next = || settings.next().and_then(|v| v.parse::<i32>().ok());
        if let Some(px) = next().filter(|px| (1..=fonts::MAX_SIZE).contains(px)) {
            style.px = px
        }
        if let Some(weight @ (400 | 600 | 700)) = next() {
            style.weight = weight
        }
        if let Some(italic @ (0 | 1)) = next() {
            style.italic = italic as u8
        }
        if let Some(width @ (2 | 4 | 8 | 12)) = next() {
            style.width = width
        }
        if let Some(color) = settings.next().and_then(rgb) {
            style.color = color
        }
        // Older preferences end the first line at the ink color.
        style.outline.enabled = settings.next() == Some("1");
        style.outline.color = settings.next().and_then(rgb);
        style.outline.width = settings
            .next()
            .and_then(|v| v.parse().ok())
            .filter(|v| (1..=OutlineStyle::MAX_WIDTH).contains(v));
        for c in lines
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(rgb)
        {
            if !style.colors.contains(&c) {
                style.colors.push(c)
            }
            if style.colors.len() == COLOR_COUNT {
                break;
            }
        }
        for face in lines {
            if !face.trim().is_empty()
                && !face.starts_with('@')
                && !face.chars().any(char::is_control)
                && face.encode_utf16().count() < 32
                && !style.faces.iter().any(|s| s.eq_ignore_ascii_case(face))
            {
                style.faces.push(face.to_owned())
            }
            if style.faces.len() == FONT_COUNT {
                break;
            }
        }
        style
    }
    pub fn sample(&mut self, color: u32) {
        self.colors.retain(|&v| v != color);
        self.colors.insert(0, color);
        self.colors.truncate(COLOR_COUNT);
    }
    pub fn ink(&mut self, color: u32) {
        self.color = color;
        self.sample(color)
    }
    pub fn font(&mut self, font: LOGFONTW) {
        self.px = -font.lfHeight;
        self.weight = font.lfWeight;
        self.italic = font.lfItalic;
        let face = fonts::name(&font);
        self.faces.retain(|v| !v.eq_ignore_ascii_case(&face));
        self.faces.insert(0, face);
        self.faces.truncate(FONT_COUNT);
    }
    pub fn stroke(&mut self, width: i32) {
        self.width = width
    }
    fn text_style(&self) -> LOGFONTW {
        let mut font = editor::default_font();
        if let Some(face) = self.faces.first() {
            font = fonts::family(font, face)
        }
        font.lfHeight = -self.px;
        font.lfWeight = self.weight;
        font.lfItalic = self.italic;
        font
    }
}

impl App {
    pub fn outline_style(&self) -> OutlineStyle {
        self.shot
            .as_ref()
            .and_then(|s| s.active.as_ref())
            .filter(|m| !m.tool.effect())
            .map_or(self.prefs.styles.outline, |m| m.outline)
    }
    pub fn load_preferences(&mut self) {
        self.prefs = settings::Preferences::load();
        if !self.prefs.styles.faces.is_empty() {
            let canvas = Canvas::new(1, 1);
            let installed = fonts::installed(canvas.dc, &editor::default_font());
            self.prefs
                .styles
                .faces
                .retain(|s| installed.iter().any(|face| face.eq_ignore_ascii_case(s)));
        }
        self.restore_style();
    }
    pub fn restore_style(&mut self) {
        let saved = &self.prefs.styles;
        self.font = saved.text_style();
        self.size = saved.width;
        self.color = saved.color;
    }
    pub fn remember(&mut self, update: impl FnOnce(&mut Styles, &Self)) {
        let mut styles = self.prefs.styles.clone();
        update(&mut styles, self);
        if styles != self.prefs.styles {
            if let Err(e) = settings::save_styles(&styles) {
                self.status = format!("Could not save drawing preferences. {e}");
            }
            self.prefs.styles = styles;
        }
    }
    pub fn finish_mark(&mut self) {
        let Some(s) = &mut self.shot else { return };
        let Some(m) = &s.active else { return };
        let text = m.tool == Tool::Text;
        let used = !m.tool.effect()
            && (s.edit.index.is_none() || s.edit.dirty)
            && (!text || !m.text.is_empty());
        let (font, size, color) = (m.font, m.size, m.color);
        s.finish();
        if used {
            self.remember(|styles, _| {
                if text {
                    styles.font(font)
                } else {
                    styles.stroke(size)
                }
                styles.ink(color)
            });
        }
    }
}

#[test]
fn ordered_and_bounded() {
    let mut styles = Styles::default();
    assert_eq!(Styles::decode(""), styles);
    assert_eq!(Styles::decode("9999 9 7 0 FFFFFF0\nABCDEF0\n@bad"), styles);
    let old = Styles::decode("32 600 0 4 AABBCC\nFF0000\nGeorgia");
    assert_eq!(old.outline, OutlineStyle::default());
    let legacy = Styles::decode("32 600 0 4 AABBCC 1");
    assert!(
        legacy.outline.enabled && legacy.outline.color.is_none() && legacy.outline.width.is_none()
    );
    let bad = Styles::decode("32 600 0 4 AABBCC 0 INVALID 99");
    assert_eq!(bad.outline, OutlineStyle::default());
    assert_eq!(old.color, 0xaabbcc);
    assert_eq!(old.faces, ["Georgia"]);
    styles.outline = OutlineStyle {
        enabled: true,
        color: Some(0x001234),
        width: Some(6),
    };
    for i in 0..12 {
        styles.font(fonts::family(editor::default_font(), &format!("Font {i}")));
        styles.ink(i)
    }
    styles.font(fonts::family(editor::default_font(), "Font 8"));
    styles.sample(7);
    assert_eq!(
        styles.faces,
        ["Font 8", "Font 11", "Font 10", "Font 9", "Font 7", "Font 6"]
    );
    assert_eq!(styles.colors, [7, 11, 10, 9, 8, 6, 5, 4]);
    assert_eq!(styles.color, 11);
    assert_eq!(Styles::decode(&styles.encode()), styles);
}
