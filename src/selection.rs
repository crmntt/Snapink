use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Handle {
    New,
    Move,
    Resize(i32, i32),
}

impl Handle {
    fn edge((x, y, w, h): Box4, (px, py): Pt) -> Option<Self> {
        // Favor the outside of the frame so drawing close to the edge still works.
        let side = |p: i32, length: i32| {
            if p < -9 || p >= length + 9 {
                return None;
            }
            let inset = 3.min((length - 1) / 2);
            Some(if p < inset {
                -1
            } else if p >= length - inset {
                1
            } else {
                0
            })
        };
        let dx = side(px - x, w)?;
        let dy = side(py - y, h)?;
        (dx != 0 || dy != 0).then_some(Self::Resize(dx, dy))
    }

    pub fn cursor(self) -> *const u16 {
        match self {
            Self::New => std::ptr::null(),
            Self::Move => IDC_SIZEALL,
            Self::Resize(0, _) => IDC_SIZENS,
            Self::Resize(_, 0) => IDC_SIZEWE,
            Self::Resize(a, b) if a == b => IDC_SIZENWSE,
            Self::Resize(_, _) => IDC_SIZENESW,
        }
    }

    fn rect(self, (x, y, w, h): Box4, a: Pt, p: Pt, (max_w, max_h): Pt) -> Box4 {
        let axis = |start: i32, len: i32, delta: i32, side: i32, limit: i32, pointer: i32| {
            if delta == 0 {
                return (start, len);
            }
            let end = start + len;
            match side {
                -1 => {
                    let left = if pointer == 0 {
                        0
                    } else {
                        (start + delta).clamp(0, end - 2)
                    };
                    (left, end - left)
                }
                1 => {
                    let right = if pointer == limit {
                        limit
                    } else {
                        (end + delta).clamp(start + 2, limit)
                    };
                    (start, right - start)
                }
                _ => (start, len),
            }
        };
        let (dx, dy) = (p.0 - a.0, p.1 - a.1);
        match self {
            Self::New => bounds(a, p),
            Self::Move => (
                (x + dx).clamp(0, max_w - w),
                (y + dy).clamp(0, max_h - h),
                w,
                h,
            ),
            Self::Resize(hx, hy) => {
                let (x, w) = axis(x, w, dx, hx, max_w, p.0);
                let (y, h) = axis(y, h, dy, hy, max_h, p.1);
                (x, y, w, h)
            }
        }
    }
}

pub(super) struct Adjustment {
    pub handle: Handle,
    original: Box4,
    pub preview: Option<Canvas>,
}

impl Desktop {
    pub fn selection_rect(&self, adjust: Option<&Adjustment>) -> Option<Box4> {
        let a = self.start?;
        Some(match adjust {
            Some(drag) => {
                drag.handle
                    .rect(drag.original, a, self.end, (self.image.w, self.image.h))
            }
            None => bounds(a, self.end),
        })
    }

    pub fn endpoint(&self, p: Pt) -> Pt {
        let edge = |v: i32, limit: i32| if v >= limit - 1 { limit } else { v.max(0) };
        (edge(p.0, self.image.w), edge(p.1, self.image.h))
    }
}

impl App {
    pub unsafe fn crop_hit(&self, p: Pt) -> Option<Handle> {
        let s = self.shot.as_ref()?;
        if inside(s.view, p) {
            if GetKeyState(VK_SPACE as _) < 0
                && !s.active.as_ref().is_some_and(|m| m.tool == Tool::Text)
            {
                return Some(Handle::Move);
            }
            if self.tool == Tool::Select {
                let pos = s.point(p);
                if s.active
                    .iter()
                    .chain(s.marks.iter().rev())
                    .any(|m| m.hit(&s.work, pos))
                {
                    return None;
                }
                return Some(Handle::edge(s.view, p).unwrap_or(Handle::Move));
            }
        }
        Handle::edge(s.view, p)
    }

