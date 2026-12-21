use super::*;
pub type Pt = (i32, i32);
pub type Box4 = (i32, i32, i32, i32);
pub fn inside((x, y, w, h): Box4, p: Pt) -> bool {
    p.0 >= x && p.1 >= y && p.0 < x + w && p.1 < y + h
}
pub fn bounds(a: Pt, b: Pt) -> Box4 {
    (
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs(),
        (a.1 - b.1).abs(),
    )
}
pub fn fit((x, y, w, h): Box4, sw: i32, sh: i32) -> Box4 {
    let k = (w as f64 / sw as f64).min(h as f64 / sh as f64).min(1.);
    let (u, v) = (
        ((sw as f64 * k) as i32).max(1),
        ((sh as f64 * k) as i32).max(1),
    );
    (x + (w - u) / 2, y + (h - v) / 2, u, v)
}
fn color(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
pub struct Canvas {
    pub dc: HDC,
    pub w: i32,
    pub h: i32,
    bmp: HBITMAP,
    old: HGDIOBJ,
    ptr: *mut u8,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut ptr = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
            assert!(!bmp.is_null() && !dc.is_null(), "Bitmap allocation failed");
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as _);
            Self {
                dc,
                w,
                h,
                bmp,
                old,
                ptr: ptr.cast(),
            }
        }
    }
    pub fn pixel(&self, (x, y): Pt) -> u32 {
        assert!(x >= 0 && x < self.w && y >= 0 && y < self.h);
        unsafe {
            GdiFlush();
            self.ptr
                .cast::<u32>()
                .add(y as usize * self.w as usize + x as usize)
                .read()
                & 0xffffff
        }
    }
    fn raw(&self) -> &[u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.ptr, (self.w * self.h * 4) as usize)
        }
    }
    pub fn write_bgra(&self, writer: &mut impl std::io::Write) -> std::io::Result<()> {
        writer.write_all(self.raw())
    }
    pub fn bgra(&self) -> Vec<u8> {
        self.raw().to_vec()
    }
    pub fn load_bgra(&mut self, data: &[u8]) {
        assert_eq!(data.len(), (self.w * self.h * 4) as usize);
        unsafe {
            GdiFlush();
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr, data.len());
        }
    }
    pub fn darken(&mut self) {
        for pixel in self.pixels_mut() {
            *pixel = mix(*pixel, 0x060817, 126)
        }
    }
    pub fn rgb(&self) -> Vec<u8> {
        unsafe {
            GdiFlush();
            let mut out = Vec::with_capacity((self.w * self.h * 3) as usize);
            for pixel in std::slice::from_raw_parts(self.ptr, (self.w * self.h * 4) as usize)
                .as_chunks::<4>()
                .0
            {
                out.extend_from_slice(&[pixel[2], pixel[1], pixel[0]])
            }
            out
        }
    }
    pub fn crop(&self, (x, y, w, h): Box4) -> Self {
        unsafe {
            let c = Self::new(w, h);
            BitBlt(c.dc, 0, 0, w, h, self.dc, x, y, SRCCOPY);
            c
        }
    }
    pub fn blit(&self, s: &Self, (x, y, w, h): Box4) {
        unsafe {
            SetStretchBltMode(self.dc, HALFTONE);
            SetBrushOrgEx(self.dc, 0, 0, null_mut());
            StretchBlt(self.dc, x, y, w, h, s.dc, 0, 0, s.w, s.h, SRCCOPY);
        }
    }
    pub fn panel(&self, (x, y, w, h): Box4, c: u32, r: i32) {
        unsafe {
            let brush = CreateSolidBrush(color(c));
            let old = SelectObject(self.dc, brush);
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            // GDI with NULL_PEN excludes one device pixel on the far edges.
            // Apply that correction after scaling, even on supersampled UI surfaces.
            let mut corners = [
                POINT { x, y },
                POINT { x: x + w, y: y + h },
                POINT {
                    x: x + 2 * r,
                    y: y + 2 * r,
                },
            ];
            LPtoDP(self.dc, corners.as_mut_ptr(), 3);
            let [a, b, d] = corners;
            let saved = SaveDC(self.dc);
            SetMapMode(self.dc, MM_TEXT);
            SetWindowOrgEx(self.dc, 0, 0, null_mut());
            SetViewportOrgEx(self.dc, 0, 0, null_mut());
            RoundRect(self.dc, a.x, a.y, b.x + 1, b.y + 1, d.x - a.x, d.y - a.y);
            RestoreDC(self.dc, saved);
            SelectObject(self.dc, pen);
            SelectObject(self.dc, old);
            DeleteObject(brush);
        }
    }
    pub fn line(&self, pts: &[Pt], c: u32, width: i32) {
        unsafe {
            if pts.len() == 1 {
                let (x, y) = pts[0];
                self.panel((x - width / 2, y - width / 2, width, width), c, width);
                return;
            }
            let pen = CreatePen(PS_SOLID, width, color(c));
            let old = SelectObject(self.dc, pen);
            let points: Vec<_> = pts.iter().map(|&(x, y)| POINT { x, y }).collect();
            Polyline(self.dc, points.as_ptr(), points.len() as _);
            SelectObject(self.dc, old);
            DeleteObject(pen);
        }
    }
    pub fn label(&self, r: Box4, s: &str, size: i32, c: u32, bold: bool, center: bool) {
        let font = LOGFONTW {
            lfHeight: -size,
            lfWeight: if bold { 600 } else { 400 },
            lfQuality: ANTIALIASED_QUALITY,
            ..editor::default_font()
        };
        self.font_label(r, s, &font, c, center)
    }
    pub fn font_label(&self, (x, y, w, h): Box4, s: &str, style: &LOGFONTW, c: u32, center: bool) {
        unsafe {
            let font = CreateFontIndirectW(&LOGFONTW {
                lfQuality: ANTIALIASED_QUALITY,
                ..*style
            });
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, color(c));
            let t = wide(s);
            DrawTextW(
                self.dc,
                t.as_ptr(),
                -1,
                &mut RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { 0 },
            );
            SelectObject(self.dc, old);
            DeleteObject(font);
        }
    }
    pub unsafe fn copy(&self, owner: HWND) -> bool {
        let b = CreateBitmap(self.w, self.h, 1, 32, null_mut());
        if b.is_null() {
            return false;
        }
        GdiFlush();

        // Use a compatible bitmap for CF_BITMAP so Windows can synthesize DIB formats.
        let tmp = CreateCompatibleDC(self.dc);
        let old = SelectObject(tmp, b);
        let ok = BitBlt(tmp, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY) != 0;
        SelectObject(tmp, old);
        DeleteDC(tmp);
        // Exercise bitmap creation in UI tests without changing the user's clipboard.
        if cfg!(test) {
            DeleteObject(b);
            return ok;
        }
        if ok && OpenClipboard(owner) != 0 {
            let done = EmptyClipboard() != 0 && !SetClipboardData(2, b).is_null();
            CloseClipboard();
            if done {
                return true;
            }
        }
        DeleteObject(b);
        false
    }
}
#[test]
fn geometry() {
    assert_eq!(bounds((80, 70), (10, 20)), (10, 20, 70, 50));
    assert_eq!(fit((0, 0, 800, 600), 1920, 1080), (0, 75, 800, 450));
}

