use super::*;

pub const BG: u32 = 0x111218;
pub const INK: u32 = 0x1b1c25;
const EDGE: u32 = 0x353642;
const LIFT: u32 = 0x292b37;
const SUB: u32 = 0xb1b3c6;
const MINT: u32 = 0x66e2ba;
const LILAC: u32 = 0xc0afff;
const VIOLET: u32 = 0x7350ee;
const TEXT: u32 = 0xf6f6fc;
pub const BAR_W: i32 = 904;
const COMPACT_W: i32 = 758;
pub const FONT_CENTER: i32 = 246;
const COLOR_DIVIDER: i32 = 376;
pub const OUTLINE_CENTER: i32 = 356;
// Keep the outline control and full color picker at every toolbar width.
const PALETTES: [(i32, &[usize]); 4] = [
    (BAR_W, &[0, 1, 2, 3, 4, 5]),
    (BAR_W - 52, &[0, 2, 3, 5]),
    (BAR_W - 104, &[0, 5]),
    (COMPACT_W, &[]),
];
fn palette_layout(available: i32) -> (i32, &'static [usize]) {
    PALETTES
        .into_iter()
        .find(|(w, _)| *w <= available)
        .unwrap_or((COMPACT_W, &[]))
}
pub fn toolbar_width(available: i32) -> i32 {
    palette_layout(available).0
}
pub fn groups(width: i32) -> [(i32, i32); 3] {
    [(0, 324), (334, width - 666), (width - 322, 322)]
}
pub const BAR_H: i32 = 52;
pub const LENS_W: i32 = 252;
pub const LENS_H: i32 = 108;

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Cursor,
    Outline,
    Eraser,
    BlurRect,
    BlurBrush,
    Step,
    Region,
    ScanText,
    Monitor,
    Picker,
    Folder,
    Launch,
    Pen,
    Arrow,
    Box,
    Text,
    Undo,
    Redo,
    Copy,
    Save,
    Close,
    Check,
    Switch,
    Grip,
}
use Glyph::*;

