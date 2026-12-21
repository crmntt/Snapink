use super::*;
#[cfg(test)]
use std::time::Duration;
use std::time::Instant;

pub const FRAME: usize = 31;
pub const PREVIEW: usize = 32;
pub const SETTINGS_CHANGED: u32 = WM_APP + 9;

#[derive(Clone, Copy, PartialEq)]
pub enum Track {
    Page,
    Hint,
    Bar,
    Hover(Action),
    Switch(Action),
    Tool,
    Swatch,
}

struct Tween {
    track: Track,
    start: Instant,
    duration: f32,
    from: f32,
    to: f32,
}
impl Tween {
    fn phase(&self, now: Instant) -> f32 {
        (now.saturating_duration_since(self.start).as_secs_f32() * 1000. / self.duration).min(1.)
    }
    fn value(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * ease(self.phase(now))
    }
}
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub fn tint(a: u32, b: u32, t: f32) -> u32 {
    canvas::mix(a, b, (256. * t.clamp(0., 1.)).round() as u32)
}
pub fn tool_x(tool: Tool) -> f32 {
    match tool {
        Tool::Select => 26.,
        Tool::Pen => 60.,
        Tool::Arrow | Tool::Step => 94.,
        Tool::Box => 128.,
        Tool::Text => 162.,
    }
}

#[derive(Default)]
pub struct Motion {
    pub enabled: bool,
    pub previous: Option<Canvas>,
    running: Vec<Tween>,
    now: Option<Instant>,
    pub preview: Option<(Instant, Pt, bool)>,
}

impl Motion {
    pub fn value(&self, key: Track, rest: f32) -> f32 {
        self.running
            .iter()
            .find(|v| v.track == key)
            .map_or(rest, |v| v.value(self.now.unwrap_or(v.start)))
    }
    pub fn phase(&self, key: Track) -> f32 {
        self.running
            .iter()
            .find(|v| v.track == key)
            .map_or(1., |v| v.phase(self.now.unwrap_or(v.start)))
    }
    pub fn hover(&self, a: Action, over: bool) -> f32 {
        self.value(Track::Hover(a), over as u8 as f32)
    }
    fn start(&mut self, key: Track, from: f32, to: f32, ms: u32, now: Instant) {
        // Reverse an interrupted transition from its current screen position.
        let from = self.value(key, from);
        self.running.retain(|v| v.track != key);
        self.now = Some(now);
        self.running.push(Tween {
            track: key,
            start: now,
            duration: ms as f32,
            from,
            to,
        });
    }
    fn advance(&mut self, now: Instant) {
        self.now = Some(now);
        self.running.retain(|v| v.phase(now) < 1.);
    }
    pub unsafe fn reset(&mut self, hw: HWND) {
        if !self.running.is_empty() {
            KillTimer(hw, FRAME);
        }
        self.running.clear();
        self.previous = None;
        self.now = None;
    }
    pub unsafe fn play(&mut self, hw: HWND, key: Track, from: f32, to: f32, ms: u32) {
        if !self.enabled || hw.is_null() {
            return;
        }
        if self.running.is_empty() && SetTimer(hw, FRAME, 16, None) == 0 {
            return;
        }
        self.start(key, from, to, ms, Instant::now());
    }
}