const SHADE: u32 = 0x0a061d;
pub const PAD: i32 = 24;

// RGB interpolation on a top-down, 32-bit DIB. The fourth byte is unused.
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let inv = 256 - t;
    let rb = ((a & 0xff00ff) * inv + (b & 0xff00ff) * t) >> 8;
    let g = ((a & 0xff00) * inv + (b & 0xff00) * t) >> 8;
    (rb & 0xff00ff) | (g & 0xff00)
}

impl Canvas {
    // The compositing target is a separate scratch DIB, never the captured pixels.
    pub(super) fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.ptr.cast(), self.w as usize * self.h as usize)
        }
    }
    pub fn float(&mut self, panel: &Canvas, (x, y): Pt, (sx, w): (i32, i32), radius: i32) {
        self.fade(panel, (x, y), (sx, w), radius, 1.);
    }
    pub fn fade(
        &mut self,
        panel: &Canvas,
        (x, y): Pt,
        (sx, w): (i32, i32),
        radius: i32,
        opacity: f32,
    ) {
        let alpha = (opacity.clamp(0., 1.) * 256.).round() as u32;
        if alpha == 0 {
            return;
        }
        assert!(sx >= 0 && sx + w <= panel.w);
        let (stride, height, h) = (self.w, self.h, panel.h);
        let dst = self.pixels_mut();
        let src = unsafe {
            std::slice::from_raw_parts(panel.ptr.cast::<u32>(), panel.w as usize * h as usize)
        };
        let r = radius as f32;
        let half = w as f32 * 0.5;
        let vertical = h as f32 * 0.5;
        for j in (-PAD).max(-y)..(h + PAD).min(height - y) {
            let cy = j as f32 + 0.5 - vertical;
            let dy = cy.abs() - vertical + r;
            let sy = (cy - 5.).abs() - vertical + r;
            for i in (-PAD).max(-x)..(w + PAD).min(stride - x) {
                let dx = (i as f32 + 0.5 - half).abs() - half + r;
                let sdf = |v: f32| {
                    let a = dx.max(0.);
                    let b = v.max(0.);
                    (a * a + b * b).sqrt() + dx.max(v).min(0.) - r
                };
                let edge = sdf(dy);
                let pos = ((j + y) * stride + x + i) as usize;
                let under = dst[pos];
                let mut pixel = under;
                if edge > -0.5 {
                    let drop = (1. - sdf(sy).max(0.) / 19.).max(0.);
                    let contact = (1. - edge.max(0.) / 5.).max(0.);
                    pixel = mix(
                        under,
                        SHADE,
                        (83. * drop * drop + 44. * contact * contact) as u32,
                    );
                }
                if edge < 0.5 && (0..w).contains(&i) && (0..h).contains(&j) {
                    let paint = src[(j * panel.w + sx + i) as usize];
                    // A fine top light keeps the silhouette visible on dark content.
                    let rim = (edge + 1.45).clamp(0., 1.) * (32. - 16. * cy / vertical);
                    // Keep glyphs, sampled colors and swatches opaque.
                    let base = if matches!(paint & 0xffffff, 0x161720 | 0x1b1c25) {
                        mix(under, paint, 244)
                    } else {
                        paint
                    };
                    let surface = mix(base, WHITE, rim as u32);
                    pixel = mix(pixel, surface, ((0.5 - edge).min(1.) * 256.) as u32);
                }
                dst[pos] = if alpha == 256 {
                    pixel
                } else {
                    mix(under, pixel, alpha)
                };
            }
        }
    }
    pub fn selection(&mut self, (x, y, w, h): Box4) {
        if w < 1 || h < 1 || (w == self.w && h == self.h) {
            return;
        }
        let (stride, height) = (self.w, self.h);
        let dst = self.pixels_mut();
        // Only shade the narrow perimeter. Leave both the crop and distant desktop intact.
        let reach = 18;
        for j in (-reach).max(-y)..(h + reach).min(height - y) {
            let vy = (-j).max(j - h + 1).max(0);
            let mut span = |start: i32, end: i32| {
                for i in start.max(-x)..end.min(stride - x) {
                    let vx = (-i).max(i - w + 1).max(0);
                    let distance = ((vx * vx + vy * vy) as f32).sqrt();
                    let falloff = (1. - distance / reach as f32).max(0.);
                    let pos = ((y + j) * stride + x + i) as usize;
                    let col = mix(dst[pos], SHADE, (104. * falloff * falloff) as u32);
                    dst[pos] = if vx.max(vy) == 1 { 0xa58aff } else { col };
                }
            };
            if vy == 0 {
                span(-reach, 0);
                span(w, w + reach)
            } else {
                span(-reach, w + reach)
            }
        }
        if w < 18 || h < 18 {
            return;
        }
        for (u, v, dx, dy) in [
            (x - 3, y - 3, 1, 1),
            (x + w + 2, y - 3, -1, 1),
            (x - 3, y + h + 2, 1, -1),
            (x + w + 2, y + h + 2, -1, -1),
        ] {
            let len = 14.min(w / 3).min(h / 3);
            let points = [(u + dx * len, v), (u, v), (u, v + dy * len)];
            self.line(&points, 0x6241d9, 5);
            self.line(&points, WHITE, 3);
        }
        if w >= 64 && h >= 64 {
            let (cx, cy) = (x + w / 2, y + h / 2);
            for points in [
                [(cx - 7, y - 3), (cx + 7, y - 3)],
                [(cx - 7, y + h + 2), (cx + 7, y + h + 2)],
                [(x - 3, cy - 7), (x - 3, cy + 7)],
                [(x + w + 2, cy - 7), (x + w + 2, cy + 7)],
            ] {
                self.line(&points, 0x6241d9, 5);
                self.line(&points, WHITE, 3);
            }
        }
    }
}