impl Canvas {
    // Draw the interface at higher resolution. Screen pixels and saved images always stay 1:1.
    pub fn ui(&self, r: Box4, scale: i32, draw: impl FnOnce(&Canvas)) {
        let (_, _, w, h) = r;
        let buf = Canvas::new(w * scale, h * scale);
        unsafe {
            let saved = SaveDC(buf.dc);
            SetMapMode(buf.dc, MM_ANISOTROPIC);
            SetWindowExtEx(buf.dc, w, h, null_mut());
            SetViewportExtEx(buf.dc, w * scale, h * scale, null_mut());
            draw(&buf);
            RestoreDC(buf.dc, saved);
        }
        self.blit(&buf, r)
    }
    pub(super) fn glyph(&self, g: Glyph, x: i32, y: i32, col: u32) {
        let path = |pts: &[Pt]| {
            self.line(
                &pts.iter().map(|&(u, v)| (x + u, y + v)).collect::<Vec<_>>(),
                col,
                2,
            )
        };
        match g {
            Outline => {
                self.panel((x + 2, y + 2, 20, 20), col, 10);
                self.panel((x + 4, y + 4, 16, 16), 0x161720, 8);
                self.panel((x + 7, y + 7, 10, 10), col, 5);
            }
            Eraser => {
                path(&[
                    (3, 14),
                    (14, 3),
                    (22, 11),
                    (12, 21),
                    (9, 21),
                    (3, 15),
                    (3, 14),
                ]);
                path(&[(8, 9), (16, 17)]);
                path(&[(11, 21), (22, 21)]);
            }
            BlurRect => {
                for (u, v, dx, dy) in [
                    (3, 4, 1, 1),
                    (21, 4, -1, 1),
                    (3, 20, 1, -1),
                    (21, 20, -1, -1),
                ] {
                    path(&[(u + 4 * dx, v), (u, v), (u, v + 4 * dy)]);
                }
                for j in 0..3 {
                    for i in 0..3 {
                        self.panel(
                            (x + 6 + i * 4, y + 6 + j * 4, 3, 3),
                            if (i + j) % 2 == 0 {
                                col
                            } else {
                                tint(0x161720, col, 0.45)
                            },
                            1,
                        );
                    }
                }
            }
            BlurBrush => {
                path(&[
                    (12, 2),
                    (5, 12),
                    (5, 16),
                    (7, 20),
                    (11, 22),
                    (14, 22),
                    (18, 19),
                    (19, 16),
                    (19, 12),
                    (12, 2),
                ]);
                for (u, v) in [(10, 12), (14, 12), (10, 16), (14, 16)] {
                    self.panel((x + u - 1, y + v - 1, 2, 2), col, 1);
                }
            }
            Cursor => unsafe {
                let brush = CreateSolidBrush(col.swap_bytes() >> 8);
                let old = SelectObject(self.dc, brush);
                let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
                let points = [(4, 3), (22, 11), (14, 13), (11, 22)]
                    .map(|(u, v)| POINT { x: x + u, y: y + v });
                Polygon(self.dc, points.as_ptr(), 4);
                SelectObject(self.dc, pen);
                SelectObject(self.dc, old);
                DeleteObject(brush);
            },
            Step => {
                self.panel((x + 2, y + 2, 20, 20), col, 10);
                self.label((x + 2, y + 1, 20, 21), "1", 14, 0x181924, true, true)
            }
            Region | ScanText => {
                for (u, v, dx, dy) in [
                    (2, 3, 1, 1),
                    (22, 3, -1, 1),
                    (2, 21, 1, -1),
                    (22, 21, -1, -1),
                ] {
                    path(&[(u + dx * 5, v), (u, v), (u, v + dy * 5)]);
                }
                if matches!(g, ScanText) {
                    path(&[(8, 8), (16, 8)]);
                    path(&[(12, 8), (12, 16)]);
                    path(&[(10, 16), (14, 16)]);
                } else {
                    path(&[(10, 12), (14, 12)]);
                    path(&[(12, 10), (12, 14)]);
                }
            }
            Monitor => {
                path(&[
                    (3, 3),
                    (21, 3),
                    (22, 4),
                    (22, 16),
                    (21, 17),
                    (3, 17),
                    (2, 16),
                    (2, 4),
                    (3, 3),
                ]);
                path(&[(12, 17), (12, 21)]);
                path(&[(7, 21), (17, 21)])
            }
            Picker => {
                path(&[(5, 16), (14, 7), (17, 10), (8, 19), (4, 20), (5, 16)]);
                path(&[(11, 5), (19, 13)]);
                path(&[(14, 7), (18, 3), (20, 3), (21, 4), (21, 6), (17, 10)]);
            }
            Folder => {
                path(&[
                    (2, 6),
                    (3, 5),
                    (9, 5),
                    (11, 7),
                    (20, 7),
                    (22, 9),
                    (22, 18),
                    (20, 20),
                    (4, 20),
                    (2, 18),
                    (2, 6),
                ]);
                path(&[(2, 10), (22, 10)])
            }
            Launch => {
                path(&[(6, 18), (18, 6)]);
                path(&[(7, 6), (18, 6), (18, 17)])
            }
            Pen => {
                path(&[
                    (4, 16),
                    (16, 4),
                    (18, 4),
                    (20, 6),
                    (20, 8),
                    (8, 20),
                    (3, 21),
                    (4, 16),
                ]);
                path(&[(13, 7), (17, 11)])
            }
            Arrow => {
                path(&[(4, 20), (20, 4)]);
                path(&[(8, 4), (20, 4), (20, 16)])
            }
            Box => path(&[
                (5, 4),
                (19, 4),
                (21, 6),
                (21, 18),
                (19, 20),
                (5, 20),
                (3, 18),
                (3, 6),
                (5, 4),
            ]),
            Text => {
                path(&[(4, 8), (4, 4), (20, 4), (20, 8)]);
                path(&[(12, 4), (12, 20)]);
                path(&[(8, 20), (16, 20)])
            }
            Undo | Redo => {
                let flip = |a| if matches!(g, Redo) { 24 - a } else { a };
                path(&[(flip(9), 5), (flip(3), 11), (flip(9), 17)]);
                path(&[
                    (flip(3), 11),
                    (flip(14), 11),
                    (flip(17), 12),
                    (flip(19), 14),
                    (flip(20), 17),
                    (flip(20), 19),
                ])
            }
            Copy => {
                path(&[
                    (10, 9),
                    (19, 9),
                    (20, 10),
                    (20, 20),
                    (19, 21),
                    (10, 21),
                    (9, 20),
                    (9, 10),
                    (10, 9),
                ]);
                path(&[(5, 15), (4, 14), (4, 4), (5, 3), (14, 3), (15, 4), (15, 5)])
            }
            Save => {
                path(&[(12, 3), (12, 15)]);
                path(&[(7, 10), (12, 15), (17, 10)]);
                path(&[(4, 15), (4, 19), (5, 20), (19, 20), (20, 19), (20, 15)])
            }
            Close => {
                path(&[(6, 6), (18, 18)]);
                path(&[(6, 18), (18, 6)])
            }
            Check => path(&[(6, 12), (10, 16), (18, 8)]),
            Switch => {
                path(&[(5, 8), (19, 8), (16, 5)]);
                path(&[(19, 16), (5, 16), (8, 19)])
            }
            Grip => {
                for i in [8, 14] {
                    for j in [5, 11, 17] {
                        self.panel((x + i, y + j, 3, 3), col, 2)
                    }
                }
            }
        }
    }
    pub(super) fn card(&self, (x, y, w, h): Box4, fill: u32, stroke: u32, r: i32) {
        self.panel((x, y, w, h), stroke, r);
        self.panel((x + 1, y + 1, w - 2, h - 2), fill, r - 1)
    }
    fn keys(&self, mut x: i32, y: i32, labels: &[&str], primary: bool) {
        for key in labels {
            let w = match *key {
                "Ctrl" => 42,
                "Shift" => 46,
                "Print Screen" => 94,
                "Esc" => 38,
                "Tab" => 38,
                _ => 26,
            };
            self.card(
                (x, y, w, 26),
                if primary { 0x5637c9 } else { 0x272934 },
                if primary { 0x997fff } else { 0x40414e },
                6,
            );
            self.label(
                (x, y - 1, w, 27),
                key,
                13,
                if primary { WHITE } else { 0xd4d6e2 },
                true,
                true,
            );
            x += w + 5;
        }
    }
    fn logo(&self, x: i32, y: i32) {
        self.panel((x, y, 40, 40), VIOLET, 12);
        for (dx, dy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let f = |a, b| (x + 20 + dx * a, y + 20 + dy * b);
            self.line(&[f(4, 10), f(10, 10), f(10, 4)], WHITE, 3);
        }
        self.panel((x + 17, y + 17, 6, 6), WHITE, 3);
    }
    fn hero(&self, x: i32, y: i32, w: i32, h: i32, hover: f32) {
        let base = tint(0x6945e6, 0x7655f7, hover);
        self.card((x, y, w, h), base, 0x947aff, 18);
        // A fan of contour lines sweeps into the corner of the primary action.
        for k in 0..15 {
            let pts: Vec<_> = (0..=48)
                .map(|i| {
                    let t = i as f32 / 48.;
                    let u = (w - 1) as f32 - (1. - t) * (98. + hover * 14. + k as f32 * 3.);
                    let v = 1.
                        + t * (61. + k as f32 * 4.)
                        + (t * std::f32::consts::TAU).sin() * (7. + k as f32 * 0.6);
                    (x + u as i32, y + v as i32)
                })
                .collect();
            self.line(&pts, tint(0x8262ef, 0x9176fc, hover), 1);
        }
    }
}
impl App {
    pub fn layout(&mut self, out: &Canvas) {
        out.panel((0, 0, out.w, out.h), BG, 0);
        let (x, y) = (16, 10);
        let w = (out.w - 2 * x).max(728);
        let h = (out.h - 2 * y).max(460);
        // Stretch the capture cards and reserve a line for errors only when needed.
        let extra = h - if self.status.is_empty() { 450 } else { 468 };
        self.buttons.clear();
        out.ui((x, y, w, h), 2, |c| {
            c.panel((0, 0, w, h), BG, 0);
            if self.settings {
                self.preferences_page(c, (x, y), w, h - 454);
                return;
            }
            c.logo(0, 6);
            self.setting_button(
                c,
                (x, y),
                (w - 118, 6, 118, 40),
                Action::Settings,
                "Settings",
            );
            c.label((54, 0, 210, 50), "Snapink", 26, TEXT, true, false);
            if self.updates.available.is_some() {
                self.setting_button(
                    c,
                    (x, y),
                    (w - 430, 6, 140, 40),
                    Action::CheckUpdates,
                    &self.updates.button(),
                );
            }
            if self.in_tray {
                c.panel((w - 270, 22, 8, 8), MINT, 4);
                c.label(
                    (w - 252, 0, 108, 50),
                    "Running in tray",
                    14,
                    SUB,
                    false,
                    false,
                );
            }
            c.panel((0, 72, w, 1), EDGE, 0);
            c.card((0, 98, 414, 42), INK, EDGE, 12);
            for (mode, label, r) in [
                (Mode::Image, "Screenshot", (4, 102, 123, 34)),
                (Mode::Gif, "GIF", (129, 102, 78, 34)),
                (Mode::Webp, "WebP", (209, 102, 96, 34)),
                (Mode::Video, "MP4 video", (307, 102, 103, 34)),
            ] {
                let hit = offset(r, (x, y));
                self.buttons.push((hit, Action::Mode(mode)));
                if self.mode == mode {
                    c.card(r, 0x423865, 0x685499, 9)
                } else if inside(hit, self.mouse) {
                    c.panel(r, LIFT, 9)
                }
                c.label(
                    r,
                    label,
                    15,
                    if self.mode == mode { TEXT } else { SUB },
                    true,
                    true,
                );
            }
            let film = self.mode != Mode::Image;
            if !film {
                c.label((w - 207, 96, 70, 46), "Save as", 15, SUB, false, false);
                c.card((w - 136, 98, 136, 42), INK, EDGE, 11);
                let slide = self
                    .motion
                    .value(Track::Switch(Action::Format), self.jpg as u8 as f32);
                let selected = (w - 132 + (65. * slide).round() as i32, 102, 63, 34);
                if self.motion.phase(Track::Switch(Action::Format)) >= 1. {
                    let other = (w - 132 + if self.jpg { 0 } else { 65 }, 102, 63, 34);
                    let hover = self
                        .motion
                        .hover(Action::Format, inside(offset(other, (x, y)), self.mouse));
                    c.panel(other, motion::tint(INK, LIFT, hover), 8)
                }
                c.card(selected, 0x423865, 0x685499, 8);
                for (i, text) in ["PNG", "JPG"].into_iter().enumerate() {
                    let r = (w - 132 + i as i32 * 65, 102, 63, 34);
                    let current = self.jpg == (i == 1);
                    let screen = offset(r, (x, y));
                    if !current {
                        self.buttons.push((screen, Action::Format))
                    }
                    c.label(
                        r,
                        text,
                        14,
                        tint(SUB, 0xebe5ff, if i == 0 { 1. - slide } else { slide }),
                        true,
                        true,
                    )
                }
            } else if self.mode == Mode::Video {
                let r = (w - 163, 98, 163, 42);
                let hit = offset(r, (x, y));
                self.buttons.push((hit, Action::AppAudio));
                let on = self.prefs.app_audio;
                let slide = self
                    .motion
                    .value(Track::Switch(Action::AppAudio), on as u8 as f32);
                c.label((w - 235, 98, 66, 42), "24 fps", 15, SUB, false, false);
                c.card(
                    (w - 163, 98, 163, 42),
                    if inside(hit, self.mouse) { LIFT } else { INK },
                    EDGE,
                    11,
                );
                c.label((w - 151, 98, 94, 42), "App audio", 15, TEXT, true, true);
                c.panel((w - 53, 108, 40, 22), tint(0x545664, VIOLET, slide), 11);
                c.panel(
                    (w - 50 + (18. * slide).round() as i32, 111, 16, 16),
                    WHITE,
                    8,
                );
            } else {
                c.label(
                    (w - 243, 98, 243, 42),
                    if self.mode == Mode::Gif {
                        "Animated GIF   ·   12 fps"
                    } else {
                        "Animated WebP   ·   12 fps"
                    },
                    15,
                    SUB,
                    false,
                    true,
                );
            }
            let keys = [if self.hot[2] { 2 } else { 0 }, 1, 3];
            for (i, (a, g, title, accent, bg)) in [
                (
                    if film {
                        Action::Film(self.mode, false)
                    } else {
                        Action::Region
                    },
                    Region,
                    if film {
                        "Record region"
                    } else if self.prefs.auto_save {
                        "Select and save"
                    } else {
                        "Select region"
                    },
                    WHITE,
                    0x8667f5,
                ),
                (
                    if film {
                        Action::Film(self.mode, true)
                    } else {
                        Action::Full
                    },
                    Monitor,
                    "Full screen",
                    0x91bfff,
                    0x283450,
                ),
                (Action::Picker, Picker, "Color picker", MINT, 0x1e3937),
            ]
            .into_iter()
            .enumerate()
            {
                let u = i as i32 * (w + 16) / 3;
                let width = (i as i32 + 1) * (w + 16) / 3 - u - 16;
                let r = (u, 158, width, 168 + extra);
                let screen = offset(r, (x, y));
                self.buttons.push((screen, a));
                let hover = self.motion.hover(a, inside(screen, self.mouse));
                let lift = (hover * 4.).round() as i32;
                let state = unsafe { SaveDC(c.dc) };
                unsafe {
                    OffsetWindowOrgEx(c.dc, 0, lift, null_mut());
                }
                if i == 0 {
                    c.hero(u, 158, width, 168 + extra, hover)
                } else {
                    c.card(r, tint(INK, LIFT, hover), tint(EDGE, accent, hover), 18)
                }
                unsafe {
                    OffsetWindowOrgEx(c.dc, 0, -extra / 2, null_mut());
                }
                c.panel((u + 22, 179, 42, 42), bg, 12);
                c.glyph(g, u + 31, 188, accent);
                c.glyph(
                    Launch,
                    u + width - 44 + lift,
                    184 - lift,
                    if i == 0 {
                        WHITE
                    } else {
                        motion::tint(0x747789, WHITE, hover)
                    },
                );
                c.label((u + 22, 231, width - 34, 32), title, 21, TEXT, true, false);
                if film && i < 2 {
                    c.label(
                        (u + 22, 272, width - 28, 30),
                        if i == 0 {
                            "Click a window or drag an area"
                        } else if self.mode == Mode::Video && self.prefs.app_audio {
                            "Audio from the focused app"
                        } else {
                            "Record all displays"
                        },
                        14,
                        if i == 0 { WHITE } else { SUB },
                        false,
                        false,
                    )
                } else if !self.hot[keys[i]] {
                    c.label(
                        (u + 22, 276, 180, 26),
                        "Shortcut busy",
                        14,
                        0xffcf9b,
                        false,
                        false,
                    )
                } else {
                    let label = self.key_name(keys[i]);
                    let parts = label.split(" + ").collect::<Vec<_>>();
                    if parts.len() <= 3
                        && parts.iter().all(|s| {
                            matches!(*s, "Ctrl" | "Shift" | "Print Screen") || s.len() == 1
                        })
                        && label.len() < 19
                    {
                        c.keys(u + 22, 276, &parts, i == 0)
                    } else {
                        c.label(
                            (u + 22, 276, width - 32, 26),
                            &label,
                            13,
                            if i == 0 { WHITE } else { SUB },
                            true,
                            false,
                        )
                    }
                }
                unsafe {
                    RestoreDC(c.dc, state);
                }
            }
            c.card((0, 350 + extra, w, 94), INK, EDGE, 16);
            let folder = (w - 162, 376 + extra, 140, 42);
            let hit = offset(folder, (x, y));
            let hovered = self.motion.hover(Action::Folder, inside(hit, self.mouse));
            self.buttons.push((hit, Action::Folder));
            c.card(
                folder,
                tint(LIFT, 0x39374b, hovered),
                tint(0x41434f, LILAC, hovered),
                10,
            );
            c.glyph(Folder, w - 148, 385 + extra, LILAC);
            c.label(
                (w - 116, 376 + extra, 86, 42),
                "Open folder",
                15,
                TEXT,
                true,
                false,
            );
            if let Some((path, thumb)) = &self.last {
                let hit = (x + 12, y + 360 + extra, w - 190, 74);
                self.buttons.push((hit, Action::Open));
                c.panel((22, 366 + extra, 98, 62), BG, 8);
                c.blit(thumb, fit((26, 370 + extra, 90, 54), thumb.w, thumb.h));
                c.label(
                    (136, 367 + extra, w - 324, 26),
                    "Latest capture",
                    14,
                    SUB,
                    false,
                    false,
                );
                c.label(
                    (136, 393 + extra, w - 324, 32),
                    &path.file_name().unwrap().to_string_lossy(),
                    17,
                    tint(
                        TEXT,
                        LILAC,
                        self.motion.hover(Action::Open, inside(hit, self.mouse)),
                    ),
                    true,
                    false,
                );
            } else {
                c.panel((22, 375 + extra, 44, 44), 0x302943, 12);
                c.glyph(Save, 32, 385 + extra, LILAC);
                c.label(
                    (82, 367 + extra, w - 270, 26),
                    "Save location",
                    14,
                    SUB,
                    false,
                    false,
                );
                c.label(
                    (82, 393 + extra, w - 270, 32),
                    &format!("{}   /   {}", self.prefs.folder_label(), output::today()),
                    17,
                    TEXT,
                    true,
                    false,
                );
            }
        });
        if !self.settings && !self.status.is_empty() {
            out.label(
                (x, y + 445 + extra, w, 28),
                &self.status,
                14,
                0xffc089,
                false,
                false,
            )
        }
    }
}
fn offset((x, y, w, h): Box4, p: Pt) -> Box4 {
    (x + p.0, y + p.1, w, h)
}

