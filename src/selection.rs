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
                mark.draw(&canvas, None);
            }
            canvas
        });
        self.adjust = Some(Adjustment {
            handle,
            original: s.view,
            preview,
        });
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
