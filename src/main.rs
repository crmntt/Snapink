#![windows_subsystem = "windows"]
mod audio;
mod canvas;
mod cursor;
mod editor;
mod effects;
mod fonts;
mod ink;
mod palette;
const HOLD: usize = 72;
mod motion;
mod notifications;
use motion::{tint, Track};
mod http;
mod installer;
mod ocr;
mod output;
mod recorder;
use recorder::Mode;
mod overlay;
mod selection;
mod settings;
mod shortcut;
mod styles;
mod tray;
mod ui;
mod updates;
use canvas::*;
use std::{
    path::PathBuf,
    ptr::null_mut,
    sync::mpsc::{self, Receiver},
};
use styles::OutlineStyle;
use ui::*;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::DataExchange::*,
    System::{Com::CoTaskMemFree, LibraryLoader::*, SystemInformation::*, Threading::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const WHITE: u32 = 0xffffff;
const COLORS: [u32; 6] = [0xff395d, 0xffb000, 0x00bf8c, 0x3465ff, 0x111322, WHITE];
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Select,
    Eraser,
    BlurRect,
    BlurBrush,
    Step,
    Pen,
    Arrow,
    Box,
    Text,
}
// Each toolbar slot keeps its last choice until the user switches it back.
const TOOL_PAIRS: [[Tool; 2]; 3] = [
    [Tool::Pen, Tool::BlurBrush],
    [Tool::Arrow, Tool::Step],
    [Tool::Box, Tool::BlurRect],
];
impl Tool {
    fn group(self) -> Option<usize> {
        TOOL_PAIRS.iter().position(|pair| pair.contains(&self))
    }
}
#[derive(Clone)]
struct Mark {
    font: LOGFONTW,
    tool: Tool,
    pts: Vec<Pt>,
    color: u32,
    outline: OutlineStyle,
    size: i32,
    text: Vec<u16>,
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Font,
    Custom,
    ToolChoice(Tool),
    Mode(Mode),
    Film(Mode, bool),
    AppAudio,
    AutoSave,
    AutoUpdates,
    CheckUpdates,
    Optimize,
    Settings,
    Record(usize),
    Startup,
    Notify,
    RevealOnClick,
    Browse,
    Pictures,
    Move,
    Reselect,
    Picker,
    Ocr,
    Region,
    Full,
    Format,
    Folder,
    Save,
    Copy,
    Undo,
    Redo,
    Size,
    Outline,
    Color(u32),
    Pick(Tool),
    Open,
    Home,
}
impl Action {
    fn has_hold_menu(self) -> bool {
        self == Self::Outline || matches!(self, Self::Pick(tool) if tool.group().is_some())
    }
}
struct Shot {
    original: Canvas,
    work: Canvas,
    name: String,
    marks: Vec<Mark>,
    edit: editor::Edit,
    undo: Vec<editor::Change>,
    redo: Vec<editor::Change>,
    active: Option<Mark>,
    view: Box4,
}
impl Shot {
    fn point(&self, (px, py): Pt) -> Pt {
        let (x, y, w, h) = self.view;
        (
            ((px - x) * self.work.w / w).clamp(0, self.work.w - 1),
            ((py - y) * self.work.h / h).clamp(0, self.work.h - 1),
        )
    }
}
struct Desktop {
    picker: bool,
    image: Canvas,
    frame: Canvas,
    origin: Pt,
    start: Option<Pt>,
    end: Pt,
}
struct App {
    font: LOGFONTW,
    palette: Option<palette::Palette>,
    fonts: Option<fonts::Picker>,
    pointers: cursor::Pointers,
    variants: [Tool; TOOL_PAIRS.len()],
    holding: Option<Action>,
    flyout: Option<[Tool; 2]>,
    mode: Mode,
    pending: Option<Mode>,
    controls: HWND,
    session: Option<recorder::Session>,
    shade: Option<Canvas>,
    meter: u8,
    image_progress: std::sync::Arc<std::sync::atomic::AtomicU8>,
    motion: motion::Motion,
    banner: Option<windows::UI::Notifications::ToastNotification>,
    sequence: usize,
    prefs: settings::Preferences,
    updates: updates::Updates,
    settings: bool,
    recording: Option<usize>,
    main: HWND,
    overlay: HWND,
    outline: HWND,
    hot: [bool; settings::NAMES.len()],
    ocr_select: bool,
    ocr_worker: ocr::Worker,
    ocr_job: Option<ocr::Job>,
    #[cfg(test)]
    ocr_text: Option<String>,
    icon: HICON,
    in_tray: bool,
    bar: Pt,
    bar_width: i32,
    moving: Option<Pt>,
    targets: selection::Targets,
    adjust: Option<selection::Adjustment>,
    hide_bar: bool,
    lens: Option<Pt>,
    shot: Option<Shot>,
    desktop: Option<Desktop>,
    last: Option<(PathBuf, Canvas)>,
    copied: Option<bool>,
    saving: Option<Receiver<std::io::Result<PathBuf>>>,
    tool: Tool,
    color: u32,
    size: i32,
    jpg: bool,
    status: String,
    buttons: Vec<(Box4, Action)>,
    mouse: Pt,
}
unsafe fn client(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    (r.right, r.bottom)
}
impl App {
    unsafe fn paint(&mut self, hw: HWND) {
        let (w, h) = client(hw);
        if w < 1 || h < 1 || (hw == self.main && self.desktop.is_some()) {
            return;
        }
        if IsIconic(hw) != 0 {
            return;
        }
        let dc = GetDC(hw);
        if hw == self.outline {
            if let Some(session) = &self.session {
                session.paint_outline(dc, w, h);
            }
        } else if hw == self.controls {
            if let Some(s) = &self.session {
                let c = Canvas::new(w, h);
                s.draw(&c);
                BitBlt(dc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
            }
        } else if hw == self.overlay {
            self.paint_overlay(dc);
        } else {
            let c = Canvas::new(w, h);
            self.draw_page(&c);
            BitBlt(dc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
        }
        ReleaseDC(hw, dc);
    }
    unsafe fn draw_page(&mut self, c: &Canvas) {
        let (w, h) = (c.w, c.h);
        self.layout(c);
        let t = self.motion.value(Track::Page, 1.);
        if t < 1. {
            let shift = ((1. - t) * 16.).round() as i32;
            let x = if self.settings { shift } else { -shift };
            let page = Canvas::new(w, h);
            if let Some(old) = self
                .motion
                .previous
                .as_ref()
                .filter(|old| old.w == w && old.h == h)
            {
                BitBlt(page.dc, 0, 0, w, h, old.dc, 0, 0, SRCCOPY);
            } else {
                page.panel((0, 0, w, h), BG, 0);
            }
            GdiAlphaBlend(
                page.dc,
                x,
                0,
                w,
                h,
                c.dc,
                0,
                0,
                w,
                h,
                BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: (255. * t) as u8,
                    AlphaFormat: 0,
                },
            );
            BitBlt(c.dc, 0, 0, w, h, page.dc, 0, 0, SRCCOPY);
        } else {
            self.motion.previous = None;
        }
    }
    unsafe fn capture(&mut self, action: Action) {
        if self.desktop.is_some() || self.saving.is_some() || self.ocr_job.is_some() {
            return;
        }
        self.recording = None;
        self.moving = None;
        self.lens = None;
        self.status.clear();
        self.motion.reset(self.main);
        self.shot = None;
        self.buttons.clear();
        ShowWindow(self.main, SW_HIDE);
        DwmFlush();
        let (x, y, w, h) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        self.targets = if action == Action::Picker {
            selection::Targets::default()
        } else {
            selection::Targets::snapshot((x, y, w, h))
        };
        self.ocr_select = action == Action::Ocr;
        self.pending = if let Action::Film(mode, full) = action {
            if full {
                self.begin_film((x, y, w, h), mode, self.targets.focused);
                return;
            }
            Some(mode)
        } else {
            None
        };
        let image = Canvas::new(w, h);
        let screen = GetDC(null_mut());
        let ok = BitBlt(image.dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
        ReleaseDC(null_mut(), screen);
        if ok == 0 {
            self.status = "Capture failed. Try again.".into();
            self.show();
            return;
        }
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let picker = action == Action::Picker;
        self.shade = if action == Action::Region || self.ocr_select {
            let mut dim = image.crop((0, 0, w, h));
            dim.darken();
            Some(dim)
        } else {
            None
        };
        let frame = Canvas::new(w, h);
        self.desktop = Some(Desktop {
            image,
            frame,
            origin: (x, y),
            picker,
            start: None,
            end: (
                (cursor.x - x).clamp(0, w - 1),
                (cursor.y - y).clamp(0, h - 1),
            ),
        });
        if action == Action::Region || self.ocr_select || self.pending.is_some() {
            self.targets.point(self.desktop.as_ref().unwrap().end);
            self.motion.play(self.main, Track::Hint, 0., 1., 160);
        }
        if action == Action::Full {
            self.edit_region((0, 0, w, h))
        }
        SetWindowPos(self.overlay, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
        SetForegroundWindow(self.overlay);
        self.precision_cursor(false);
        self.paint(self.overlay);
    }
    unsafe fn show(&mut self) {
        self.motion.reset(self.main);
        self.motion.play(self.main, Track::Page, 0., 1., 175);
        ShowWindow(self.main, SW_RESTORE);
        SetForegroundWindow(self.main);
        InvalidateRect(self.main, null_mut(), 0);
    }
    unsafe fn open(&mut self, path: &std::path::Path) {
        use std::os::windows::ffi::OsStrExt;
        let p: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        if ShellExecuteW(
            self.main,
            null_mut(),
            p.as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOW,
        ) as usize
            <= 32
        {
            self.status = "Could not open the file or folder.".into();
            self.show()
        }
    }
    unsafe fn act(&mut self, a: Action) {
        if self.saving.is_some() {
            return;
        }
        self.status.clear();
        let styling = matches!(
            a,
            Action::Outline | Action::Color(_) | Action::Custom | Action::Font | Action::Size
        );
        if !styling {
            self.finish_mark()
        }
        match a {
            Action::Reselect => self.begin_adjust(selection::Handle::New, self.mouse),
            Action::Custom => {
                self.open_palette();
                return;
            }
            Action::Font => {
                self.open_fonts();
                return;
            }
            Action::Mode(mode) => self.mode = mode,
            Action::CheckUpdates => self.check_update(true),
            Action::AutoUpdates
            | Action::AppAudio
            | Action::AutoSave
            | Action::Optimize
            | Action::Settings
            | Action::Record(_)
            | Action::Startup
            | Action::Notify
            | Action::RevealOnClick
            | Action::Browse
            | Action::Pictures => {
                let from = if a == Action::Settings && self.motion.enabled {
                    let (w, h) = client(self.main);
                    // Only the app's own rendered page participates in a crossfade.
                    if w > 0 && h > 0 && w as i64 * h as i64 <= 4_000_000 {
                        let old = Canvas::new(w, h);
                        self.draw_page(&old);
                        Some(old)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Err(e) = self.preference(a) {
                    self.status = e.to_string()
                } else if a == Action::Settings {
                    self.motion.reset(self.main);
                    self.motion.previous = from;
                    self.motion.play(self.main, Track::Page, 0., 1., 185);
                } else {
                    let to = match a {
                        Action::AutoUpdates => {
                            self.start_updates();
                            self.prefs.updates
                        }
                        Action::AppAudio => self.prefs.app_audio,
                        Action::AutoSave => self.prefs.auto_save,
                        Action::Optimize => self.prefs.optimize,
                        Action::Startup => self.prefs.startup,
                        Action::Notify => self.prefs.native,
                        Action::RevealOnClick => self.prefs.reveal_on_click,
                        _ => return,
                    } as u8 as f32;
                    self.motion
                        .play(self.main, Track::Switch(a), 1. - to, to, 160);
                }
            }
            Action::Ocr if self.shot.is_some() => {
                let pixels = ocr::image_data(&self.shot.as_ref().unwrap().work);
                self.start_ocr(pixels);
            }
            Action::Film(_, _) | Action::Full | Action::Region | Action::Picker | Action::Ocr => {
                self.capture(a)
            }
            Action::Format => {
                self.jpg = !self.jpg;
                let to = self.jpg as u8 as f32;
                self.motion
                    .play(self.main, Track::Switch(a), 1. - to, to, 165);
            }
            Action::Folder => match self.prefs.location() {
                Ok(p) => {
                    let d = p.join(output::today());
                    self.open(if d.is_dir() { &d } else { &p })
                }
                Err(e) => self.status = e.to_string(),
            },
            Action::Open => {
                if let Some((p, _)) = &self.last {
                    self.open(&p.clone())
                }
            }
            Action::Home => self.return_to_tray(),
            Action::Size
                if self.tool == Tool::Text
                    || self
                        .shot
                        .as_ref()
                        .and_then(|s| s.active.as_ref())
                        .is_some_and(|m| m.tool == Tool::Text) =>
            {
                self.font.lfHeight = -match self.font.lfHeight.abs() {
                    0..=19 => 20,
                    20..=31 => 32,
                    32..=47 => 48,
                    48..=63 => 64,
                    _ => 16,
                };
                self.remember(|style, app| style.font(app.font));
            }
            Action::Size => {
                self.size = match self.size {
                    4 => 8,
                    8 => 12,
                    12 => 2,
                    _ => 4,
                };
                self.remember(|style, app| style.stroke(app.size));
            }
            Action::Outline => {
                let mut outline = self.outline_style();
                outline.enabled = !outline.enabled;
                self.remember(|style, _| style.outline = outline);
            }
            Action::Color(c) => {
                self.color = c;
                self.remember(|style, _| style.ink(c));
                self.motion.play(self.main, Track::Swatch, 0., 1., 170);
            }
            Action::Pick(t) | Action::ToolChoice(t) => {
                if let Some(group) = t.group() {
                    self.variants[group] = t;
                }
                self.motion.play(
                    self.main,
                    Track::Tool,
                    motion::tool_x(self.tool),
                    motion::tool_x(t),
                    155,
                );
                self.tool = t;
            }
            _ => {
                if let Some(s) = &mut self.shot {
                    match a {
                        Action::Undo | Action::Redo => s.history(a == Action::Undo),
                        Action::Copy | Action::Save => {
                            self.copied = (a == Action::Copy).then(|| s.work.copy(self.main));
                            let (tx, rx) = mpsc::channel();
                            self.saving = Some(rx);
                            let rgb = s.work.rgb();
                            let (w, h, name, jpg) = (s.work.w, s.work.h, s.name.clone(), self.jpg);
                            #[cfg(not(test))]
                            let root = self.prefs.location();
                            let optimize = self.prefs.optimize;
                            let progress = self.image_progress.clone();
                            progress.store(1, std::sync::atomic::Ordering::Relaxed);
                            std::thread::spawn(move || {
                                #[cfg(test)]
                                let root: std::io::Result<PathBuf> =
                                    Ok(PathBuf::from("target/smoke"));
                                let result = root.and_then(|p| {
                                    output::encode(
                                        &p.join(output::today()),
                                        &name,
                                        jpg,
                                        w as _,
                                        h as _,
                                        &rgb,
                                        optimize,
                                        Some(&progress),
                                    )
                                });
                                let _ = tx.send(result);
                            });
                            SetTimer(self.main, 1, 30, None);
                        }
                        _ => (),
                    }
                }
            }
        }
        if styling {
            if let Some(s) = &mut self.shot {
                if let Some(m) = &mut s.active {
                    match a {
                        Action::Size if m.tool != Tool::Text => m.size = self.size,
                        Action::Size if m.tool == Tool::Text => m.font = self.font,
                        Action::Outline if !m.tool.effect() => {
                            m.outline = self.prefs.styles.outline
                        }
                        Action::Color(_) => m.color = self.color,
                        _ => return,
                    }
                    s.edit.dirty = true;
                    s.render()
                }
            }
        }
    }
    unsafe fn saved(&mut self) {
        let Some(rx) = &self.saving else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                self.tray_progress(
                    self.image_progress
                        .load(std::sync::atomic::Ordering::Relaxed),
                );
                return;
            }
            Err(_) => Err(std::io::Error::other("Encoder stopped")),
        };
        self.saving = None;
        self.tray_progress(255);
        KillTimer(self.main, 1);
        match result {
            Err(e) => {
                self.hide_bar = false;
                self.status = match self.copied {
                    Some(true) => format!("Copied. Save failed — {e}"),
                    Some(false) => format!("Copy and save failed — {e}"),
                    None => format!("Save failed — {e}"),
                };
                // A quick save hides the overlay while encoding. Keep the frozen
                // capture available for a retry or a clipboard copy on failure.
                if IsWindowVisible(self.overlay) == 0 {
                    ShowWindow(self.overlay, SW_SHOW);
                    SetForegroundWindow(self.overlay);
                    self.paint(self.overlay);
                }
            }
            Ok(path) => {
                let s = self.shot.take().unwrap();
                let (_, _, w, h) = fit((0, 0, 296, 164), s.work.w, s.work.h);
                let thumb = Canvas::new(w, h);
                thumb.blit(&s.work, (0, 0, w, h));
                self.return_to_tray();
                self.notify_saved(path, thumb, false);
            }
        }
    }
    unsafe fn input(&mut self, m: &MSG) {
        let hw = m.hwnd;
        let k = m.wParam as u16;
        let p = (m.lParam as i16 as i32, (m.lParam >> 16) as i16 as i32);
        let msg = m.message;
        if hw == self.main && msg == WM_TIMER && m.wParam == ocr::POLL {
            self.poll_ocr();
            return;
        }
        if hw == self.main && msg == WM_TIMER && m.wParam == updates::POLL {
            self.finish_update();
            return;
        }
        if hw == self.main && msg == updates::INSTALL {
            if self.updates.available.is_some() && self.updates.banner.is_some() {
                self.check_update(true);
            }
            return;
        }
        if hw == self.main && msg == updates::SHOW && !self.update_busy() {
            self.settings = true;
            self.status.clear();
            self.show();
            return;
        }
        if hw == self.main && msg == WM_TIMER && m.wParam == updates::CHECK {
            self.check_update(false);
            return;
        }
        if msg == motion::SETTINGS_CHANGED {
            self.motion_settings();
            return;
        }
        if msg == WM_TIMER && hw == self.main && m.wParam == motion::FRAME {
            self.frame();
            return;
        }
        if msg == REDRAW {
            if hw == self.overlay {
                self.lens = None
            }
            self.paint(hw);
            return;
        }
        if msg == tray::RESTORE {
            self.tray(NIM_ADD, "");
            self.meter = 255;
            return;
        }
        if self.session.is_some() {
            self.film_input(m, p);
            return;
        }
        if msg == notifications::OPEN {
            if self.sequence == m.wParam && self.desktop.is_none() && self.banner.is_some() {
                if !self.prefs.reveal_on_click {
                    self.act(Action::Open)
                } else if let Some((path, _)) = &self.last {
                    if !notifications::reveal(path) {
                        self.status = "Couldn’t select the saved file in File Explorer.".into();
                        self.show();
                    }
                }
            }
            return;
        }
        if hw == self.main && msg == WM_TIMER && m.wParam == 1 {
            self.saved();
            if self.saving.is_none() && self.shot.is_some() {
                InvalidateRect(self.overlay, null_mut(), 0);
            }
            return;
        }
        if self.saving.is_some() {
            return;
        }
        if self.ocr_job.is_some() && hw == self.overlay {
            if msg == WM_KEYDOWN && k == VK_ESCAPE {
                self.cancel_ocr();
            }
            return;
        }
        if self.ocr_job.is_some() && msg == WM_HOTKEY {
            return;
        }
        if hw == self.overlay && self.fonts.is_some() {
            self.font_input(msg, m.wParam, p);
            return;
        }
        if hw == self.overlay && self.palette.is_some() {
            self.palette_input(msg, k, p);
            return;
        }
        if hw == self.overlay && (self.shot.is_none() || self.adjust.is_some()) {
            if msg == WM_MOUSEMOVE {
                if let Some(drag) = self
                    .adjust
                    .as_ref()
                    .filter(|d| d.handle != selection::Handle::New)
                {
                    SetCursor(LoadCursorW(null_mut(), drag.handle.cursor()));
                } else {
                    self.precision_cursor(false)
                }
            }
            self.select_input(msg, k, p);
            return;
        }
        if hw == self.main && self.desktop.is_some() {
            return;
        }
        if hw == self.main && self.settings {
            if GetForegroundWindow() != self.main {
                self.recording = None;
            }
            if let Some(i) = self.recording {
                if msg == WM_KEYDOWN
                    || msg == WM_SYSKEYDOWN
                    || msg == WM_HOTKEY
                    || ((msg == WM_KEYUP || msg == WM_SYSKEYUP) && k == VK_SNAPSHOT)
                {
                    self.record_key(i, msg, k);
                    InvalidateRect(hw, null_mut(), 0);
                    return;
                }
                if matches!(msg, CLOSE | WM_LBUTTONDOWN | tray::MENU) {
                    self.recording = None;
                }
            } else if msg == WM_KEYDOWN && k == VK_ESCAPE {
                self.act(Action::Settings);
                InvalidateRect(hw, null_mut(), 0);
                return;
            }
        }
        if hw == self.overlay {
            if self.holding.is_some()
                && (msg == WM_LBUTTONUP
                    || msg == WM_TIMER && m.wParam == HOLD
                    || msg == CLOSE
                    || msg == WM_KEYDOWN)
            {
                let held = self.holding.take().unwrap();
                KillTimer(hw, HOLD);
                if GetCapture() == hw {
                    ReleaseCapture();
                    if held == Action::Outline && matches!(msg, WM_TIMER | WM_LBUTTONUP) {
                        if msg == WM_TIMER {
                            self.open_outline();
                        } else if self
                            .buttons
                            .iter()
                            .any(|(r, a)| *a == held && inside(*r, p))
                        {
                            self.act(held);
                        }
                        self.paint(hw);
                        return;
                    }
                    if msg == WM_TIMER {
                        self.flyout = self.tool.group().map(|i| TOOL_PAIRS[i]);
                        self.paint(hw);
                        return;
                    }
                }
            }
            if self.flyout.is_some()
                && matches!(
                    msg,
                    WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KEYDOWN | CLOSE | WM_RBUTTONDOWN
                )
            {
                let choice = self
                    .buttons
                    .iter()
                    .find(|(r, _)| inside(*r, p))
                    .map(|b| b.1);
                if msg == WM_LBUTTONUP && !matches!(choice, Some(Action::ToolChoice(_))) {
                    return;
                }
                self.flyout = None;
                if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP) {
                    if let Some(a @ Action::ToolChoice(_)) = choice {
                        self.act(a)
                    }
                }
                self.paint(hw);
                return;
            }
        }
        if hw == self.overlay && self.moving.is_some() {
            match msg {
                WM_LBUTTONUP | CLOSE | WM_KEYDOWN if msg != WM_KEYDOWN || k == VK_ESCAPE => {
                    self.moving = None;
                    ReleaseCapture();
                }
                WM_MOUSEMOVE => {
                    if GetCapture() != hw {
                        self.moving = None;
                        return;
                    }
                    let delta = self.moving.unwrap();
                    let d = self.desktop.as_ref().unwrap();
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                    self.bar = (
                        (p.0 - delta.0).clamp(0, (d.image.w - self.bar_width).max(0)),
                        (p.1 - delta.1).clamp(0, (d.image.h - BAR_H).max(0)),
                    );
                    self.mouse = p;
                    self.paint(hw);
                }
                _ => (),
            }
            return;
        }
        if msg == WM_MOUSEMOVE && hw == self.main {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: hw,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
        }
        const MOUSE_LEAVE: u32 = 0x02a3;
        if msg == MOUSE_LEAVE && hw == self.main {
            self.hover_change(self.mouse, (-1, -1));
            self.mouse = (-1, -1);
            InvalidateRect(hw, null_mut(), 0);
            return;
        }
        if msg == WM_MOUSEMOVE {
            let on_button = self
                .buttons
                .iter()
                .find(|(r, _)| inside(*r, p))
                .map(|b| b.1);
            let cursor = match on_button {
                Some(Action::Move) => IDC_SIZEALL,
                Some(_) => IDC_HAND,
                None if hw == self.main => IDC_ARROW,
                None if !self.hide_bar && self.over_toolbar(p) => IDC_ARROW,
                None => {
                    let hit = if GetCapture() == hw {
                        None
                    } else {
                        self.crop_hit(p)
                    };
                    match hit {
                        Some(handle) => handle.cursor(),
                        None if self.tool == Tool::Select => IDC_ARROW,
                        None if self.tool == Tool::Text => IDC_IBEAM,
                        None => std::ptr::null(),
                    }
                }
            };
            if cursor.is_null()
                || (hw == self.overlay
                    && self.shot.as_ref().is_some_and(|s| {
                        s.active.is_some() && s.edit.index.is_none() && self.tool != Tool::Text
                    }))
            {
                self.precision_cursor(self.tool == Tool::Pen || self.tool.brush());
            } else {
                SetCursor(LoadCursorW(null_mut(), cursor));
            }
        }
        match msg {
            tray::MENU => match m.lParam as u32 {
                WM_LBUTTONUP => self.show(),
                WM_RBUTTONUP => self.menu(),
                _ => (),
            },
            tray::SHOW => self.show(),
            CLOSE if hw == self.main => {
                self.motion.reset(self.main);
                if self.in_tray {
                    ShowWindow(hw, SW_HIDE);
                } else {
                    PostQuitMessage(0)
                }
            }
            CLOSE => self.return_to_tray(),
            WM_HOTKEY => self.act(match k {
                2 => Action::Full,
                4 => Action::Picker,
                5 => Action::Ocr,
                _ => Action::Region,
            }),
            WM_KEYDOWN if k == VK_TAB && self.shot.is_some() => {
                self.hide_bar = !self.hide_bar;
                self.motion.reset(self.main);
                if !self.hide_bar {
                    self.motion.play(self.main, Track::Bar, 0., 1., 190)
                }
                self.buttons.clear();
            }
            WM_LBUTTONDOWN => {
                if hw == self.overlay {
                    self.motion.reset(self.main)
                }
                self.mouse = p;
                if let Some(&(_, a)) = self.buttons.iter().find(|(r, _)| inside(*r, p)) {
                    if a == Action::Move {
                        self.moving = Some((p.0 - self.bar.0, p.1 - self.bar.1));
                        SetCapture(hw);
                    } else {
                        // Delay toggling until release so a hold never flips the outline.
                        if a != Action::Outline {
                            self.act(a);
                        }
                        if a.has_hold_menu() {
                            self.holding = Some(a);
                            SetCapture(hw);
                            SetTimer(hw, HOLD, 360, None);
                        }
                    }
                } else if hw == self.overlay && !self.hide_bar && self.over_toolbar(p) {
                    return;
                } else if self.shot.is_some() {
                    let handle = self.crop_hit(p);
                    self.finish_mark();
                    if let Some(handle) = handle {
                        self.begin_adjust(handle, p);
                        return;
                    }
                    let s = self.shot.as_mut().unwrap();
                    if inside(s.view, p) {
                        self.status.clear();
                        let pos = s.point(p);
                        if self.tool == Tool::Select {
                            s.select(pos);
                            if let Some(m) = &s.active {
                                self.color = m.color;
                                self.size = m.size;
                                if m.tool == Tool::Text {
                                    self.font = m.font
                                }
                                SetCapture(hw);
                            }
                        } else {
                            s.active = Some(Mark {
                                tool: self.tool,
                                font: self.font,
                                pts: vec![pos],
                                color: self.color,
                                outline: self.prefs.styles.outline,
                                size: self.size,
                                text: if self.tool == Tool::Step {
                                    s.next_step()
                                } else {
                                    vec![]
                                },
                            });
                            if self.tool.brush()
                                || (self.tool == Tool::Pen && self.prefs.styles.outline.enabled)
                            {
                                s.edit.brush_base = Some(s.work.crop((0, 0, s.work.w, s.work.h)));
                            }
                            if self.tool != Tool::Text {
                                SetCapture(hw);
                            }
                        }
                        s.render();
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let old = self.mouse;
                self.mouse = p;
                if GetCapture() == hw {
                    if let Some(s) = &mut self.shot {
                        let pos = s.point(p);
                        if self.holding.is_some() {
                            return;
                        }
                        if s.edit.drag.is_some() {
                            s.translate(pos);
                            if msg == WM_LBUTTONUP {
                                ReleaseCapture();
                                s.edit.drag = None;
                            }
                            self.paint(hw);
                            return;
                        }
                        let mut segment = None;
                        if let Some(mark) = &mut s.active {
                            if mark.tool == Tool::Pen || mark.tool.brush() {
                                segment = Some((
                                    *mark.pts.last().unwrap(),
                                    mark.tool.width(mark.size) + mark.rim(),
                                ));
                            } else {
                                mark.pts.truncate(1)
                            }
                            if mark.pts.last() != Some(&pos) {
                                mark.pts.push(pos);
                            }
                        }
                        if msg == WM_LBUTTONUP {
                            ReleaseCapture();
                            self.finish_mark()
                        } else {
                            // A freehand stroke only changes the pixels around its newest segment.
                            // The final stroke is rebuilt from the points on button release.
                            let (x, y, w, h) = if let Some((prev, size)) = segment {
                                if prev == pos {
                                    return;
                                }
                                let (u, v, w, h) = bounds(prev, pos);
                                let left = (u - size).max(0);
                                let top = (v - size).max(0);
                                let width = (u + w + size + 1).min(s.work.w) - left;
                                let height = (v + h + size + 1).min(s.work.h) - top;
                                let mark = s.active.as_ref().unwrap();
                                if let Some(base) = &s.edit.brush_base {
                                    let region = (left, top, width, height);
                                    if mark.tool == Tool::Pen {
                                        mark.preview_pen(&s.work, base, region);
                                    } else {
                                        mark.effect_region(&s.work, &s.original, base, region);
                                    }
                                } else {
                                    s.work.stroke(&[prev, pos], mark.color, mark.size);
                                }
                                (s.view.0 + left, s.view.1 + top, width, height)
                            } else {
                                s.render();
                                s.view
                            };
                            let (bx, by) = self.bar;
                            if self.hide_bar
                                || bx + self.bar_width + PAD <= x
                                || by + BAR_H + PAD <= y
                                || bx - PAD >= x + w
                                || by - PAD >= y + h
                            {
                                let dc = GetDC(hw);
                                BitBlt(
                                    dc,
                                    x,
                                    y,
                                    w,
                                    h,
                                    s.work.dc,
                                    x - s.view.0,
                                    y - s.view.1,
                                    SRCCOPY,
                                );
                                s.highlight(dc);
                                ReleaseDC(hw, dc);
                            } else {
                                self.paint(hw);
                            }
                            return;
                        }
                    }
                } else if !self
                    .buttons
                    .iter()
                    .any(|(r, _)| inside(*r, old) != inside(*r, p))
                {
                    return;
                } else {
                    self.hover_change(old, p);
                }
            }
            WM_KEYDOWN if GetKeyState(VK_CONTROL as i32) < 0 => match k {
                VK_R if self.shot.is_some() => self.act(Action::Reselect),
                VK_S => self.act(Action::Save),
                VK_C => self.act(Action::Copy),
                VK_Z => self.act(Action::Undo),
                VK_Y => self.act(Action::Redo),
                _ => return,
            },
            WM_KEYDOWN if k == VK_ESCAPE => {
                ReleaseCapture();
                if let Some(s) = &mut self.shot {
                    if s.active.take().is_some() {
                        s.edit = Default::default();
                        s.render()
                    } else {
                        self.act(Action::Home)
                    }
                }
            }
            WM_CHAR if k == 13 => self.finish_mark(),
            WM_KEYDOWN | WM_CHAR => {
                if !self
                    .shot
                    .as_mut()
                    .is_some_and(|s| s.type_key(k, msg == WM_CHAR))
                {
                    return;
                }
            }
            _ => return,
        }
        InvalidateRect(hw, null_mut(), 0);
    }
}

const REDRAW: u32 = WM_APP + 1;
const CLOSE: u32 = WM_APP + 2;
unsafe extern "system" fn proc(hw: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg != 0 && msg == tray::taskbar_created() {
        PostMessageW(hw, tray::RESTORE, 0, 0);
        return 0;
    }
    match msg {
        tray::EVENT => {
            PostMessageW(hw, tray::MENU, w, l);
            0
        }
        WM_SIZE if w == SIZE_MINIMIZED as usize => {
            PostMessageW(hw, CLOSE, 0, 0);
            0
        }
        WM_SETTINGCHANGE if w == SPI_SETCLIENTAREAANIMATION as usize => {
            PostMessageW(hw, motion::SETTINGS_CHANGED, 0, 0);
            0
        }
        WM_CLOSE => {
            PostMessageW(hw, CLOSE, 0, 0);
            0
        }
        WM_PAINT => {
            ValidateRect(hw, null_mut());
            PostMessageW(hw, REDRAW, 0, 0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_GETMINMAXINFO if GetWindowLongW(hw, GWL_STYLE) as u32 & WS_CAPTION != 0 => {
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = main_window_size(760, GetDpiForWindow(hw));
            0
        }
        _ => DefWindowProcW(hw, msg, w, l),
    }
}
// Keep the client area independent of Windows' title bar and resize borders.
unsafe fn main_window_size(width: i32, dpi: u32) -> POINT {
    let mut r = RECT {
        right: width,
        bottom: 480,
        ..Default::default()
    };
    AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
    POINT {
        x: r.right - r.left,
        y: r.bottom - r.top,
    }
}
unsafe fn window(name: &str, style: u32, ex: u32) -> HWND {
    let class = wide(name);
    let instance = GetModuleHandleW(null_mut());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hCursor: if name == "Region" {
            null_mut()
        } else {
            LoadCursorW(null_mut(), IDC_ARROW)
        },
        style: CS_HREDRAW | CS_VREDRAW,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let size = if style == WS_OVERLAPPEDWINDOW {
        main_window_size(832, GetDpiForSystem())
    } else {
        POINT { x: 960, y: 640 }
    };
    let hw = CreateWindowExW(
        ex,
        class.as_ptr(),
        class.as_ptr(),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        size.x,
        size.y,
        null_mut(),
        null_mut(),
        instance,
        null_mut(),
    );
    assert!(!hw.is_null());
    hw
}
impl App {
    fn new() -> Self {
        Self {
            font: editor::default_font(),
            palette: None,
            fonts: None,
            pointers: Default::default(),
            variants: TOOL_PAIRS.map(|pair| pair[0]),
            holding: None,
            flyout: None,
            mode: Mode::Image,
            pending: None,
            controls: null_mut(),
            session: None,
            shade: None,
            meter: 255,
            image_progress: Default::default(),
            motion: motion::Motion::default(),
            banner: None,
            sequence: 0,
            prefs: settings::Preferences::default(),
            updates: Default::default(),
            settings: false,
            recording: None,
            main: null_mut(),
            overlay: null_mut(),
            outline: null_mut(),
            hot: [true; settings::NAMES.len()],
            ocr_select: false,
            ocr_worker: Default::default(),
            ocr_job: None,
            #[cfg(test)]
            ocr_text: None,
            icon: null_mut(),
            in_tray: false,
            bar: (0, 0),
            bar_width: BAR_W,
            moving: None,
            targets: Default::default(),
            adjust: None,
            hide_bar: false,
            lens: None,
            shot: None,
            desktop: None,
            last: None,
            copied: None,
            saving: None,
            tool: Tool::Pen,
            color: COLORS[0],
            size: 4,
            jpg: false,
            status: String::new(),
            buttons: vec![],
            mouse: (-1, -1),
        }
    }
}
fn main() {
    unsafe {
        let restarted = installer::finish_restart();
        let tray_launch = std::env::args_os().any(|s| s == "--tray");
        if std::env::args_os().any(|s| s == "--enable-startup") {
            if let Err(e) = settings::startup(true) {
                eprintln!("{e}");
                std::process::exit(1)
            }
            return;
        }
        windows_sys::Win32::System::Com::CoInitializeEx(
            null_mut(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as _,
        );
        if std::env::args_os().any(|s| s == "--register-start-menu") {
            let registered = shortcut::register(true, false).is_ok();
            windows_sys::Win32::System::Com::CoUninitialize();
            std::process::exit(i32::from(!registered));
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let existing = FindWindowW(
            windows_sys::core::w!("Snapink"),
            windows_sys::core::w!("Snapink"),
        );
        if !existing.is_null() {
            if !tray_launch {
                PostMessageW(existing, tray::SHOW, 0, 0);
            }
            return;
        }
        let mut a = App::new();
        notifications::initialize();
        if !cfg!(debug_assertions) {
            let _ = shortcut::register(false, restarted);
        }
        a.load_preferences();
        a.main = window("Snapink", WS_OVERLAPPEDWINDOW, 0);
        let dark = 1i32;
        DwmSetWindowAttribute(
            a.main,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            (&dark as *const i32).cast(),
            4,
        );
        let caption = BG.swap_bytes() >> 8;
        DwmSetWindowAttribute(
            a.main,
            DWMWA_CAPTION_COLOR as _,
            (&caption as *const u32).cast(),
            4,
        );
        a.controls = window(
            "Snapink recording",
            WS_POPUP,
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        );
        a.overlay = window("Region", WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_TOPMOST);
        a.outline = recorder::outline_window();
        a.motion_settings();
        a.register_keys();
        a.tray(NIM_ADD, "");
        a.start_updates();
        if restarted && !tray_launch {
            a.settings = true;
            a.updates.message =
                concat!("Updated to Snapink v", env!("CARGO_PKG_VERSION"), ".").into();
            a.show();
        } else if !tray_launch && std::env::args_os().any(|s| s == "--show") {
            a.show();
        }
        SendMessageW(a.main, WM_SETICON, ICON_SMALL as _, a.icon as _);
        SendMessageW(a.main, WM_SETICON, ICON_BIG as _, a.icon as _);
        if a.hot.contains(&false) {
            a.status = "A shortcut is busy. Choose a new combination in Settings.".into();
            if !tray_launch {
                a.settings = true;
                a.show()
            }
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            a.input(&m);
            DispatchMessageW(&m);
        }
        windows_sys::Win32::System::Com::CoUninitialize();
        a.tray(NIM_DELETE, "");
        for id in 1..=a.hot.len() as i32 {
            UnregisterHotKey(a.main, id);
        }
    }
}

#[test]
fn render_and_annotate() {
    let mut app = App::new();
    app.in_tray = true;
    let c = Canvas::new(940, 600);
    app.layout(&c);
    let dir = PathBuf::from("target");
    let p = output::save(&dir, "home", false, 940, 600, &c.rgb()).unwrap();
    println!("{}", p.display());
    let original = c.crop((100, 60, 720, 460));
    let work = original.crop((0, 0, 720, 460));
    let mut s = Shot {
        original,
        work,
        name: "demo".into(),
        marks: vec![],
        edit: Default::default(),
        undo: vec![],
        redo: vec![],
        active: Some(Mark {
            outline: OutlineStyle::default(),
            font: editor::default_font(),
            tool: Tool::Arrow,
            pts: vec![(400, 140), (300, 200)],
            color: COLORS[0],
            size: 5,
            text: vec![],
        }),
        view: (0, 0, 1, 1),
    };
    s.finish();
    assert_ne!(s.original.rgb(), s.work.rgb());
    app.shot = Some(s);
    let bar = Canvas::new(BAR_W, BAR_H);
    app.toolbar(&bar);
    println!(
        "{}",
        output::save(&dir, "bar", false, BAR_W as _, BAR_H as _, &bar.rgb())
            .unwrap()
            .display()
    );
    assert!(app.buttons.iter().any(|(_, a)| *a == Action::Save));
    unsafe { app.act(Action::Undo) };
    let s = app.shot.unwrap();
    assert_eq!(s.original.rgb(), s.work.rgb());
}

#[test]
#[ignore = "Briefly displays native windows. Uses only generated pixels."]
fn window_flow() {
    unsafe {
        settings::clear_test_styles();
        let mut a = App::new();
        a.prefs.native = false;
        a.main = window("Snapink test", WS_OVERLAPPEDWINDOW, 0);
        a.controls = window(
            "Recording test",
            WS_POPUP,
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        );
        assert_ne!(
            SetWindowDisplayAffinity(a.controls, WDA_EXCLUDEFROMCAPTURE),
            0,
            "Windows error {}",
            GetLastError()
        );
        a.overlay = window("Region", WS_POPUP, WS_EX_TOOLWINDOW);
        a.outline = recorder::outline_window();
        a.motion_settings();
        println!("Windows animation setting enabled: {}", a.motion.enabled);
        a.motion.enabled = false;
        a.motion.play(a.main, Track::Page, 0., 1., 175);
        assert_eq!(a.motion.phase(Track::Page), 1.);
        a.motion.enabled = true;
        let image = Canvas::new(800, 600);
        image.panel((0, 0, 800, 600), WHITE, 0);
        let frame = Canvas::new(800, 600);
        a.register_keys();
        println!(
            "Registered keys [legacy region, full, Print, Ctrl Print, Alt Print] {:?}",
            a.hot
        );
        a.tray(NIM_ADD, "");
        assert!(a.in_tray);
        for level in [101, 102, 0, 48, 98, 255] {
            a.tray_progress(level);
            assert_eq!(a.meter, level)
        }
        let mut shade = image.crop((0, 0, 800, 600));
        shade.darken();
        a.shade = Some(shade);
        SetWindowPos(a.overlay, HWND_TOPMOST, 0, 0, 800, 600, SWP_SHOWWINDOW);
        SetForegroundWindow(a.overlay);
        a.desktop = Some(Desktop {
            picker: false,
            image,
            frame,
            origin: (0, 0),
            start: Some((10, 10)),
            end: (610, 410),
        });
        a.input(&MSG {
            hwnd: a.overlay,
            message: WM_LBUTTONUP,
            lParam: 610 + (410 << 16),
            ..Default::default()
        });
        a.paint(a.overlay);
        assert!(a.motion.phase(Track::Bar) < 1.);
        for _ in 0..15 {
            std::thread::sleep(std::time::Duration::from_millis(16));
            a.input(&MSG {
                hwnd: a.main,
                message: WM_TIMER,
                wParam: motion::FRAME,
                ..Default::default()
            });
        }
        assert_eq!(a.motion.phase(Track::Bar), 1.);
        assert_eq!(IsWindowVisible(a.main), 0);
        assert_ne!(IsWindowVisible(a.overlay), 0);
        assert_eq!(a.shot.as_ref().unwrap().view, (10, 10, 600, 400));
        let preview = Canvas::new(800, 600);
        a.paint_overlay(preview.dc);
        assert_ne!(preview.pixel((750, 160)), WHITE);
        assert_eq!(preview.pixel((300, 160)), WHITE);
        println!(
            "{}",
            output::save(
                &PathBuf::from("target"),
                "overlay",
                false,
                800,
                600,
                &preview.rgb()
            )
            .unwrap()
            .display()
        );
        let before = a.shot.as_ref().unwrap().work.rgb();
        let send = |a: &mut App, message, x: i32, y: i32, param| {
            a.input(&MSG {
                hwnd: a.overlay,
                message,
                lParam: (x + (y << 16)) as _,
                wParam: param,
                ..Default::default()
            })
        };

        let drag = |a: &mut App, (x, y): Pt, (u, v): Pt| {
            send(a, WM_LBUTTONDOWN, x, y, 0);
            send(a, WM_MOUSEMOVE, u, v, 0);
            send(a, WM_LBUTTONUP, u, v, 0);
        };
        // Drag a corner, move the selection, then cancel an edge resize.
        drag(&mut a, (612, 412), (652, 432));
        assert_eq!(a.shot.as_ref().unwrap().view, (10, 10, 640, 420));
        a.act(Action::Pick(Tool::Select));
        drag(&mut a, (100, 100), (155, 130));
        assert_eq!(a.shot.as_ref().unwrap().view, (65, 40, 640, 420));
        send(&mut a, WM_LBUTTONDOWN, 62, 250, 0);
        send(&mut a, WM_MOUSEMOVE, 132, 250, 0);
        a.paint_overlay(preview.dc);
        assert_ne!(preview.pixel((100, 100)), WHITE);
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert!(a.adjust.is_none());
        assert_eq!(a.shot.as_ref().unwrap().view, (65, 40, 640, 420));
        a.paint_overlay(preview.dc);
        assert_eq!(preview.pixel((100, 100)), WHITE);
        // The release of the toolbar button must not finalize a new selection.
        let (rx, ry, _, _) = a
            .buttons
            .iter()
            .find(|(_, a)| *a == Action::Reselect)
            .unwrap()
            .0;
        send(&mut a, WM_LBUTTONDOWN, rx + 8, ry + 12, 0);
        send(&mut a, WM_LBUTTONUP, rx + 8, ry + 12, 0);
        assert!(a.adjust.is_some() && a.buttons.is_empty());
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert_eq!(a.shot.as_ref().unwrap().view, (65, 40, 640, 420));
        a.act(Action::Reselect);
        drag(&mut a, (610, 410), (10, 10));
        assert_eq!(a.shot.as_ref().unwrap().view, (10, 10, 600, 400));
        a.act(Action::Pick(Tool::Pen));
        a.paint(a.overlay);
        let start = a.bar;
        for (msg, x, y) in [
            (WM_LBUTTONDOWN, start.0 + 12, start.1 + 20),
            (WM_MOUSEMOVE, 20, 222),
            (WM_LBUTTONUP, 20, 222),
        ] {
            a.input(&MSG {
                hwnd: a.overlay,
                message: msg,
                lParam: (x + (y << 16)) as _,
                ..Default::default()
            });
        }
        assert_eq!(a.bar, (8.min(800 - a.bar_width), 202));
        assert_eq!(before, a.shot.as_ref().unwrap().work.rgb());
        assert!(a
            .buttons
            .iter()
            .any(|(r, a)| *a == Action::Move && inside(*r, (20, 222))));
        for hidden in [true, false] {
            a.input(&MSG {
                hwnd: a.overlay,
                message: WM_KEYDOWN,
                wParam: VK_TAB as _,
                ..Default::default()
            });
            a.paint(a.overlay);
            assert_eq!(a.hide_bar, hidden);
            assert_eq!(a.buttons.is_empty(), hidden);
        }
        // Cross the floating palette during a captured stroke, then check the source.
        for (message, y) in [
            (WM_LBUTTONDOWN, 80),
            (WM_MOUSEMOVE, 119),
            (WM_MOUSEMOVE, 221),
            (WM_MOUSEMOVE, 346),
            (WM_LBUTTONUP, 380),
        ] {
            a.input(&MSG {
                hwnd: a.overlay,
                message,
                lParam: 420 + (y << 16),
                ..Default::default()
            });
        }
        let s = a.shot.as_mut().unwrap();
        assert_eq!(s.work.pixel((410, 211)), COLORS[0]);
        s.name = "synthetic".into();
        assert_eq!((s.work.w, s.work.h), (600, 400));
        let (x, y, _, _) = s.view;
        a.act(Action::Pick(Tool::Text));
        a.input(&MSG {
            hwnd: a.overlay,
            message: WM_LBUTTONDOWN,
            lParam: ((x + 20) + ((y + 20) << 16)) as _,
            ..Default::default()
        });
        for k in "Sample text\r".encode_utf16() {
            a.input(&MSG {
                hwnd: a.overlay,
                message: WM_CHAR,
                wParam: k as _,
                ..Default::default()
            });
        }
        // Select and move one stroke, then change its color and undo that edit.
        a.act(Action::Pick(Tool::Select));
        send(&mut a, WM_LBUTTONDOWN, 420, 90, 0);
        send(&mut a, WM_MOUSEMOVE, 450, 90, 0);
        send(&mut a, WM_LBUTTONUP, 450, 90, 0);
        let (bx, by) = a.bar;
        let open = |a: &mut App| {
            send(
                a,
                WM_LBUTTONDOWN,
                bx + palette::anchor(a.bar_width),
                by + 26,
                0,
            );
            let origin = a.palette.as_ref().unwrap().origin;
            assert!(
                origin.0 >= 0
                    && origin.1 >= 0
                    && origin.0 + palette::W <= 800
                    && origin.1 + a.palette.as_ref().unwrap().height() <= 600
            );
            origin
        };
        let (px, py) = open(&mut a);
        send(&mut a, WM_LBUTTONDOWN, px + 110, py + 197, 0);
        send(&mut a, WM_MOUSEMOVE, px + 190, py + 197, 0);
        send(&mut a, WM_LBUTTONUP, px + 190, py + 197, 0);
        assert_ne!(a.color, COLORS[0]);
        send(&mut a, WM_LBUTTONDOWN, px + 218, py + 23, 0);
        send(&mut a, WM_MOUSEMOVE, 60, 30, 0);
        assert!(a.palette.as_ref().unwrap().sample);
        send(&mut a, WM_LBUTTONDOWN, 60, 30, 0);
        assert_eq!(a.color, WHITE);
        assert!(!a.prefs.styles.colors.contains(&WHITE));
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert_eq!(a.color, COLORS[0]);
        let (px, py) = open(&mut a);
        let hex_y = py + a.palette.as_ref().unwrap().height() - 34;
        send(&mut a, WM_LBUTTONDOWN, px + 70, hex_y, 0);
        for k in "#1398AF\r".encode_utf16() {
            send(&mut a, WM_CHAR, 0, 0, k as _)
        }
        assert!(a.palette.is_none());
        assert_eq!(a.color, 0x1398af);
        assert_eq!(a.prefs.styles.colors, [0x1398af, COLORS[0]]);
        let (px, py) = open(&mut a);
        send(&mut a, WM_LBUTTONDOWN, px + 64, py + 257, 0);
        assert_eq!(a.color, COLORS[0]);
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert_eq!(a.prefs.styles.colors, [0x1398af, COLORS[0]]);

        assert_eq!(a.shot.as_ref().unwrap().work.pixel((440, 100)), 0x1398af);
        a.act(Action::Undo);
        assert_eq!(a.shot.as_ref().unwrap().work.pixel((410, 100)), COLORS[0]);
        a.act(Action::Redo);
        send(&mut a, WM_LBUTTONDOWN, x + 30, y + 30, 0);
        send(&mut a, WM_LBUTTONUP, x + 30, y + 30, 0);
        let click = |a: &mut App, x, y| {
            send(a, WM_LBUTTONDOWN, x, y, 0);
            send(a, WM_LBUTTONUP, x, y, 0);
        };
        let open_font = |a: &mut App| {
            click(a, a.bar.0 + FONT_CENTER, a.bar.1 + 26);
            let panel = a.fonts.as_ref().unwrap();
            let (x, y) = panel.origin;
            (x, y, y + panel.height - 34)
        };
        let original = a.shot.as_ref().unwrap().work.rgb();
        let (fx, fy, buttons) = open_font(&mut a);
        send(&mut a, WM_MOUSEWHEEL, 0, 0, (120usize) << 16);
        click(&mut a, fx + 80, fy + 110);
        click(&mut a, fx + 224, buttons);
        assert_ne!(a.font.lfItalic, 0);
        assert_ne!(a.shot.as_ref().unwrap().work.rgb(), original);
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), original);
        let (fx, fy, buttons) = open_font(&mut a);
        for k in "Georgia".encode_utf16() {
            send(&mut a, WM_CHAR, 0, 0, k as _)
        }
        click(&mut a, fx + 65, fy + 108);
        click(&mut a, fx + 82, buttons);
        for k in "47".encode_utf16() {
            send(&mut a, WM_CHAR, 0, 0, k as _)
        }
        click(&mut a, fx + 136, buttons);
        click(&mut a, fx + 182, buttons);
        click(&mut a, fx + 224, buttons);
        click(&mut a, fx + 294, buttons);
        assert!(a.fonts.is_none());
        let font = a.shot.as_ref().unwrap().active.as_ref().unwrap().font;
        assert_eq!(font.lfWeight, 700);
        assert_eq!(font.lfItalic, 1);
        assert_eq!(font.lfHeight, -48);
        assert_eq!(&font.lfFaceName[..7], &wide("Georgia")[..7]);
        for k in "\u{1}New text\r".encode_utf16() {
            send(&mut a, WM_CHAR, 0, 0, k as _)
        }
        let text = &a.shot.as_ref().unwrap().marks[1];
        assert_eq!(String::from_utf16_lossy(&text.text), "New text");
        assert_eq!(text.font.lfHeight, -48);
        a.act(Action::Undo);
        assert_eq!(a.shot.as_ref().unwrap().marks[1].font.lfHeight, -32);
        a.act(Action::Redo);
        assert_eq!(a.shot.as_ref().unwrap().marks[1].font.lfItalic, 1);
        assert_eq!(a.prefs.styles.faces, ["Georgia", "Segoe UI"]);
        let (fx, fy, _) = open_font(&mut a);
        click(&mut a, fx + 265, fy + 65);
        click(&mut a, fx + 68, fy + 144);
        assert_eq!(fonts::name(&a.font), "Segoe UI");
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert_eq!(fonts::name(&a.font), "Georgia");
        assert_eq!(a.prefs.styles.faces, ["Georgia", "Segoe UI"]);
        let button_center = |a: &App, action| {
            let (x, y, w, h) = a.buttons.iter().find(|(_, act)| *act == action).unwrap().0;
            (x + w / 2, y + h / 2)
        };
        let choose = |a: &mut App, current, next, slide| {
            a.paint(a.overlay);
            let (x, y) = button_center(a, Action::Pick(current));
            send(a, WM_LBUTTONDOWN, x, y, 0);
            assert!(a.holding.is_some() && a.flyout.is_none());
            send(a, WM_TIMER, 0, 0, HOLD);
            assert!(a.flyout.is_some());
            let (u, v) = button_center(a, Action::ToolChoice(next));
            if slide {
                send(a, WM_MOUSEMOVE, u, v, 0);
                send(a, WM_LBUTTONUP, u, v, 0);
            } else {
                send(a, WM_LBUTTONUP, x, y, 0);
                assert!(a.flyout.is_some());
                click(a, u, v);
            }
            assert!(a.tool == next && a.flyout.is_none() && a.holding.is_none());
            assert_eq!(button_center(a, Action::Pick(next)), (x, y));
        };
        choose(&mut a, Tool::Arrow, Tool::Step, false);
        a.act(Action::Size);
        a.act(Action::Color(0x5974af));
        let toggle = |a: &mut App| {
            a.paint(a.overlay);
            let (x, y, w, h) = a
                .buttons
                .iter()
                .find(|(_, act)| *act == Action::Outline)
                .unwrap()
                .0;
            click(a, x + w / 2, y + h / 2);
        };
        assert!(!a.outline_style().enabled);
        toggle(&mut a);
        assert!(a.outline_style().enabled);
        for x in [110, 225] {
            send(&mut a, WM_LBUTTONDOWN, x, 155, 0);
            send(&mut a, WM_LBUTTONUP, x, 155, 0);
        }
        let s = a.shot.as_ref().unwrap();
        assert_eq!(s.marks.len(), 4);
        assert!(!s.marks[0].outline.enabled && !s.marks[1].outline.enabled);
        assert!(s.marks[2].outline.enabled && s.marks[3].outline.enabled);
        assert_eq!(s.marks[2].text, [49]);
        assert_eq!(s.marks[3].text, [50]);
        assert_ne!(s.work.rgb(), s.original.rgb());
        let expected = s.work.rgb();
        // Reframe an annotated capture. Its visible ink stays fixed, the
        // excluded marks reappear when restoring the original rectangle.
        a.prefs.auto_save = true;
        a.act(Action::Reselect);
        drag(&mut a, (300, 40), (600, 400));
        assert!(a.saving.is_none());
        let s = a.shot.as_ref().unwrap();
        assert_eq!(s.view, (300, 40, 300, 360));
        assert_eq!(s.work.pixel((150, 60)), 0x1398af);
        a.act(Action::Reselect);
        send(&mut a, WM_LBUTTONDOWN, 10, 10, 0);
        send(&mut a, WM_MOUSEMOVE, 610, 410, 0);
        a.paint_overlay(preview.dc);
        assert_eq!(preview.pixel((450, 100)), 0x1398af);
        send(&mut a, WM_LBUTTONUP, 610, 410, 0);
        let s = a.shot.as_mut().unwrap();
        assert_eq!(s.work.rgb(), expected);
        s.name = "synthetic".into();
        let mut restart = App::new();
        restart.load_preferences();
        assert_eq!(restart.prefs.styles, a.prefs.styles);
        assert_eq!(restart.prefs.styles.colors, [0x5974af, COLORS[0], 0x1398af]);
        assert_eq!(restart.prefs.styles.faces, ["Georgia", "Segoe UI"]);
        assert!(restart.outline_style().enabled);
        assert_eq!(restart.color, 0x5974af);
        assert_eq!(restart.size, 8);
        assert_eq!(fonts::name(&restart.font), "Georgia");
        assert_eq!(restart.font.lfHeight, -48);
        assert_eq!(restart.font.lfWeight, 700);
        assert_eq!(restart.font.lfItalic, 1);
        settings::clear_test_styles();
        // Click each real toolbar button, edit across an existing numbered
        // mark and undo. No effect or selection indicators may reach export.
        for tool in [Tool::BlurRect, Tool::BlurBrush, Tool::Eraser] {
            match tool {
                Tool::BlurRect => choose(&mut a, Tool::Box, tool, true),
                Tool::BlurBrush => choose(&mut a, Tool::Pen, tool, false),
                _ => {
                    let (x, y) = button_center(&a, Action::Pick(tool));
                    click(&mut a, x, y);
                }
            }
            assert!(a.tool == tool);
            let (start, end) = if tool == Tool::BlurRect {
                ((74, 122), (155, 188))
            } else {
                ((75, 155), (155, 155))
            };
            drag(&mut a, start, end);
            let s = a.shot.as_ref().unwrap();
            assert!(s.marks.last().unwrap().tool == tool);
            assert_ne!(s.work.rgb(), expected);
            a.act(Action::Undo);
            assert_eq!(a.shot.as_ref().unwrap().work.rgb(), expected);
        }
        assert!(a.variants == [Tool::BlurBrush, Tool::Step, Tool::BlurRect]);
        let (x, y) = button_center(&a, Action::Pick(Tool::BlurBrush));
        click(&mut a, x, y);
        send(&mut a, WM_TIMER, 0, 0, HOLD);
        assert!(a.tool == Tool::BlurBrush && a.flyout.is_none());
        choose(&mut a, Tool::BlurRect, Tool::Box, false);
        choose(&mut a, Tool::BlurBrush, Tool::Pen, true);
        // A white pen against white paper is visible only with the outline.
        a.act(Action::Color(WHITE));
        send(&mut a, WM_LBUTTONDOWN, 62, 295, 0);
        send(&mut a, WM_MOUSEMOVE, 120, 295, 0);
        send(&mut a, WM_MOUSEMOVE, 190, 295, 0);
        let live = a.shot.as_ref().unwrap().work.rgb();
        assert_ne!(live, expected);
        send(&mut a, WM_LBUTTONUP, 190, 295, 0);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), live);
        a.act(Action::Pick(Tool::Select));
        click(&mut a, 120, 295);
        toggle(&mut a);
        assert!(!a.outline_style().enabled);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), expected);
        a.act(Action::Undo);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), live);
        a.act(Action::Redo);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), expected);
        a.act(Action::Undo);
        // Long press edits just the edge, with live preview and reversible changes.
        let edit_outline = |a: &mut App| {
            a.paint(a.overlay);
            let (x, y) = button_center(a, Action::Outline);
            let before = a.outline_style();
            send(a, WM_LBUTTONDOWN, x, y, 0);
            assert_eq!(a.outline_style(), before);
            send(a, WM_TIMER, 0, 0, HOLD);
            send(a, WM_LBUTTONUP, x, y, 0);
            let panel = a.palette.as_ref().unwrap();
            assert!(panel.is_outline());
            (panel.origin.0, panel.origin.1, panel.height())
        };
        click(&mut a, 120, 295);
        let (px, py, h) = edit_outline(&mut a);
        drag(&mut a, (px + 24, py + h - 73), (px + 264, py + h - 73));
        assert_eq!(a.outline_style().width, Some(8));
        for ch in "#9339EF".encode_utf16() {
            send(&mut a, WM_CHAR, 0, 0, ch as _);
        }
        let custom = OutlineStyle {
            enabled: true,
            color: Some(0x9339ef),
            width: Some(8),
        };
        assert_eq!(a.outline_style(), custom);
        assert_eq!(a.color, WHITE);
        assert_eq!(a.shot.as_ref().unwrap().work.pixel((110, 295)), 0x9339ef);
        click(&mut a, px + 220, py + h - 34);
        assert!(a.palette.is_none());
        let mut restart = App::new();
        restart.load_preferences();
        assert_eq!(restart.outline_style(), custom);
        assert_eq!(restart.color, WHITE);
        let (px, py, h) = edit_outline(&mut a);
        click(&mut a, px + 132, py + 24);
        assert_eq!(a.outline_style().color, None);
        assert_eq!(a.outline_style().width, Some(8));
        click(&mut a, px + 244, py + h - 102);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), live);
        send(&mut a, WM_KEYDOWN, 0, 0, VK_ESCAPE as _);
        assert_eq!(a.outline_style(), custom);
        let expected = a.shot.as_ref().unwrap().work.rgb();
        a.act(Action::Undo);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), live);
        a.act(Action::Redo);
        assert_eq!(a.shot.as_ref().unwrap().work.rgb(), expected);
        settings::clear_test_styles();
        a.paint(a.overlay);
        let r = a
            .buttons
            .iter()
            .find(|(_, act)| *act == Action::Copy)
            .unwrap()
            .0;
        click(&mut a, r.0 + 10, r.1 + 12);
        assert_eq!(a.copied, Some(true));
        assert!(a.saving.is_some());
        a.act(Action::Copy);
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            a.saved();
            if a.saving.is_none() {
                break;
            }
        }
        let file = std::fs::File::open(&a.last.as_ref().unwrap().0).unwrap();
        let mut reader = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; expected.len()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(
            pixels, expected,
            "Overlay controls must be excluded from saved pixels"
        );
        assert_eq!(notifications::saved_title(a.copied), "Copied and saved");
        assert!(a.shot.is_none());
        assert!(a.banner.is_none());
        assert_eq!(IsWindowVisible(a.main), 0);
        assert_eq!(IsWindowVisible(a.overlay), 0);
        // Quick save must ignore empty drags, bypass the editor, and write the
        // unshaded rectangle through the same encoder without a clipboard copy.
        let image = Canvas::new(800, 600);
        image.panel((0, 0, 800, 600), WHITE, 0);
        image.panel((22, 36, 130, 85), 0x6543cc, 0);
        let expected = image.crop((22, 36, 130, 85)).rgb();
        let mut shade = image.crop((0, 0, 800, 600));
        shade.darken();
        a.shade = Some(shade);
        a.desktop = Some(Desktop {
            image,
            frame: Canvas::new(800, 600),
            picker: false,
            origin: (0, 0),
            start: None,
            end: (22, 36),
        });
        // A failed quick save must return the user to an editable capture.
        a.edit_region((22, 36, 130, 85));
        let (tx, rx) = mpsc::channel();
        a.saving = Some(rx);
        a.copied = None;
        tx.send(Err(std::io::Error::other("test failure"))).unwrap();
        a.saved();
        assert_ne!(IsWindowVisible(a.overlay), 0);
        assert!(a.status.contains("test failure"));
        assert_eq!(a.shot.take().unwrap().work.rgb(), expected);
        a.buttons.clear();
        drag(&mut a, (22, 36), (22, 36));
        assert!(a.saving.is_none() && a.shot.is_none());
        drag(&mut a, (152, 121), (22, 36));
        assert!(a.saving.is_some() && a.copied.is_none());
        assert_eq!(IsWindowVisible(a.overlay), 0);
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            a.saved();
            if a.saving.is_none() {
                break;
            }
        }
        assert!(a.shot.is_none() && a.desktop.is_none());
        let file = std::fs::File::open(&a.last.as_ref().unwrap().0).unwrap();
        let mut reader = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; expected.len()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), (130, 85));
        assert_eq!(pixels, expected);
        if std::env::var_os("SNAPINK_TEST_RECORDER").is_some() {
            a.prefs.root = Some(std::env::current_dir().unwrap().join("target/record-test"));
            a.begin_film((60, 60, 401, 201), Mode::Webp, None);
            assert!(a.session.is_some(), "{}", a.status);
            assert_ne!(IsWindowVisible(a.outline), 0);
            let mut affinity = 0;
            assert_ne!(GetWindowDisplayAffinity(a.outline, &mut affinity), 0);
            assert_eq!(affinity, WDA_EXCLUDEFROMCAPTURE);
            let shape = CreateRectRgn(0, 0, 0, 0);
            assert_ne!(GetWindowRgn(a.outline, shape), 0);
            assert_ne!(PtInRegion(shape, 1, 100), 0);
            assert_eq!(PtInRegion(shape, 100, 100), 0);
            DeleteObject(shape);
            let bar = Canvas::new(436, 56);
            a.session.as_ref().unwrap().draw(&bar);
            println!(
                "{}",
                output::save(
                    &PathBuf::from("target"),
                    "recording",
                    false,
                    436,
                    56,
                    &bar.rgb()
                )
                .unwrap()
                .display()
            );
            let poll = |a: &mut App| {
                a.input(&MSG {
                    hwnd: a.main,
                    message: WM_TIMER,
                    wParam: recorder::POLL,
                    ..Default::default()
                })
            };
            for (x, level) in [(180, 102), (180, 101), (270, 0)] {
                std::thread::sleep(std::time::Duration::from_millis(180));
                a.input(&MSG {
                    hwnd: a.controls,
                    message: WM_LBUTTONDOWN,
                    lParam: x + (22 << 16),
                    ..Default::default()
                });
                poll(&mut a);
                assert_eq!(IsWindowVisible(a.outline) != 0, level > 0);
                if level > 0 {
                    assert_eq!(a.meter, level)
                }
            }
            for _ in 0..240 {
                if a.session.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(35));
                poll(&mut a);
            }
            assert!(a.session.is_none());
            assert_eq!(a.meter, 255);
            assert_eq!(IsWindowVisible(a.controls), 0);
            let path = &a.last.as_ref().unwrap().0;
            assert!(path.extension().unwrap() == "webp", "{}", a.status);
            println!("{}", path.display());
        }
        a.tray(NIM_DELETE, "");
        for id in 1..=a.hot.len() as i32 {
            UnregisterHotKey(a.main, id);
        }
        for h in [a.controls, a.overlay, a.outline, a.main] {
            DestroyWindow(h);
        }
    }
}