impl Tool {
    fn icon_label(self) -> (Glyph, &'static str) {
        match self {
            Self::Pen => (Pen, "Pen"),
            Self::BlurBrush => (BlurBrush, "Blur brush"),
            Self::Box => (Box, "Rectangle"),
            Self::BlurRect => (BlurRect, "Blur rectangle"),
            Self::Arrow => (Arrow, "Arrow"),
            Self::Step => (Step, "Step"),
            Self::Text => (Text, "Text"),
            Self::Select => (Cursor, "Select"),
            Self::Eraser => (Eraser, "Eraser"),
        }
    }
}
impl App {
    pub fn over_toolbar(&self, p: Pt) -> bool {
        groups(self.bar_width)
            .iter()
            .any(|&(left, width)| inside((self.bar.0 + left, self.bar.1, width, BAR_H), p))
    }

    pub unsafe fn tool_menu(&mut self, pair: [Tool; 2]) -> Option<(Canvas, Pt)> {
        let widths = pair.map(|tool| match tool {
            Tool::BlurRect => 140,
            Tool::BlurBrush | Tool::Box => 114,
            _ => 84,
        });
        let width = widths[0] + widths[1] + 16;
        let center = motion::tool_x(pair[0]) as i32 + 16;
        let (x, y, _, _) = self.popup_area(center, width, 44, 44)?;
        let origin = (x, y);
        let menu = Canvas::new(width, 44);
        menu.ui((0, 0, width, 44), 3, |c| {
            c.panel((0, 0, width, 44), 0x161720, 0);
            let mut x = 5;
            for (tool, w) in pair.into_iter().zip(widths) {
                let (glyph, label) = tool.icon_label();
                let r = (x, 5, w, 34);
                let rect = offset(r, origin);
                self.buttons.push((rect, Action::ToolChoice(tool)));
                if inside(rect, self.mouse) {
                    c.panel(r, 0x363947, 10)
                } else if tool == self.tool {
                    c.panel(r, 0x40345f, 10)
                }
                c.glyph(glyph, x + 6, 10, TEXT);
                c.label((x + 31, 5, w - 35, 34), label, 14, TEXT, true, true);
                x += w + 6;
            }
        });
        Some((menu, origin))
    }
    pub fn toolbar(&mut self, out: &Canvas) -> Option<(i32, String)> {
        let s = self.shot.as_ref().unwrap();
        let origin = self.bar;
        let popup = self.palette.is_some() || self.fonts.is_some();
        let mouse =
            if s.edit.index.is_none() && s.active.as_ref().is_some_and(|m| m.tool != Tool::Text) {
                (-1, -1)
            } else {
                (self.mouse.0 - origin.0, self.mouse.1 - origin.1)
            };
        self.buttons.clear();
        let mut tip = None;
        let actions = out.w - 322;
        let wheel_x = palette::anchor(out.w);
        let [pen, arrow, rectangle] = self.variants;
        let button = |tool: Tool, help| {
            (
                motion::tool_x(tool) as i32,
                32,
                Action::Pick(tool),
                tool.icon_label().0,
                help,
            )
        };
        let outlined =
            self.outline_style().enabled || self.palette.as_ref().is_some_and(|p| p.is_outline());
        let presets = palette_layout(out.w).1;
        out.ui((0, 0, out.w, BAR_H), 3, |c| {
            c.panel((0, 0, out.w, BAR_H), 0x161720, 0);
            let marker = self.motion.value(Track::Tool, motion::tool_x(self.tool));
            c.panel((marker.round() as i32, 10, 32, 32), 0x40345f, 10);
            for (x, w, a, g, help) in [
                (3, 22, Action::Move, Grip, "Move toolbar   ·   Tab to hide"),
                button(
                    Tool::Select,
                    "Select   ·   Drag empty space to move the area",
                ),
                button(pen, ""),
                button(arrow, ""),
                button(rectangle, ""),
                button(Tool::Text, "Text   ·   Click to type"),
                button(Tool::Eraser, "Eraser   ·   Restore original pixels"),
                (
                    FONT_CENTER - 16,
                    32,
                    Action::Font,
                    Grip,
                    "Choose font, style and size",
                ),
                (
                    268,
                    50,
                    Action::Size,
                    Grip,
                    "Change brush, blur or text size",
                ),
                (
                    OUTLINE_CENTER - 16,
                    32,
                    Action::Outline,
                    Outline,
                    if outlined {
                        "Outline on   ·   Hold for color and thickness"
                    } else {
                        "Outline off   ·   Hold for color and thickness"
                    },
                ),
                (wheel_x - 13, 26, Action::Custom, Grip, "Choose any color"),
                (
                    actions + 6,
                    30,
                    Action::Reselect,
                    Region,
                    "Reselect area   ·   Ctrl + R     |     Move   ·   Space + drag",
                ),
                (actions + 38, 30, Action::Undo, Undo, "Undo   ·   Ctrl + Z"),
                (actions + 69, 30, Action::Redo, Redo, "Redo   ·   Ctrl + Y"),
                (
                    actions + 103,
                    50,
                    Action::Format,
                    Switch,
                    "Switch PNG / JPG",
                ),
                (
                    actions + 154,
                    32,
                    Action::Ocr,
                    ScanText,
                    "Copy text   ·   OCR",
                ),
                (
                    actions + 188,
                    32,
                    Action::Copy,
                    Copy,
                    "Copy and save   ·   Ctrl + C",
                ),
                (actions + 223, 60, Action::Save, Save, "Save   ·   Ctrl + S"),
                (
                    actions + 286,
                    30,
                    Action::Home,
                    Close,
                    "Cancel capture   ·   Esc",
                ),
            ] {
                let r = (x, 10, w, 32);
                self.buttons.push((offset(r, origin), a));
                let hover = !popup && inside(r, mouse);
                if hover {
                    let hint = match a {
                        Action::Pick(t) if t.group().is_some() => {
                            let [first, second] = TOOL_PAIRS[t.group().unwrap()];
                            let other = if t == first { second } else { first };
                            format!(
                                "{}   ·   Hold for {}",
                                t.icon_label().1,
                                other.icon_label().1
                            )
                        }
                        _ => help.to_string(),
                    };
                    tip = Some((x + w / 2, hint))
                }
                let disabled = match a {
                    Action::Undo => s.undo.is_empty() && s.active.is_none(),
                    Action::Redo => s.redo.is_empty(),
                    _ => false,
                };
                let active = a == Action::Pick(self.tool);
                let over = self.motion.hover(a, hover);
                let near = if matches!(a, Action::Pick(_)) {
                    (1. - (marker - x as f32).abs() / 34.).max(0.)
                } else {
                    0.
                };
                let fg = if disabled {
                    0x686b7d
                } else if matches!(a, Action::Pick(_)) {
                    tint(TEXT, LILAC, near)
                } else if a == Action::Outline && outlined {
                    LILAC
                } else if hover && a == Action::Home {
                    0xff9aab
                } else if a == Action::Move && !hover {
                    0x9092a5
                } else {
                    TEXT
                };
                if a == Action::Outline && outlined {
                    c.panel(r, tint(0x40345f, 0x514378, over), 10)
                } else if a == Action::Font && self.fonts.is_some() {
                    c.panel(r, 0x40345f, 10)
                } else if a == Action::Save {
                    c.panel(r, tint(VIOLET, 0x8865ff, over), 11)
                } else if a != Action::Custom && !disabled && !active && over > 0. && near == 0. {
                    c.panel(
                        r,
                        tint(
                            0x161720,
                            if a == Action::Home {
                                0x522936
                            } else {
                                0x363947
                            },
                            over,
                        ),
                        10,
                    );
                }
                match a {
                    Action::Font => c.label(r, "Aa", 17, fg, true, true),
                    Action::Custom => (),
                    _ if a.has_hold_menu() => {
                        c.glyph(g, x + 3, 13, fg);
                        c.line(
                            &[(x + 25, 39), (x + 29, 39), (x + 29, 35), (x + 25, 39)],
                            fg,
                            1,
                        );
                    }
                    Action::Size => {
                        let text = self.tool == Tool::Text
                            || s.active.as_ref().is_some_and(|m| m.tool == Tool::Text);
                        let tool = s.active.as_ref().map_or(self.tool, |m| m.tool);
                        let n = if text {
                            self.font.lfHeight.abs()
                        } else {
                            tool.width(self.size)
                        };
                        if !text && !tool.brush() {
                            c.panel((x + 9 - n / 2, 26 - n / 2, n, n), TEXT, n / 2);
                        }
                        c.label(
                            if text || tool.brush() {
                                r
                            } else {
                                (x + 15, 10, 35, 32)
                            },
                            &format!("{n} px"),
                            13,
                            TEXT,
                            true,
                            true,
                        )
                    }
                    Action::Format => {
                        c.label(
                            (x + 3, 10, 33, 32),
                            if self.jpg { "JPG" } else { "PNG" },
                            13,
                            TEXT,
                            true,
                            true,
                        );
                        c.line(&[(x + 39, 24), (x + 43, 28), (x + 47, 24)], SUB, 2)
                    }
                    Action::Save => c.label(
                        r,
                        if self.saving.is_some() {
                            "Saving"
                        } else {
                            "Save"
                        },
                        15,
                        WHITE,
                        true,
                        true,
                    ),
                    _ => c.glyph(g, x + w / 2 - 12, 14, fg),
                }
            }
            for x in [264, COLOR_DIVIDER, actions + 100] {
                c.panel((x, 16, 1, 20), 0x42434e, 0)
            }
        });
        for (slot, &i) in presets.iter().enumerate() {
            let col = COLORS[i];
            let x = wheel_x - (presets.len() - slot) as i32 * 26;
            let r = (x - 13, 10, 26, 32);
            self.buttons.push((offset(r, origin), Action::Color(col)));
            let hover = !popup && inside(r, mouse);
            if hover {
                tip = Some((
                    x,
                    format!(
                        "{}   ·   #{col:06X}",
                        ["Red", "Amber", "Green", "Blue", "Black", "White"][i]
                    ),
                ))
            }
            let selected = self.color == col;
            let over = self.motion.hover(Action::Color(col), hover);
            if selected || over > 0. {
                out.disc(
                    (x, 26),
                    12,
                    if selected {
                        WHITE
                    } else {
                        tint(0x161720, SUB, over)
                    },
                );
                out.disc((x, 26), 11, 0x161720);
            }
            let pop = if selected {
                (self.motion.phase(Track::Swatch) * std::f32::consts::PI).sin()
            } else {
                over
            };
            let r = 9 + pop.round() as i32;
            if i == 4 {
                out.disc((x, 26), r, 0x82869a)
            }
            out.disc((x, 26), r - i32::from(i == 4), col);
            if selected {
                out.stroke(
                    &[(x - 4, 26), (x - 1, 29), (x + 4, 23)],
                    if matches!(i, 1 | 2 | 5) { BG } else { WHITE },
                    2,
                );
            }
        }
        let wheel = palette::wheel(self.color, presets.iter().any(|&i| COLORS[i] == self.color));
        out.blit(&wheel, (wheel_x - 12, 14, 24, 24));
        if self.moving.is_some() || self.flyout.is_some() || popup {
            None
        } else if !self.status.is_empty() {
            Some((out.w / 2, self.status.clone()))
        } else if tip.is_none() && self.tool == Tool::Text && s.active.is_none() {
            Some((174, "Click to type   ·   Enter to finish".into()))
        } else {
            tip
        }
    }
}
impl Canvas {
    pub fn bubble(&mut self, p: Pt, width: i32, label: &str) {
        self.fade_bubble(p, width, label, 1.);
    }
    pub fn fade_bubble(&mut self, p: Pt, width: i32, label: &str, opacity: f32) {
        let chip = Canvas::new(width, 32);
        chip.ui((0, 0, width, 32), 2, |c| {
            c.panel((0, 0, width, 32), INK, 0);
            c.label((10, 0, width - 20, 32), label, 14, TEXT, true, true);
        });
        self.fade(&chip, p, (0, width), 12, opacity);
    }
    pub fn selection_hint(&self, auto_save: bool, ocr: bool) {
        self.ui((0, 0, 300, 44), 3, |c| {
            c.panel((0, 0, 300, 44), INK, 0);
            c.glyph(if ocr { ScanText } else { Region }, 16, 10, LILAC);
            c.label(
                (52, 0, 126, 44),
                if ocr {
                    "Drag to copy text"
                } else if auto_save {
                    "Drag to save"
                } else {
                    "Drag to select"
                },
                16,
                TEXT,
                true,
                false,
            );
            c.panel((174, 13, 1, 18), 0x444652, 0);
            c.label((191, 0, 94, 44), "Esc to cancel", 14, SUB, false, true);
        })
    }
    pub fn magnifier(&self, img: &Canvas, p: Pt, hint: &str) {
        self.ui((0, 0, LENS_W, LENS_H), 2, |c| {
            c.panel((0, 0, LENS_W, LENS_H), INK, 0);

            let col = img.pixel(p);
            for j in -4..=4 {
                for i in -4..=4 {
                    let rgb =
                        img.pixel(((p.0 + i).clamp(0, img.w - 1), (p.1 + j).clamp(0, img.h - 1)));
                    c.panel((9 + (i + 4) * 10, 9 + (j + 4) * 10, 10, 10), rgb, 0)
                }
            }
            c.panel((47, 47, 14, 14), BG, 1);
            c.panel((48, 48, 12, 12), WHITE, 1);
            c.panel((50, 50, 8, 8), col, 0);
            c.card((112, 17, 24, 24), col, 0x858596, 7);
            c.label(
                (144, 12, 106, 32),
                &format!("#{col:06X}"),
                19,
                TEXT,
                true,
                false,
            );
            c.label(
                (112, 44, 136, 24),
                &format!("{}, {}, {}", col >> 16, (col >> 8) & 255, col & 255),
                14,
                SUB,
                false,
                false,
            );
            c.label((112, 71, 136, 24), hint, 14, LILAC, true, false);
        })
    }
}
#[test]
fn ui_states() {
    let mut app = App::new();
    app.in_tray = true;
    let home = Canvas::new(832, 480);
    app.layout(&home);
    for mode in [Mode::Gif, Mode::Webp, Mode::Video] {
        app.mode = mode;
        app.prefs.app_audio = true;
        let recording = Canvas::new(831, 480);
        app.layout(&recording);
        assert_eq!(
            app.buttons.iter().any(|(_, a)| *a == Action::AppAudio),
            mode == Mode::Video
        );
        if mode == Mode::Video {
            println!(
                "{}",
                output::save(
                    &PathBuf::from("target"),
                    "app-audio",
                    false,
                    831,
                    480,
                    &recording.rgb()
                )
                .unwrap()
                .display()
            );
        }
        for full in [true, false] {
            assert!(app
                .buttons
                .iter()
                .any(|(_, a)| *a == Action::Film(mode, full)))
        }
    }
    app.mode = Mode::Image;
    let mut tray = Canvas::new(BAR_W + 64, 260);
    tray.panel((0, 0, tray.w, tray.h), 0x30313a, 0);
    let hint = Canvas::new(300, 44);
    hint.selection_hint(false, false);
    let lens = Canvas::new(LENS_W, LENS_H);
    let point = (162, 203);
    lens.magnifier(&home, point, "Click to copy");
    let thumb = Canvas::new(296, 164);
    thumb.blit(&home, fit((0, 0, 296, 164), home.w, home.h));
    app.last = Some((PathBuf::from("Snapink.png"), thumb));
    let work = Canvas::new(800, 500);
    app.shot = Some(Shot {
        original: work.crop((0, 0, 800, 500)),
        work,
        name: "demo".into(),
        marks: vec![],
        edit: Default::default(),
        undo: vec![],
        redo: vec![],
        active: None,
        view: (0, 0, 800, 500),
    });
    for (bar_width, presets) in PALETTES.into_iter().rev() {
        let toolbar = Canvas::new(bar_width, BAR_H);
        app.toolbar(&toolbar);
        assert_eq!(
            app.buttons
                .iter()
                .filter(|(_, a)| matches!(a, Action::Color(_)))
                .count(),
            presets.len()
        );
        assert!(app
            .buttons
            .iter()
            .any(|(r, a)| *a == Action::Outline && r.0 + r.2 < COLOR_DIVIDER));
        assert!(app
            .buttons
            .iter()
            .filter(|(_, a)| matches!(a, Action::Color(_) | Action::Custom))
            .all(|(r, _)| r.0 > COLOR_DIVIDER));
        let left = |action| app.buttons.iter().find(|(_, a)| *a == action).unwrap().0 .0;
        assert_eq!(left(Action::Font) - left(Action::Pick(Tool::Eraser)), 34);
        assert!(!app
            .buttons
            .iter()
            .any(|(_, a)| matches!(a, Action::Pick(Tool::BlurBrush | Tool::BlurRect))));
        for (i, (r, _)) in app.buttons.iter().enumerate() {
            assert!(r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= bar_width && r.1 + r.3 <= BAR_H);
            assert!(groups(bar_width)
                .iter()
                .any(|&(left, width)| r.0 >= left && r.0 + r.2 <= left + width));
            assert_eq!(r.1 * 2 + r.3, BAR_H);
            for (q, _) in &app.buttons[..i] {
                assert!(
                    q.0 + q.2 <= r.0 || r.0 + r.2 <= q.0 || q.1 + q.3 <= r.1 || r.1 + r.3 <= q.1
                )
            }
        }

        if bar_width == BAR_W {
            for (left, width) in groups(BAR_W) {
                tray.float(&toolbar, (32 + left, 26), (left, width), 17)
            }
        }
    }
    tray.float(&hint, (50, 150), (0, 300), 20);
    tray.float(&lens, (468, 120), (0, LENS_W), 14);
    let dir = PathBuf::from("target");
    println!(
        "{}",
        output::save(
            &dir,
            "controls",
            false,
            tray.w as _,
            tray.h as _,
            &tray.rgb()
        )
        .unwrap()
        .display()
    );
    app.shot = None;
    app.jpg = true;
    app.layout(&home);
    println!(
        "{}",
        output::save(
            &dir,
            "compact",
            false,
            home.w as _,
            home.h as _,
            &home.rgb()
        )
        .unwrap()
        .display()
    );
}