    pub unsafe fn begin_adjust(&mut self, handle: Handle, p: Pt) {
        let (Some(s), Some(d)) = (&self.shot, &mut self.desktop) else {
            return;
        };
        self.buttons.clear();
        self.motion.reset(self.main);
        let full = (0, 0, d.image.w, d.image.h);
        self.shade.get_or_insert_with(|| {
            let mut dim = d.image.crop(full);
            dim.darken();
            dim
        });
        // Render ink once per drag, including marks clipped by an earlier crop.
        let preview = (!s.marks.is_empty()).then(|| {
            let canvas = d.image.crop(full);
            for m in &s.marks {
                let mut mark = m.clone();
                mark.offset((s.view.0, s.view.1));
                mark.draw(&canvas, &d.image, None);
            }
            canvas
        });
        self.adjust = Some(Adjustment {
            handle,
            original: s.view,
            preview,
        });
        self.targets.hover = None;
        if handle == Handle::New {
            d.start = None;
            ReleaseCapture();
            self.precision_cursor(false);
        } else {
            d.end = d.endpoint(p);
            d.start = Some(d.end);
            SetCapture(self.overlay);
            SetCursor(LoadCursorW(null_mut(), handle.cursor()));
        }
        self.paint(self.overlay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_click_or_drag() {
        let mut a = App::new();
        let image = Canvas::new(960, 560);
        image.panel((0, 0, 960, 560), 0x6d7490, 0);
        let rear = Target {
            rect: (130, 80, 520, 360),
            hw: null_mut(),
            pid: 0,
        };
        let front = Target {
            rect: (410, 160, 440, 320),
            hw: null_mut(),
            pid: 0,
        };
        image.panel(rear.rect, 0xf3f4ff, 0);
        image.panel(front.rect, 0x191a26, 0);
        a.targets.windows = vec![front, rear];
        let mut shade = image.crop((0, 0, 960, 560));
        shade.darken();
        a.shade = Some(shade);
        a.desktop = Some(Desktop {
            image,
            frame: Canvas::new(960, 560),
            origin: (0, 0),
            picker: false,
            start: None,
            end: (0, 0),
        });
        unsafe {
            let out = Canvas::new(960, 560);
            // Simulate only selector input. All pixels and window bounds are synthetic.
            a.overlay = window("Snapink hover test", WS_POPUP, WS_EX_TOOLWINDOW);
            a.select_input(WM_MOUSEMOVE, 0, (500, 270));
            assert_eq!(a.targets.hover, Some(front));
            a.select_input(WM_MOUSEMOVE, 0, (150, 200));
            assert_eq!(a.targets.hover, Some(rear));
            a.paint_overlay(out.dc);
            assert_eq!(out.pixel((200, 300)), 0xf3f4ff);
            assert_ne!(out.pixel((800, 300)), 0x191a26);
            a.pending = Some(Mode::Video);
            a.shade = None;
            a.paint_overlay(out.dc);
            assert_eq!(out.pixel((800, 300)), 0x191a26);
            a.pending = None;
            a.select_input(WM_LBUTTONDOWN, 0, (150, 200));
            a.select_input(WM_LBUTTONUP, 0, (152, 199));
            assert_eq!(a.shot.as_ref().unwrap().view, rear.rect);
            a.begin_adjust(Handle::New, (0, 0));
            a.select_input(WM_LBUTTONDOWN, 0, (600, 300));
            a.select_input(WM_MOUSEMOVE, 0, (500, 250));
            assert!(a.targets.hover.is_none());
            a.select_input(WM_LBUTTONUP, 0, (280, 140));
            assert_eq!(a.shot.as_ref().unwrap().view, (280, 140, 320, 160));
            a.begin_adjust(Handle::New, (0, 0));
            a.select_input(WM_LBUTTONDOWN, 0, (500, 270));
            a.select_input(WM_LBUTTONUP, 0, (500, 270));
            assert_eq!(a.shot.as_ref().unwrap().view, front.rect);
            DestroyWindow(a.overlay);
        }
    }
    #[test]
    fn handles_follow_the_pointer_without_shifting_the_opposite_edge() {
        let rect = (30, 40, 100, 80);
        for (x, hx) in [(27, -1), (80, 0), (132, 1)] {
            for (y, hy) in [(37, -1), (80, 0), (122, 1)] {
                if (hx, hy) == (0, 0) {
                    continue;
                }
                let handle = Handle::edge(rect, (x, y)).unwrap();
                assert_eq!(handle, Handle::Resize(hx, hy));
                assert_eq!(
                    handle.rect(rect, (x, y), (x + 10, y + 5), (200, 200)),
                    (
                        30 + if hx == -1 { 10 } else { 0 },
                        40 + if hy == -1 { 5 } else { 0 },
                        100 + hx * 10,
                        80 + hy * 5
                    )
                );
            }
        }
        assert_eq!(Handle::edge(rect, (80, 80)), None);
        assert_eq!(Handle::edge(rect, (15, 40)), None);
        // Grabbing a handle right at the edge of the desktop must not jump.
        let near_edge = (3, 2, 195, 195);
        assert_eq!(
            Handle::Resize(-1, -1).rect(near_edge, (0, 0), (0, 0), (200, 200)),
            near_edge
        );
    }
    #[test]
    fn adjustment_limits_and_reverse_drag() {
        let rect = (30, 40, 100, 80);
        let limits = (200, 180);
        assert_eq!(
            Handle::Move.rect(rect, (90, 50), (0, 180), limits),
            (0, 100, 100, 80)
        );
        assert_eq!(
            Handle::Resize(-1, -1).rect(rect, (30, 40), limits, limits),
            (128, 118, 2, 2)
        );
        assert_eq!(
            Handle::Resize(1, 1).rect(rect, (130, 120), (0, 0), limits),
            (30, 40, 2, 2)
        );
        assert_eq!(
            Handle::New.rect(rect, limits, (20, 10), limits),
            (20, 10, 180, 170)
        );
    }
}

// A frozen screenshot needs the window stack from the same instant, before
// the foreground overlay covers the desktop. All bounds use image pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pub rect: Box4,
    hw: HWND,
    pid: u32,
}
impl Target {
    pub unsafe fn process(self) -> Option<u32> {
        let mut pid = 0;
        GetWindowThreadProcessId(self.hw, &mut pid);
        (pid != 0 && pid == self.pid && pid != std::process::id()).then_some(pid)
    }
}

#[derive(Default)]
pub struct Targets {
    windows: Vec<Target>,
    pub hover: Option<Target>,
    pub focused: Option<Target>,
    names: std::collections::HashMap<u32, String>,
}
impl Targets {
    pub unsafe fn snapshot((ox, oy, w, h): Box4) -> Self {
        unsafe extern "system" fn visit(hw: HWND, data: LPARAM) -> i32 {
            let targets = &mut *(data as *mut Vec<Target>);
            let mut pid = 0;
            GetWindowThreadProcessId(hw, &mut pid);
            if pid == 0
                || pid == std::process::id()
                || IsWindowVisible(hw) == 0
                || IsIconic(hw) != 0
                || GetWindowLongW(hw, GWL_EXSTYLE) as u32 & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE)
                    != 0
                || hw == GetShellWindow()
            {
                return 1;
            }
            let mut class = [0; 128];
            let len = GetClassNameW(hw, class.as_mut_ptr(), class.len() as i32);
            if matches!(
                String::from_utf16_lossy(&class[..len as usize]).as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "tooltips_class32"
                    | "#32768"
            ) {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(hw, DWMWA_CLOAKED as _, (&mut cloaked as *mut u32).cast(), 4);
            if cloaked != 0 {
                return 1;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(
                hw,
                DWMWA_EXTENDED_FRAME_BOUNDS as _,
                (&mut r as *mut RECT).cast(),
                size_of::<RECT>() as _,
            ) < 0
                && GetWindowRect(hw, &mut r) == 0
            {
                return 1;
            }
            targets.push(Target {
                rect: (r.left, r.top, r.right, r.bottom),
                hw,
                pid,
            });
            1
        }
        let mut windows: Vec<Target> = Vec::new();
        EnumWindows(Some(visit), (&mut windows as *mut Vec<Target>) as LPARAM);
        windows.retain_mut(|target| {
            let (l, t, r, b) = target.rect;
            let (x, y) = ((l - ox).max(0), (t - oy).max(0));
            let (width, height) = ((r - ox).min(w) - x, (b - oy).min(h) - y);
            target.rect = (x, y, width, height);
            width >= 8 && height >= 8
        });
        let foreground = GetForegroundWindow();
        let focused = windows.iter().copied().find(|t| t.hw == foreground);
        Self {
            windows,
            focused,
            ..Default::default()
        }
    }
    pub fn at(&self, p: Pt) -> Option<Target> {
        self.windows.iter().copied().find(|t| inside(t.rect, p))
    }
    pub fn point(&mut self, p: Pt) -> bool {
        let old = self.hover;
        self.hover = self.at(p);
        old != self.hover
    }
    pub fn update_drag(&mut self, from: Pt, to: Pt) {
        // A few pixels of hand jitter still count as a click. Once a drag
        // starts, returning to the origin must never snap to a whole window.
        if from.0.abs_diff(to.0) >= 4 || from.1.abs_diff(to.1) >= 4 {
            self.hover = None;
        }
    }
    pub fn source(&self, rect: Box4) -> Option<Target> {
        self.hover
            .or_else(|| self.at((rect.0 + rect.2 / 2, rect.1 + rect.3 / 2)))
    }
    pub unsafe fn audio_label(&mut self, rect: Box4) -> &str {
        let Some(t) = self.source(rect) else {
            return "Select an app for audio";
        };
        self.names.entry(t.pid).or_insert_with(|| {
            let name = output::process_name(t.pid).unwrap_or_else(|| "Selected app".into());
            format!("Audio · {}", name.chars().take(23).collect::<String>())
        })
    }
}