impl App {
    pub unsafe fn motion_settings(&mut self) {
        let mut allowed = 0i32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut allowed as *mut i32).cast(),
            0,
        );
        self.motion.enabled = allowed != 0;
        if !self.motion.enabled {
            self.motion.reset(self.main);
            if self.motion.preview.is_some() {
                self.preview_step(true)
            }
            for hw in [self.main, self.overlay] {
                if IsWindowVisible(hw) != 0 {
                    InvalidateRect(hw, null_mut(), 0);
                }
            }
        }
    }
    pub unsafe fn frame(&mut self) {
        if self.motion.running.is_empty() {
            return;
        }
        let hw = if self.desktop.is_some() {
            self.overlay
        } else {
            self.main
        };
        if IsWindowVisible(hw) == 0 || IsIconic(hw) != 0 {
            self.motion.reset(self.main);
            return;
        }
        self.motion.advance(Instant::now());
        if self.motion.running.is_empty() {
            KillTimer(self.main, FRAME);
        }
        if hw == self.overlay {
            let dc = GetDC(hw);
            self.draw_overlay(dc, true);
            ReleaseDC(hw, dc);
        } else {
            self.paint(hw)
        }
    }
    pub unsafe fn hover_change(&mut self, old: Pt, new: Pt) {
        let hit = |p| {
            self.buttons
                .iter()
                .find(|(r, _)| inside(*r, p))
                .map(|b| b.1)
        };
        let (prev, next) = (hit(old), hit(new));
        if prev == next {
            return;
        }
        if let Some(a) = prev {
            self.motion.play(self.main, Track::Hover(a), 1., 0., 125)
        }
        if let Some(a) = next {
            self.motion.play(self.main, Track::Hover(a), 0., 1., 155)
        }
    }
    pub unsafe fn preview_start(&mut self, at: Pt) {
        KillTimer(self.toast, PREVIEW);
        self.motion.preview = None;
        if self.motion.enabled && SetTimer(self.toast, PREVIEW, 16, None) != 0 {
            self.motion.preview = Some((Instant::now(), at, false));
            SetLayeredWindowAttributes(self.toast, 0, 0, LWA_ALPHA);
        } else {
            SetLayeredWindowAttributes(self.toast, 0, 255, LWA_ALPHA);
        }
    }
    pub unsafe fn preview_hide(&mut self, animate: bool) {
        KillTimer(self.toast, 2);
        if animate && self.motion.enabled && IsWindowVisible(self.toast) != 0 {
            let mut rect = RECT::default();
            GetWindowRect(self.toast, &mut rect);
            if SetTimer(self.toast, PREVIEW, 16, None) != 0 {
                self.motion.preview = Some((Instant::now(), (rect.left, rect.top), true));
                return;
            }
        }
        KillTimer(self.toast, PREVIEW);
        self.motion.preview = None;
        ShowWindow(self.toast, SW_HIDE);
    }
    pub unsafe fn preview_step(&mut self, finish: bool) {
        let Some((start, (x, y), exit)) = self.motion.preview else {
            return;
        };
        let duration = if exit { 0.13 } else { 0.2 };
        let t = if finish {
            1.
        } else {
            (start.elapsed().as_secs_f32() / duration).min(1.)
        };
        let vis = if exit { 1. - t * t } else { ease(t) };
        SetWindowPos(
            self.toast,
            null_mut(),
            x,
            y + ((1. - vis) * 14.).round() as i32,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
        SetLayeredWindowAttributes(self.toast, 0, (255. * vis) as u8, LWA_ALPHA);
        if t >= 1. {
            self.motion.preview = None;
            KillTimer(self.toast, PREVIEW);
            if exit {
                ShowWindow(self.toast, SW_HIDE);
            }
        }
    }
}

#[test]
fn interruption_and_idle() {
    let mut m = Motion::default();
    let start = Instant::now();
    let key = Track::Switch(Action::Format);
    m.start(key, 0., 1., 160, start);
    m.advance(start + Duration::from_millis(50));
    let mid = m.value(key, 1.);
    assert!(mid > 0. && mid < 1.);
    m.start(key, 1., 0., 160, start + Duration::from_millis(50));
    assert_eq!(m.value(key, 0.), mid);
    m.advance(start + Duration::from_millis(240));
    assert!(m.running.is_empty());
    assert_eq!(m.value(key, 0.), 0.);
}

