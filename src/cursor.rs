use super::*;

// A centered hotspot preserves the exact selected pixel. Alpha is premultiplied
// for CreateIconIndirect, including the low-contrast outer edge.
pub struct Pointer(HCURSOR);
impl Drop for Pointer {
    fn drop(&mut self) {
        unsafe {
            DestroyCursor(self.0);
        }
    }
}
impl Pointer {
    pub unsafe fn new(brush: Option<(u32, i32)>) -> Option<Self> {
        let side = brush.map_or(32, |(_, size)| (size + 12).max(32)) as usize;
        let center = side / 2 - 1;
        let mut tile = Canvas::new(side as _, side as _);
        for (i, pix) in tile.pixels_mut().iter_mut().enumerate() {
            let x = (i % side) as f32 - center as f32;
            let y = (i / side) as f32 - center as f32;
            let ax = x.abs();
            let ay = y.abs();
            let radius = x.hypot(y);
            let end = ((ax.max(ay) - 7.5).abs() - 2.5).max(0.);
            let arm = end.hypot(ax.min(ay)) - 0.85;
            let edge = if let Some((_, n)) = brush {
                (radius - (n as f32 / 2. + if n > 12 { 0. } else { 3. })).abs() - 0.8
            } else {
                arm.min(radius - 1.15)
            };
            let alpha = (1.40 - edge).clamp(0., 1.);
            let white = (0.5 - edge).clamp(0., 1.);
            let mut color = mix(0x202032, WHITE, (256. * white) as _);
            if let Some((c, n)) = brush {
                let coverage = (n as f32 * 0.5 + 0.5 - radius).clamp(0., 1.);
                if n <= 12 && coverage > 0. {
                    *pix = ((coverage * 255.) as u32) << 24 | mix(0, c, (256. * coverage) as _);
                    continue;
                }
            }
            color = mix(0, color, (256. * alpha) as _);
            *pix = ((alpha * 255.) as u32) << 24 | color;
        }
        let zeros = vec![0u8; side * side.div_ceil(16) * 2];
        let mask = CreateBitmap(side as _, side as _, 1, 1, zeros.as_ptr().cast());
        if mask.is_null() {
            return None;
        }
        let info = ICONINFO {
            fIcon: 0,
            xHotspot: center as _,
            yHotspot: center as _,
            hbmMask: mask,
            hbmColor: GetCurrentObject(tile.dc, OBJ_BITMAP as _),
        };
        let cursor = CreateIconIndirect(&info);
        DeleteObject(mask);
        (!cursor.is_null()).then(|| Self(cursor))
    }
}
#[derive(Default)]
pub struct Pointers {
    cross: Option<Pointer>,
    brush: Option<((u32, i32), Pointer)>,
}
impl App {
    pub unsafe fn precision_cursor(&mut self, brush: bool) {
        let cursors = &mut self.pointers;
        let ptr = if brush {
            let key = (self.color, self.tool.width(self.size));
            if cursors.brush.as_ref().is_none_or(|(old, _)| *old != key) {
                cursors.brush = Pointer::new(Some(key)).map(|p| (key, p))
            }
            cursors.brush.as_ref().map(|(_, p)| p)
        } else {
            if cursors.cross.is_none() {
                cursors.cross = Pointer::new(None)
            }
            cursors.cross.as_ref()
        };
        SetCursor(ptr.map_or_else(|| LoadCursorW(null_mut(), IDC_CROSS), |p| p.0));
    }
}

#[test]
fn cursor_rendering() {
    unsafe {
        let preview = Canvas::new(288, 96);
        preview.panel((0, 0, 288, 48), BG, 0);
        preview.panel((0, 48, 288, 48), WHITE, 0);
        for (i, brush) in [
            None,
            Some((0xff395d, 2)),
            Some((0x32ce9d, 4)),
            Some((0x7663ff, 8)),
            Some((0xffb000, 12)),
            Some((WHITE, 12)),
        ]
        .into_iter()
        .enumerate()
        {
            let pointer = Pointer::new(brush).unwrap();
            for y in [9, 57] {
                let x = 9 + i as i32 * 48;
                assert_ne!(
                    DrawIconEx(
                        preview.dc,
                        x,
                        y,
                        pointer.0,
                        32,
                        32,
                        0,
                        null_mut(),
                        DI_NORMAL
                    ),
                    0
                );
                if let Some((c, _)) = brush {
                    assert_eq!(preview.pixel((x + 15, y + 15)), c)
                }
            }
        }
        println!(
            "{}",
            output::save(
                &PathBuf::from("target"),
                "pointers",
                false,
                288,
                96,
                &preview.rgb()
            )
            .unwrap()
            .display()
        );
    }
}
