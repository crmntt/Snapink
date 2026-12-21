use super::*;

pub fn default_font() -> LOGFONTW {
    let mut font = LOGFONTW {
        lfHeight: -32,
        lfWeight: 600,
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    for (dst, unit) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
        *dst = unit;
    }
    font
}

fn bgr(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
fn near(p: Pt, a: Pt, b: Pt, r: i32) -> bool {
    let (x, y) = ((p.0 - a.0) as f64, (p.1 - a.1) as f64);
    let (u, v) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
    let t = ((x * u + y * v) / (u * u + v * v).max(1.)).clamp(0., 1.);
    (x - t * u).hypot(y - t * v) <= r as f64
}

impl Mark {
    fn layout(&self, c: &Canvas, draw: bool, caret: Option<(usize, bool)>) -> Box4 {
        let (x, y) = self.pts[0];
        unsafe {
            let f = CreateFontIndirectW(&LOGFONTW {
                lfQuality: ANTIALIASED_QUALITY,
                ..self.font
            });
            let saved = SaveDC(c.dc);
            SelectObject(c.dc, f);
            let extent = |n: usize| {
                let mut sz = SIZE::default();
                GetTextExtentPoint32W(c.dc, self.text.as_ptr(), n as _, &mut sz);
                sz
            };
            let sz = extent(self.text.len());
            let h = sz.cy.max(self.font.lfHeight.abs());
            if draw {
                SetBkMode(c.dc, TRANSPARENT as _);
                SetTextColor(c.dc, bgr(self.color));
                if let Some((pos, all)) = caret {
                    if all {
                        c.panel((x, y, sz.cx, h), 0x6042bd, 0);
                        SetTextColor(c.dc, WHITE);
                    } else {
                        let u = x + extent(pos).cx;
                        c.line(&[(u, y), (u, y + h)], self.color, 2);
                    }
                }
                TextOutW(c.dc, x, y, self.text.as_ptr(), self.text.len() as _);
            }
            RestoreDC(c.dc, saved);
            DeleteObject(f);
            (x, y, sz.cx.max(4), h)
        }
    }
    fn caret_at(&self, c: &Canvas, p: Pt) -> usize {
        if self.tool != Tool::Text {
            return 0;
        }
        let mut fits = 0;
        let mut extent = SIZE::default();
        unsafe {
            let font = CreateFontIndirectW(&self.font);
            let old = SelectObject(c.dc, font);
            GetTextExtentExPointW(
                c.dc,
                self.text.as_ptr(),
                self.text.len() as _,
                (p.0 - self.pts[0].0).max(0),
                &mut fits,
                null_mut(),
                &mut extent,
            );
            SelectObject(c.dc, old);
            DeleteObject(font);
        }
        let i = (fits as usize).min(self.text.len());
        if matches!(self.text.get(i), Some(0xdc00..=0xdfff)) {
            i.saturating_sub(1)
        } else {
            i
        }
    }
    fn radius(&self) -> i32 {
        14 + self.size + (self.text.len() as i32 - 1).max(0) * 4
    }
    fn arrow(&self) -> [Pt; 5] {
        let a = self.pts[0];
        let b = *self.pts.last().unwrap();
        let angle = ((a.1 - b.1) as f64).atan2((a.0 - b.0) as f64);
        let tip = |d: f64| {
            let len = (self.size * 4 + 8) as f64;
            (
                b.0 + ((angle + d).cos() * len) as i32,
                b.1 + ((angle + d).sin() * len) as i32,
            )
        };
        [a, b, tip(0.5), b, tip(-0.5)]
    }
    fn path(&self) -> std::borrow::Cow<'_, [Pt]> {
        let a = self.pts[0];
        let b = *self.pts.last().unwrap();
        match self.tool {
            Tool::Box => vec![a, (b.0, a.1), b, (a.0, b.1), a].into(),
            Tool::Arrow => self.arrow().to_vec().into(),
            Tool::Step if !near(b, a, a, self.radius() + 8) => self.arrow().to_vec().into(),
            Tool::Step => (&self.pts[..1]).into(),
            _ => self.pts.as_slice().into(),
        }
    }
    pub fn draw(&self, c: &Canvas, caret: Option<(usize, bool)>) {
        if self.tool == Tool::Text {
            self.layout(c, true, caret);
            return;
        }
        let path = self.path();
        c.stroke(&path, self.color, self.size);
        if self.tool == Tool::Step {
            let (x, y) = self.pts[0];
            let r = self.radius();
            let rect = (x - r, y - r, 2 * r, 2 * r);
            let lum = (self.color >> 16) * 299
                + ((self.color >> 8) & 255) * 587
                + (self.color & 255) * 114;
            let ink = if lum > 150000 { 0x151622 } else { WHITE };
            c.disc((x, y), r + 2, ink);
            c.disc((x, y), r, self.color);
            c.label(
                rect,
                &String::from_utf16_lossy(&self.text),
                16 + self.size,
                ink,
                true,
                true,
            );
        }
    }
    pub(super) fn rect(&self, c: &Canvas) -> Box4 {
        if self.tool == Tool::Text {
            return self.layout(c, false, None);
        }
        let mut lo = self.pts[0];
        let mut hi = lo;
        if self.tool == Tool::Step {
            let r = self.radius();
            lo = (lo.0 - r, lo.1 - r);
            hi = (hi.0 + r, hi.1 + r);
        }
        for &(x, y) in self.path().iter() {
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
        let n = self.size / 2;
        (lo.0 - n, lo.1 - n, hi.0 - lo.0 + 2 * n, hi.1 - lo.1 + 2 * n)
    }
    pub fn offset(&mut self, (dx, dy): Pt) {
        for (x, y) in &mut self.pts {
            *x += dx;
            *y += dy;
        }
    }
    pub fn hit(&self, c: &Canvas, p: Pt) -> bool {
        if self.tool == Tool::Text {
            return inside(self.rect(c), p);
        }
        if self.tool == Tool::Step && near(p, self.pts[0], self.pts[0], self.radius() + 3) {
            return true;
        }
        let path = self.path();
        let r = 5 + self.size / 2;
        near(p, path[0], path[0], r) || path.windows(2).any(|ab| near(p, ab[0], ab[1], r))
    }
}

// Store only the affected mark. Swapping it back creates the inverse operation.
pub struct Change {
    index: usize,
    remove: bool,
    insert: Option<Mark>,
}
impl Change {
    fn apply(self, marks: &mut Vec<Mark>) -> Change {
        let index = self.index;
        let insert = self.remove.then(|| marks.remove(index));
        let remove = self.insert.is_some();
        if let Some(m) = self.insert {
            marks.insert(index, m)
        }
        Change {
            index,
            remove,
            insert,
        }
    }
}
#[derive(Default)]
pub struct Edit {
    pub index: Option<usize>,
    pub drag: Option<Pt>,
    pub caret: usize,
    pub all: bool,
    pub dirty: bool,
}
impl Shot {
    pub fn reframe(&mut self, desktop: &Canvas, view: Box4) {
        debug_assert!(self.active.is_none());
        // Marks and their history are crop-local. Preserve their screen position
        // even when they're temporarily outside the new frame.
        let delta = (self.view.0 - view.0, self.view.1 - view.1);
        let history = self
            .undo
            .iter_mut()
            .chain(&mut self.redo)
            .filter_map(|change| change.insert.as_mut());
        for mark in self.marks.iter_mut().chain(history) {
            mark.offset(delta);
        }
        self.view = view;
        self.original = desktop.crop(view);
        if (self.work.w, self.work.h) != (view.2, view.3) {
            self.work = Canvas::new(view.2, view.3);
        }
        self.render();
    }

    pub fn render(&self) {
        let c = &self.work;
        unsafe {
            BitBlt(c.dc, 0, 0, c.w, c.h, self.original.dc, 0, 0, SRCCOPY);
        }
        let caret = Some((self.edit.caret, self.edit.all));
        for (i, m) in self.marks.iter().enumerate() {
            if self.edit.index == Some(i) {
                if let Some(active) = &self.active {
                    active.draw(c, caret)
                }
            } else {
                m.draw(c, None)
            }
        }
        if let Some(m) = self.active.as_ref().filter(|_| self.edit.index.is_none()) {
            m.draw(c, caret)
        }
    }
    pub fn highlight(&self, frame: &Canvas) {
        if let Some(mark) = self.active.as_ref().filter(|_| self.edit.index.is_some()) {
            let (x, y, w, h) = mark.rect(&self.work);
            let (u, v, sw, sh) = self.view;
            let left = u + x - 5;
            let top = v + y - 5;
            unsafe {
                let dc = frame.dc;
                let saved = SaveDC(dc);
                IntersectClipRect(dc, u, v, u + sw, v + sh);
                DrawFocusRect(
                    dc,
                    &RECT {
                        left,
                        top,
                        right: left + w + 10,
                        bottom: top + h + 10,
                    },
                );
                RestoreDC(dc, saved);
            }
        }
    }
    pub fn commit(&mut self, delete: bool) {
        let edit = std::mem::take(&mut self.edit);
        if let Some(mark) = self.active.take() {
            let remove = edit.index.is_some();
            let insert =
                (!delete && (mark.tool != Tool::Text || !mark.text.is_empty())).then_some(mark);
            if (remove && (edit.dirty || delete)) || (!remove && insert.is_some()) {
                let change = Change {
                    index: edit.index.unwrap_or(self.marks.len()),
                    remove,
                    insert,
                };
                self.undo.push(change.apply(&mut self.marks));
                self.redo.clear();
            }
            self.render();
        }
    }
    pub fn finish(&mut self) {
        self.commit(false)
    }
    pub fn history(&mut self, undo: bool) {
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(change) = from.pop() {
            to.push(change.apply(&mut self.marks));
            self.render()
        }
    }
    pub fn select(&mut self, p: Pt) {
        if let Some(i) = self.marks.iter().rposition(|m| m.hit(&self.work, p)) {
            let mark = self.marks[i].clone();
            self.edit = Edit {
                index: Some(i),
                drag: Some(p),
                caret: mark.caret_at(&self.work, p),
                ..Default::default()
            };
            self.active = Some(mark);
            self.render();
        }
    }
    pub fn translate(&mut self, p: Pt) {
        if let (Some(m), Some(prev)) = (&mut self.active, self.edit.drag.replace(p)) {
            let (dx, dy) = (p.0 - prev.0, p.1 - prev.1);
            if dx != 0 || dy != 0 {
                m.offset((dx, dy));
                self.edit.dirty = true;
                self.render()
            }
        }
    }
    pub fn next_step(&self) -> Vec<u16> {
        let last = self
            .marks
            .iter()
            .filter(|m| m.tool == Tool::Step)
            .filter_map(|m| String::from_utf16_lossy(&m.text).parse::<usize>().ok())
            .max()
            .unwrap_or(0);
        (last + 1).to_string().encode_utf16().collect()
    }
    pub fn type_key(&mut self, k: u16, character: bool) -> bool {
        let Some(m) = self.active.as_mut() else {
            return false;
        };
        if !character && k == VK_DELETE && self.edit.index.is_some() && m.tool != Tool::Text {
            self.commit(true);
            return true;
        }
        if m.tool != Tool::Text {
            return false;
        }
        let e = &mut self.edit;
        let t = &mut m.text;
        let prev = e.caret.saturating_sub(1);
        let prev = if matches!(t.get(prev), Some(0xdc00..=0xdfff)) {
            prev.saturating_sub(1)
        } else {
            prev
        };
        let next = (e.caret
            + if matches!(t.get(e.caret), Some(0xd800..=0xdbff)) {
                2
            } else {
                1
            })
        .min(t.len());
        match (character, k) {
            (true, 1) => e.all = true,
            (false, VK_LEFT | VK_RIGHT | VK_HOME | VK_END) => {
                e.caret = match k {
                    VK_LEFT => prev,
                    VK_RIGHT => next,
                    VK_HOME => 0,
                    _ => t.len(),
                };
                e.all = false;
            }
            (true, 8 | 32..) | (false, VK_DELETE) => {
                if e.all {
                    t.clear();
                    e.caret = 0;
                    e.all = false
                } else if k == 8 {
                    t.drain(prev..e.caret);
                    e.caret = prev
                } else if !character {
                    t.drain(e.caret..next);
                }
                if character && k >= 32 {
                    t.insert(e.caret, k);
                    e.caret += 1
                }
                e.dirty = true;
            }
            _ => return false,
        }
        self.render();
        true
    }
}

#[test]
fn independent_strokes_and_history() {
    let original = Canvas::new(320, 180);
    original.panel((0, 0, 320, 180), WHITE, 0);
    let mut s = Shot {
        original,
        work: Canvas::new(320, 180),
        name: "test".into(),
        marks: vec![],
        undo: vec![],
        redo: vec![],
        active: None,
        edit: Edit::default(),
        view: (0, 0, 320, 180),
    };
    for y in [20, 90] {
        s.active = Some(Mark {
            tool: Tool::Pen,
            font: default_font(),
            pts: vec![(10, y), (270, y)],
            color: 0x1faa44,
            size: 4,
            text: vec![],
        });
        s.finish();
    }
    s.select((70, 40));
    assert!(s.active.is_none());
    s.select((70, 20));
    s.translate((70, 45));
    s.finish();
    assert_eq!(s.work.pixel((50, 20)), WHITE);
    assert_eq!(s.work.pixel((50, 45)), 0x1faa44);
    assert_eq!(s.work.pixel((50, 90)), 0x1faa44);
    s.select((70, 45));
    assert!(s.type_key(VK_DELETE, false));
    assert_eq!(s.marks.len(), 1);
    s.history(true);
    assert_eq!(s.marks[0].pts[0], (10, 45));
    s.history(true);
    assert_eq!(s.marks[0].pts[0], (10, 20));
    s.history(false);
    assert_eq!(s.marks[0].pts[0], (10, 45));
    s.history(false);
    assert_eq!(s.marks[0].pts[0], (10, 90));

    let desktop = s.original.crop(s.view);
    s.history(true);
    s.reframe(&desktop, (20, 60, 120, 80));
    assert_eq!(s.work.pixel((30, 30)), 0x1faa44);
    s.history(true);
    assert_eq!(s.marks[0].pts[0], (-10, -40));
    s.reframe(&desktop, (0, 0, 320, 180));
    assert_eq!(s.work.pixel((50, 20)), 0x1faa44);
    s.history(false);
    assert_eq!(s.work.pixel((50, 45)), 0x1faa44);
    s.history(false);
    assert_eq!(s.marks.len(), 1);
}