#[cfg(test)]
#[test]
#[ignore = "Render a deterministic UI demo to target/motion using generated content"]
fn render_motion() {
    let (w, h) = (960, 560);
    let page = Canvas::new(w, h);
    let mut app = App::new();
    app.in_tray = true;
    app.prefs.startup = true;
    let start = Instant::now();
    let dir = PathBuf::from("target/motion");
    std::fs::create_dir_all(&dir).unwrap();
    let mut times = vec![];
    let mut initial = Vec::new();
    for i in 0..210 {
        let now = start + Duration::from_secs_f64(i as f64 / 30.);
        app.motion.advance(now);
        match i {
            0 => app.motion.start(Track::Page, 0., 1., 175, now),
            14 => {
                app.mouse = (170, 286);
                app.motion
                    .start(Track::Hover(Action::Region), 0., 1., 155, now);
            }
            30 => {
                app.mouse = (-1, -1);
                app.motion
                    .start(Track::Hover(Action::Region), 1., 0., 125, now);
            }
            34 => {
                app.jpg = true;
                app.motion
                    .start(Track::Switch(Action::Format), 0., 1., 165, now);
            }
            50 | 90 => {
                app.motion.previous = Some(page.crop((0, 0, w, h)));
                app.settings = !app.settings;
                app.motion.start(Track::Page, 0., 1., 185, now);
            }
            65 | 78 => {
                app.prefs.native = !app.prefs.native;
                let end = app.prefs.native as u8 as f32;
                app.motion
                    .start(Track::Switch(Action::Notify), 1. - end, end, 160, now);
            }
            105 => {
                let mut shade = page.crop((0, 0, w, h));
                shade.darken();
                app.shade = Some(shade);
                app.desktop = Some(Desktop {
                    picker: false,
                    image: page.crop((0, 0, w, h)),
                    frame: Canvas::new(w, h),
                    origin: (0, 0),
                    start: None,
                    end: (362, 354),
                });
                app.motion.start(Track::Hint, 0., 1., 160, now);
            }
            120..=131 => {
                let d = app.desktop.as_mut().unwrap();
                d.start = Some((24, 190));
                let t = ease((i - 119) as f32 / 12.);
                d.end = (24 + (912. * t) as i32, 190 + (212. * t) as i32);
            }
            132 => {
                app.desktop.as_mut().unwrap().start = None;
                unsafe { app.edit_region((24, 190, 912, 212)) };
                app.bar = (125, 419);
                initial = app.shot.as_ref().unwrap().work.rgb();
                app.motion.start(Track::Bar, 0., 1., 205, now);
            }
            149 => {
                app.mouse = (233, 444);
                app.motion
                    .start(Track::Hover(Action::Pick(Tool::Arrow)), 0., 1., 155, now);
            }
            157 => {
                app.tool = Tool::Arrow;
                app.motion.start(
                    Track::Tool,
                    tool_x(Tool::Pen),
                    tool_x(Tool::Arrow),
                    155,
                    now,
                );
            }
            167 => {
                app.mouse = (521, 445);
                app.motion
                    .start(Track::Hover(Action::Pick(Tool::Arrow)), 1., 0., 125, now);
                app.motion
                    .start(Track::Hover(Action::Color(COLORS[3])), 0., 1., 155, now);
            }
            175 => {
                app.color = COLORS[3];
                app.motion.start(Track::Swatch, 0., 1., 170, now);
            }
            184 => {
                app.mouse = (-1, -1);
                app.motion
                    .start(Track::Hover(Action::Color(COLORS[3])), 1., 0., 125, now);
            }
            _ => (),
        }
        let measured = Instant::now();
        if i < 105 {
            unsafe { app.draw_page(&page) }
            times.push(measured.elapsed().as_micros());
        } else {
            unsafe { app.draw_overlay(page.dc, !matches!(i, 105 | 120..=132)) }
        }
        if i >= 132 {
            assert!(
                page.crop((24, 190, 912, 212)).rgb() == initial,
                "Animation reached the capture at frame {i}"
            )
        }
        let name = format!("frame-{i:03}");
        let png = dir.join(format!("{name}.png"));
        let mut enc = png::Encoder::new(std::fs::File::create(png).unwrap(), w as _, h as _);
        enc.set_color(png::ColorType::Rgb);
        enc.set_compression(png::Compression::Fast);
        enc.write_header()
            .unwrap()
            .write_image_data(&page.rgb())
            .unwrap();
    }
    times.sort_unstable();
    println!("Page render, median {} us", times[times.len() / 2]);
}