impl App {
    fn setting_button(&mut self, c: &Canvas, o: Pt, r: Box4, a: Action, text: &str) {
        let hit = offset(r, o);
        self.buttons.push((hit, a));
        let hover = self.motion.hover(a, inside(hit, self.mouse));
        let recording = matches!(a,Action::Record(i) if self.recording==Some(i));
        let busy = matches!(a,Action::Record(i) if !self.hot[i]);
        c.card(
            r,
            if recording {
                0x423865
            } else {
                tint(LIFT, 0x39374b, hover)
            },
            if recording {
                LILAC
            } else {
                tint(0x444551, LILAC, hover)
            },
            9,
        );
        c.label(
            r,
            text,
            14,
            if recording {
                LILAC
            } else if busy {
                0xffc089
            } else {
                TEXT
            },
            true,
            true,
        )
    }
    fn preferences_page(&mut self, c: &Canvas, o: Pt, w: i32, extra: i32) {
        let left = w / 2 + 16;
        let right = left + 16;
        c.label((0, 0, 240, 52), "Settings", 27, TEXT, true, false);
        c.label(
            (122, 2, 120, 50),
            concat!("v", env!("CARGO_PKG_VERSION")),
            14,
            SUB,
            false,
            false,
        );
        let updates = (w - 472, 5, 210, 40);
        let hit = offset(updates, o);
        self.buttons.push((hit, Action::AutoUpdates));
        let slide = self.motion.value(
            Track::Switch(Action::AutoUpdates),
            self.prefs.updates as u8 as f32,
        );
        c.label(
            (w - 464, 5, 147, 40),
            "Auto-check updates",
            15,
            if inside(hit, self.mouse) { LILAC } else { SUB },
            true,
            false,
        );
        c.panel((w - 314, 13, 44, 24), tint(0x545664, VIOLET, slide), 12);
        c.panel(
            (w - 311 + (slide * 20.).round() as i32, 16, 18, 18),
            WHITE,
            9,
        );
        self.setting_button(
            c,
            o,
            (w - 255, 5, 130, 40),
            Action::CheckUpdates,
            &self.updates.button(),
        );
        self.setting_button(c, o, (w - 112, 5, 112, 40), Action::Settings, "Done");
        c.card((0, 72, left, 248 + extra), INK, EDGE, 16);
        c.label(
            (20, 82, 200, 38),
            "Capture shortcuts",
            18,
            TEXT,
            true,
            false,
        );
        for (j, i) in [2, 1, 3, 4, 0].into_iter().enumerate() {
            let y = 121 + j as i32 * 38 + (2 * j as i32 + 1) * extra / 10;
            c.label((20, y, 138, 32), settings::NAMES[i], 15, SUB, false, false);
            let label = if self.recording == Some(i) {
                "Press keys…".into()
            } else {
                self.prefs.keys[i].label()
            };
            self.setting_button(c, o, (left - 215, y, 195, 32), Action::Record(i), &label);
        }
        c.card((right, 72, w - right, 248 + extra), INK, EDGE, 16);
        c.label(
            (right + 20, 82, 210, 38),
            "Capture & system",
            18,
            TEXT,
            true,
            false,
        );
        for (i, (a, on, title, desc)) in [
            (
                Action::AutoSave,
                self.prefs.auto_save,
                "Auto-save after selection",
                "Save region screenshots without editing.",
            ),
            (
                Action::Optimize,
                self.prefs.optimize,
                "Always optimize",
                "Compress images and recordings.",
            ),
            (
                Action::Startup,
                self.prefs.startup,
                "Start with Windows",
                "Launch in the tray at sign-in.",
            ),
            (
                Action::Notify,
                self.prefs.native,
                "Windows notifications",
                "Show captures and colors in Windows.",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 118 + i as i32 * 49 + (2 * i as i32 + 1) * extra / 8;
            let hit = offset((right + 8, y - 2, w - right - 16, 48), o);
            self.buttons.push((hit, a));
            let hover = self.motion.hover(a, inside(hit, self.mouse));
            c.panel(
                (right + 8, y - 2, w - right - 16, 48),
                tint(INK, LIFT, hover),
                10,
            );
            let slide = self.motion.value(Track::Switch(a), on as u8 as f32);
            c.label(
                (right + 20, y, w - right - 94, 23),
                title,
                16,
                TEXT,
                true,
                false,
            );
            c.label(
                (right + 20, y + 21, w - right - 40, 21),
                desc,
                13,
                SUB,
                false,
                false,
            );
            c.panel((w - 64, y + 5, 44, 24), tint(0x545664, VIOLET, slide), 12);
            c.panel(
                (w - 61 + (20. * slide).round() as i32, y + 8, 18, 18),
                WHITE,
                9,
            );
        }

        c.card((0, 336 + extra, left, 82), INK, EDGE, 14);
        c.label(
            (20, 348 + extra, left - 220, 28),
            "Save folder",
            16,
            TEXT,
            true,
            false,
        );
        c.label(
            (20, 379 + extra, left - 40, 28),
            &format!("{}   /   YYYY-MM-DD", self.prefs.folder_label()),
            14,
            SUB,
            false,
            false,
        );
        if self.prefs.root.is_some() {
            self.setting_button(
                c,
                o,
                (left - 202, 346 + extra, 80, 32),
                Action::Pictures,
                "Reset",
            )
        }
        self.setting_button(
            c,
            o,
            (left - 112, 346 + extra, 96, 32),
            Action::Browse,
            "Browse…",
        );
        c.card((right, 336 + extra, w - right, 82), INK, EDGE, 14);
        c.label(
            (right + 20, 342 + extra, w - right - 40, 28),
            "On notification click",
            16,
            TEXT,
            true,
            false,
        );
        let action = Action::RevealOnClick;
        let reveal = self.prefs.reveal_on_click;
        let slide = self
            .motion
            .value(Track::Switch(action), reveal as u8 as f32);
        let x = right + 16;
        let y = 371 + extra;
        let width = w - right - 32;
        let split = width * 2 / 5;
        c.card((x, y, width, 36), BG, EDGE, 10);
        let choices = [
            ((x + 3, y + 3, split - 4, 30), "Open file"),
            (
                (x + split + 1, y + 3, width - split - 4, 30),
                "Show in Explorer",
            ),
        ];
        let other = choices[(!reveal) as usize].0;
        let hit = offset(other, o);
        self.buttons.push((hit, action));
        let hover = self.motion.hover(action, inside(hit, self.mouse));
        c.panel(other, tint(BG, LIFT, hover), 8);
        let dx = ((split - 2) as f32 * slide).round() as i32;
        let dw = ((width - 2 * split) as f32 * slide).round() as i32;
        c.card(
            (x + 3 + dx, y + 3, split - 4 + dw, 30),
            0x423865,
            0x685499,
            8,
        );
        for ((r, text), active) in choices.into_iter().zip([1. - slide, slide]) {
            c.label(r, text, 14, tint(SUB, 0xebe5ff, active), true, true);
        }
        let hint = if !self.status.is_empty() {
            &self.status
        } else if self.recording.is_some() {
            "Press a shortcut, or press Esc to cancel."
        } else if !self.updates.message.is_empty() {
            &self.updates.message
        } else if self.updates.available.is_some() {
            "Choose Update to download the new version and restart Snapink."
        } else {
            "Click a shortcut to change it. Changes save automatically."
        };
        c.label(
            (0, 423 + extra, w, 30),
            hint,
            14,
            if self.status.is_empty() {
                SUB
            } else {
                0xffc089
            },
            false,
            false,
        );
    }
}
#[test]
fn page_margins_and_hit_targets() {
    let mut app = App::new();
    for (width, height) in [(760, 480), (832, 480), (941, 601)] {
        let page = Canvas::new(width, height);
        for settings in [false, true] {
            app.settings = settings;
            app.layout(&page);
            for &((x, y, w, h), _) in &app.buttons {
                assert!(x >= 16 && x + w <= width - 16 && y >= 10 && y + h <= height - 10);
            }
            let rect = |action| app.buttons.iter().find(|(_, a)| *a == action).unwrap().0;
            let (x, _, w, _) = rect(Action::Settings);
            assert_eq!(width - x - w, 16);
            if !settings {
                let (x, _, _, _) = rect(Action::Region);
                assert_eq!(x, 16);
                let (x, _, w, _) = rect(Action::Picker);
                assert_eq!(width - x - w, 16);
            }
        }
    }
}

#[test]
fn settings_page() {
    let mut app = App::new();
    app.settings = true;
    app.prefs.startup = true;
    app.prefs.auto_save = true;
    let page = Canvas::new(832, 480);
    app.layout(&page);
    assert_eq!(app.buttons.len(), 14);
    println!(
        "{}",
        output::save(
            &PathBuf::from("target"),
            "preferences",
            false,
            832,
            480,
            &page.rgb()
        )
        .unwrap()
        .display()
    );
}
