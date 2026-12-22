use super::*;

impl Tool {
    pub fn brush(self) -> bool {
        matches!(self, Self::Eraser | Self::BlurBrush)
    }
    pub fn effect(self) -> bool {
        self.brush() || self == Self::BlurRect
    }
    pub fn width(self, size: i32) -> i32 {
        if self.brush() {
            8 + 4 * size
        } else {
            size
        }
    }
}

// A sliding box filter reads each pixel a constant number of times, even at
// large radii. Spread B, G, R over 16-bit lanes to sum all three together.
fn blur(pixels: &mut [u32], w: usize, h: usize, r: usize) {
    let pack = |p: u32| {
        ((p & 255) as u64) | (((p & 0xff00) as u64) << 8) | (((p & 0xff0000) as u64) << 16)
    };
    let n = (2 * r + 1) as u64;
    let average = |sum: u64| {
        let channel = |v: u64| (((v & 65535) + n / 2) / n) as u32;
        channel(sum) | channel(sum >> 16) << 8 | channel(sum >> 32) << 16
    };
    let mut line = vec![0u64; w.max(h)];
    // Two passes approximate a Gaussian falloff. Clamp at the image boundary.
    for _ in 0..2 {
        for (length, count, step, pitch) in [(w, h, 1, w), (h, w, w, 1)] {
            for j in 0..count {
                let start = j * pitch;
                for i in 0..length {
                    line[i] = pack(pixels[start + i * step]);
                }
                let mut sum = (0..=2 * r)
                    .map(|i| line[i.saturating_sub(r).min(length - 1)])
                    .sum::<u64>();
                for i in 0..length {
                    pixels[start + i * step] = average(sum);
                    sum -= line[i.saturating_sub(r)];
                    sum += line[(i + r + 1).min(length - 1)];
                }
            }
        }
    }
}

impl Mark {
    pub fn draw_effect(&self, c: &Canvas, original: &Canvas) {
        let (x, y, w, h) = self.rect(c);
        let area = if self.tool.brush() {
            (x - 1, y - 1, w + 2, h + 2)
        } else {
            (x, y, w, h)
        };
        self.effect_region(c, original, c, area);
    }
    // While dragging, repaint only the newest segment. Sample the canvas
    // from before the stroke so overlapping strokes don't build up more blur.
    pub fn effect_region(&self, c: &Canvas, original: &Canvas, base: &Canvas, (x, y, w, h): Box4) {
        let (a, b) = (x.max(0), y.max(0));
        let (u, v) = ((x + w).min(c.w) - a, (y + h).min(c.h) - b);
        if u <= 0 || v <= 0 {
            return;
        }
        let radius = if self.tool == Tool::Eraser {
            0
        } else {
            self.size + 4
        };
        let pad = 2 * radius + 1;
        let l = (x - pad).max(0);
        let t = (y - pad).max(0);
        let w = (x + w + pad).min(c.w) - l;
        let h = (y + h + pad).min(c.h) - t;
        let rect = (l, t, w, h);
        let mut source = if self.tool == Tool::Eraser {
            original.crop(rect)
        } else {
            base.crop(rect)
        };
        if radius > 0 {
            blur(source.pixels_mut(), w as usize, h as usize, radius as usize);
        }
        if self.tool == Tool::BlurRect {
            unsafe {
                BitBlt(c.dc, a, b, u, v, source.dc, a - l, b - t, SRCCOPY);
            }
            return;
        }
        let mut mask = Canvas::new(w, h);
        mask.panel((0, 0, w, h), 0, 0);
        let points: Vec<_> = self.pts.iter().map(|&(x, y)| (x - l, y - t)).collect();
        mask.stroke(&points, WHITE, self.tool.width(self.size));
        let mut area = base.crop(rect);
        for ((pixel, src), alpha) in area
            .pixels_mut()
            .iter_mut()
            .zip(source.pixels_mut())
            .zip(mask.pixels_mut())
        {
            let opacity = *alpha & 255;
            if opacity > 0 {
                *pixel = mix(*pixel, *src, opacity + 1);
            }
        }
        unsafe {
            BitBlt(c.dc, a, b, u, v, area.dc, a - l, b - t, SRCCOPY);
        }
    }
}

#[test]
fn brush_mask_and_rectangle_restore_exactly() {
    let view = (0, 0, 140, 90);
    let original = Canvas::new(140, 90);
    original.panel(view, WHITE, 0);
    original.panel((0, 0, 70, 90), 0, 0);
    let mut s = Shot {
        work: original.crop(view),
        original,
        view,
        marks: vec![],
        active: None,
        edit: Default::default(),
        name: "test".into(),
        undo: vec![],
        redo: vec![],
    };
    let mark = |tool, pts| Mark {
        tool,
        pts,
        size: 4,
        outline: OutlineStyle::default(),
        color: 0xff0000,
        text: vec![],
        font: editor::default_font(),
    };
    s.active = Some(mark(Tool::BlurRect, vec![(95, 65), (45, 25)]));
    s.finish();
    let blurred = s.work.rgb();
    assert!((60..200).contains(&(s.work.pixel((69, 30)) & 255)));
    assert_eq!(s.work.pixel((69, 24)), 0);
    s.active = Some(mark(Tool::Eraser, vec![(15, 45), (125, 45)]));
    s.finish();
    assert_eq!(s.work.pixel((69, 45)), 0);
    assert_eq!(s.work.pixel((70, 45)), WHITE);
    assert_ne!(s.work.pixel((69, 30)), 0);
    s.history(true);
    assert_eq!(s.work.rgb(), blurred);
    s.history(true);
    assert_eq!(s.work.rgb(), s.original.rgb());
    s.active = Some(mark(Tool::BlurBrush, vec![(30, 0), (70, 30), (110, 0)]));
    s.finish();
    assert_ne!(s.work.pixel((69, 30)), 0);
    assert_eq!(s.work.pixel((69, 5)), 0);
    s.active = Some(mark(Tool::Pen, vec![(20, 70), (100, 70)]));
    s.finish();
    s.active = Some(mark(Tool::Eraser, vec![(45, 70)]));
    s.finish();
    assert_eq!(s.work.pixel((45, 70)), 0);
    assert_eq!(s.work.pixel((90, 70)), 0xff0000);
    s.history(true);
    assert_eq!(s.work.pixel((45, 70)), 0xff0000);
    s.history(false);
    assert_eq!(s.work.pixel((45, 70)), 0);
    let desktop = s.original.crop(view);
    s.reframe(&desktop, (75, 0, 60, 80));
    s.reframe(&desktop, view);
    assert_eq!(s.work.pixel((45, 70)), 0);
}
