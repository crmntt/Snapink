use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;

struct Runtime(usize);
impl Drop for Runtime {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { gp::GdiplusShutdown(self.0) }
        }
    }
}
thread_local! {
    static GDI_PLUS:Runtime={
        let mut token=0;
        let options=gp::GdiplusStartupInput{GdiplusVersion:1,..Default::default()};
        unsafe{gp::GdiplusStartup(&mut token,&options,null_mut());}
        Runtime(token)
    };
}

impl Canvas {
    // Draw directly to the original-resolution DIB. Only the ink is filtered.
    fn smooth(&self, draw: impl FnOnce(*mut gp::GpGraphics) -> bool) -> bool {
        if !GDI_PLUS.with(|rt| rt.0 != 0) {
            return false;
        }
        unsafe {
            let mut g = null_mut();
            if gp::GdipCreateFromHDC(self.dc, &mut g) != 0 {
                return false;
            }
            gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
            gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
            let ok = draw(g);
            gp::GdipDeleteGraphics(g);
            ok
        }
    }
    pub fn stroke(&self, points: &[Pt], color: u32, width: i32) {
        if let [pt] = points {
            self.disc(*pt, width / 2, color);
            return;
        }
        if points.is_empty() {
            return;
        }
        let pts: Vec<_> = points
            .iter()
            .map(|&(x, y)| gp::Point { X: x, Y: y })
            .collect();
        let ok = self.smooth(|g| unsafe {
            let mut pen = null_mut();
            if gp::GdipCreatePen1(color | 0xff000000, width as f32, gp::UnitPixel, &mut pen) != 0 {
                return false;
            }
            gp::GdipSetPenLineJoin(pen, gp::LineJoinRound);
            gp::GdipSetPenLineCap197819(pen, gp::LineCapRound, gp::LineCapRound, gp::DashCapRound);
            let result = gp::GdipDrawLinesI(g, pen, pts.as_ptr(), pts.len() as _);
            gp::GdipDeletePen(pen);
            result == 0
        });
        if !ok {
            self.line(points, color, width)
        }
    }
    pub fn disc(&self, (x, y): Pt, r: i32, color: u32) {
        let ok = self.smooth(|g| unsafe {
            let mut brush = null_mut();
            if gp::GdipCreateSolidFill(color | 0xff000000, &mut brush) != 0 {
                return false;
            }
            let result = gp::GdipFillEllipseI(g, brush.cast(), x - r, y - r, 2 * r, 2 * r);
            gp::GdipDeleteBrush(brush.cast());
            result == 0
        });
        if !ok {
            self.panel((x - r, y - r, r * 2, r * 2), color, r)
        }
    }
}

#[test]
fn smooth_ink_on_flat_background() {
    let c = Canvas::new(100, 100);
    c.panel((0, 0, 100, 100), WHITE, 0);
    c.stroke(&[(10, 13), (85, 44)], 0, 4);
    c.disc((48, 74), 15, 0);
    for rect in [(10, 10, 75, 40), (30, 55, 36, 36)] {
        let rgb = c.crop(rect).rgb();
        assert!(rgb.iter().filter(|&&v| v > 0 && v < 255).count() > 60);
    }
    assert_eq!(c.pixel((48, 74)), 0);
    assert_eq!(c.pixel((90, 80)), WHITE);
}
