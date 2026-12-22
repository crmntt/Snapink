use super::*;
use windows_sys::Win32::System::Memory::*;
pub(super) unsafe fn copy_text(owner: HWND, value: &str) -> bool {
    let data = wide(value);
    let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
    if mem.is_null() {
        return false;
    }
    let ptr = GlobalLock(mem);
    if !ptr.is_null() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast(), data.len());
        GlobalUnlock(mem);
        if OpenClipboard(owner) != 0 {
            let done = EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null();
            CloseClipboard();
            if done {
                return true;
            }
        }
    }
    GlobalFree(mem);
    false
}
fn hex(color: u32) -> String {
    format!("#{color:06X}")
}
unsafe fn monitor(p: Pt, origin: Pt) -> Box4 {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(
        MonitorFromPoint(
            POINT {
                x: p.0 + origin.0,
                y: p.1 + origin.1,
            },
            MONITOR_DEFAULTTONEAREST,
        ),
        &mut m,
    );
    let r = m.rcMonitor;
    (
        r.left - origin.0,
        r.top - origin.1,
        r.right - r.left,
        r.bottom - r.top,
    )
}
impl App {
    // Position panels on the monitor containing their toolbar button. Prefer
    // the side outside the capture if the panel fits there.
    pub unsafe fn popup_area(
        &self,
        anchor: i32,
        width: i32,
        min_height: i32,
        height: i32,
    ) -> Option<Box4> {
        let d = self.desktop.as_ref()?;
        let s = self.shot.as_ref()?;
        let x = self.bar.0 + anchor;
        let by = self.bar.1;
        let (l, t, w, h) = monitor((x, by + BAR_H / 2), d.origin);
        let right = (l + w).min(d.image.w) - 8;
        let bottom = (t + h).min(d.image.h) - 8;
        let left = l.max(0) + 8;
        let top = t.max(0) + 8;
        let mut px = (x - width / 2).clamp(left, (right - width).max(left));
        let below = by + BAR_H + 10;
        let above = by - 10;
        let room_below = bottom - below;
        let room_above = above - top;
        let down = if room_below >= height && room_above >= height {
            by >= s.view.1 + s.view.3
        } else {
            room_below >= room_above
        };
        let room = if down { room_below } else { room_above };
        let height = height.min(room.max(min_height));
        let py = if down {
            below.min(bottom - height)
        } else {
            above - height
        }
        .max(top);
        if let Some(m) = s.active.as_ref().filter(|m| m.tool == Tool::Text) {
            let (tx, ty, tw, th) = m.rect(&s.work);
            let (tx, ty) = (tx + s.view.0, ty + s.view.1);
            if ty < py + height + 12
                && ty + th + 12 > py
                && tx < px + width + 12
                && tx + tw + 12 > px
            {
                if let Some(best) = [tx - width - 16, tx + tw + 16]
                    .into_iter()
                    .filter(|&u| u >= left && u + width <= right)
                    .min_by_key(|&u| u.abs_diff(px))
                {
                    px = best;
                }
            }
        }
        Some((px, py, width, height))
    }
    pub unsafe fn open_palette(&mut self) {
        let recent = &self.prefs.styles.colors;
        let h = palette::height(recent);
        if let Some((x, y, _, _)) =
            self.popup_area(palette::anchor(self.bar_width), palette::W, h, h)
        {
            let dirty = self.shot.as_ref().is_some_and(|s| s.edit.dirty);
            self.palette = Some(palette::Palette::new((x, y), self.color, dirty, recent))
        }
    }
    fn auto_save_region(&self) -> bool {
        self.prefs.auto_save && !self.ocr_select && self.pending.is_none() && self.shot.is_none()
    }
    pub unsafe fn edit_region(&mut self, r: Box4) {
        if self.shot.is_none() {
            self.restore_style();
            self.hide_bar = false;
        }
        self.flyout = None;
        self.holding = None;
        let d = self.desktop.as_ref().unwrap();
        let (x, y, w, h) = r;
        let center = (x + w / 2, y + h / 2);
        let name = self
            .targets
            .hover
            .filter(|t| t.rect == r)
            .and_then(|t| t.process())
            .and_then(|pid| output::process_name(pid))
            .unwrap_or_else(|| {
                output::app_name((d.origin.0 + center.0, d.origin.1 + center.1), self.overlay)
            });
        self.targets.hover = None;
        if let Some(s) = &mut self.shot {
            s.reframe(&d.image, r);
            s.name = name;
        } else {
            let original = d.image.crop(r);
            self.shot = Some(Shot {
                original,
                work: d.image.crop(r),
                name,
                marks: vec![],
                edit: Default::default(),
                undo: vec![],
                redo: vec![],
                active: None,
                view: r,
            });
        }
        let (l, t, mw, mh) = monitor(d.end, d.origin);
        self.bar_width = toolbar_width(mw.min(d.image.w));
        let available = ((l + mw).min(d.image.w) - l - self.bar_width).max(0);
        let margin = 8.min(available / 2);
        let left = (center.0 - self.bar_width / 2).clamp(l + margin, l + available - margin);
        let top = if y + h + BAR_H + 20 <= t + mh {
            y + h + 16
        } else if y >= t + BAR_H + 20 {
            y - BAR_H - 16
        } else {
            t + 16
        };
        self.motion.reset(self.main);
        if !self.hide_bar {
            self.motion.play(self.main, Track::Bar, 0., 1., 205);
        }
        self.bar = (left, top);
        self.mouse = d.end;
        self.status.clear();
        self.buttons.clear();
    }

    pub unsafe fn paint_overlay(&mut self, dc: HDC) {
        self.draw_overlay(dc, false)
    }
    pub unsafe fn draw_overlay(&mut self, dc: HDC, tick: bool) {
        let auto_save = self.auto_save_region();
        let sampling = self.palette.as_ref().is_some_and(|p| p.sample);
        let editing = self.shot.is_some() && self.adjust.is_none();
        let controls = if !sampling && editing && !self.hide_bar {
            let bar = Canvas::new(self.bar_width, BAR_H);
            let tip = self.toolbar(&bar);
            Some((bar, tip))
        } else {
            None
        };
        let menu = self
            .flyout
            .filter(|_| controls.is_some())
            .and_then(|pair| self.tool_menu(pair));
        let Some(d) = self.desktop.as_mut() else {
            return;
        };
        let (w, h) = (d.image.w, d.image.h);
        let snap = self.targets.hover.filter(|_| {
            !editing
                && self
                    .adjust
                    .as_ref()
                    .is_none_or(|a| a.handle == selection::Handle::New)
        });
        let selection = snap
            .map(|t| t.rect)
            .or_else(|| d.selection_rect(self.adjust.as_ref()));
        let frame = &mut d.frame;
        if d.picker || sampling {
            let p = if sampling {
                (self.mouse.0.clamp(0, w - 1), self.mouse.1.clamp(0, h - 1))
            } else {
                d.end
            };
            let (l, t, mw, mh) = monitor(p, d.origin);
            let x = if p.0 + LENS_W + 20 < l + mw {
                p.0 + 20
            } else {
                p.0 - LENS_W - 20
            };
            let y = if p.1 + LENS_H + 20 < t + mh {
                p.1 + 20
            } else {
                p.1 - LENS_H - 20
            };
            let panel = Canvas::new(LENS_W, LENS_H);
            panel.magnifier(
                &d.image,
                p,
                if sampling {
                    "Click to sample"
                } else if self.status.is_empty() {
                    "Click to copy"
                } else {
                    "Click to retry"
                },
            );
            let (a, b, u, v) = if let Some((old_x, old_y)) = self.lens {
                let left = (old_x.min(x) - PAD).max(0);
                let top = (old_y.min(y) - PAD).max(0);
                (
                    left,
                    top,
                    (x.max(old_x) + LENS_W + PAD).min(w) - left,
                    (y.max(old_y) + LENS_H + PAD).min(h) - top,
                )
            } else {
                (0, 0, w, h)
            };
            BitBlt(frame.dc, a, b, u, v, d.image.dc, a, b, SRCCOPY);
            frame.float(&panel, (x, y), (0, LENS_W), 16);
            BitBlt(dc, a, b, u, v, frame.dc, a, b, SRCCOPY);
            self.lens = Some((x, y));
            return;
        }
        // Keep a clean desktop and selection behind the controls. Timer frames only
        // composite the strip that can change, even on multi-monitor desktops.
        if (!tick || snap.is_some())
            && (!editing || !self.shot.as_ref().is_some_and(|s| s.view == (0, 0, w, h)))
        {
            BitBlt(
                frame.dc,
                0,
                0,
                w,
                h,
                self.shade.as_ref().unwrap_or(&d.image).dc,
                0,
                0,
                SRCCOPY,
            );
        }
        if let Some(s) = self.shot.as_ref().filter(|_| editing) {
            let (x, y, u, v) = s.view;
            if !tick {
                BitBlt(frame.dc, x, y, u, v, s.work.dc, 0, 0, SRCCOPY);
                frame.selection(s.view);
                s.highlight(frame.dc);
            }
            if let Some((bar, tip)) = controls {
                let (bx, by) = self.bar;
                let mut left = (bx - 260).max(0);
                let mut top = (by - 76).max(0);
                let mut right = (bx + self.bar_width + 260).min(w);
                let mut bottom = (by + BAR_H + 76).min(h);
                let popup = if let Some(p) = &self.fonts {
                    Some((p.origin, p.draw(self.mouse)))
                } else {
                    self.palette
                        .as_ref()
                        .map(|p| (p.origin, p.draw(self.mouse)))
                };
                if let Some(((px, py), panel)) = &popup {
                    left = left.min((px - PAD).max(0));
                    right = right.max((px + panel.w + PAD).min(w));
                    top = top.min((py - PAD).max(0));
                    bottom = bottom.max((py + panel.h + PAD).min(h));
                }
                let mut patch = frame.crop((left, top, right - left, bottom - top));
                let phase = self.motion.phase(Track::Bar);
                for (i, (start, width)) in groups(self.bar_width).into_iter().enumerate() {
                    let t = motion::ease((phase - i as f32 * 0.085) / 0.83);
                    let offset = ((1. - t) * 8.).round() as i32;
                    patch.fade(
                        &bar,
                        (bx - left + start, by - top + offset),
                        (start, width),
                        17,
                        t,
                    );
                }
                if let Some((menu, (mx, my))) = menu {
                    patch.float(&menu, (mx - left, my - top), (0, menu.w), 14)
                }
                if let Some(((px, py), panel)) = popup {
                    patch.float(&panel, (px - left, py - top), (0, panel.w), 18);
                } else if let Some((center, text)) = tip {
                    let anchor = bx + center;
                    let (l, t, mw, mh) = monitor((anchor, by + BAR_H / 2), d.origin);
                    let width = (text.chars().count() as i32 * 7 + 30).clamp(128, 460);
                    let px = (anchor - width / 2).clamp(l + 4, (l + mw - width - 4).max(l + 4));
                    let below = by + BAR_H + 10;
                    let above = by - 42;
                    let py = if below + 32 < t + mh && (by >= y + v || above < t) {
                        below
                    } else {
                        above.max(t)
                    };
                    let appear = self
                        .buttons
                        .iter()
                        .find(|(r, _)| inside(*r, self.mouse))
                        .map(|(_, a)| {
                            motion::ease((self.motion.phase(Track::Hover(*a)) - 0.38) / 0.62)
                        })
                        .unwrap_or(1.)
                        * motion::ease(phase);
                    let slip = ((1. - appear) * 4.).round() as i32;
                    patch.fade_bubble(
                        (px - left, py - top + if py < by { slip } else { -slip }),
                        width,
                        &text,
                        appear,
                    );
                }
                present_patch(dc, frame, &patch, (left, top), tick);
                return;
            }
        } else if let Some(r) = selection {
            if self.shade.is_some() {
                let source = self
                    .adjust
                    .as_ref()
                    .and_then(|drag| drag.preview.as_ref())
                    .unwrap_or(&d.image);
                BitBlt(frame.dc, r.0, r.1, r.2, r.3, source.dc, r.0, r.1, SRCCOPY);
            }
            frame.selection(r);
            let (l, t, mw, mh) = monitor(d.end, d.origin);
            let audio = self.pending == Some(Mode::Video) && self.prefs.app_audio;
            let label = if audio {
                format!("{} × {}   ·   {}", r.2, r.3, self.targets.audio_label(r))
            } else if snap.is_some() {
                format!("{} × {}   ·   Click window or drag an area", r.2, r.3)
            } else {
                format!("{} × {} px", r.2, r.3)
            };
            let width = (if audio {
                360
            } else if snap.is_some() {
                324
            } else {
                136
            })
            .min(mw)
            .min(w);
            let (left, top) = if snap.is_some() {
                // Keep an inset edge visible on maximized and full-screen windows.
                let (x, y, w, h) = r;
                let (right, bottom) = (x + w - 1, y + h - 1);
                frame.line(
                    &[(x, y), (right, y), (right, bottom), (x, bottom), (x, y)],
                    0xa58aff,
                    2,
                );
                (x + (w - width) / 2, y + 14)
            } else {
                (
                    d.end.0 + 18,
                    if d.end.1 + 52 < t + mh {
                        d.end.1 + 16
                    } else {
                        d.end.1 - 48
                    },
                )
            };
            let bx = left.clamp(l, ((l + mw).min(w) - width).max(l));
            let by = top.clamp(t, ((t + mh).min(h) - 40).max(t));
            frame.bubble((bx, by), width, &label);
        } else {
            let (x, y, width, _) = monitor(d.end, d.origin);
            let x = x.clamp(0, w - 1);
            let y = y.clamp(0, (h - 76).max(0));
            let width = width.min(w - x);
            let hint = Canvas::new(300, 44);
            hint.selection_hint(auto_save, self.ocr_select);
            let t = self.motion.value(Track::Hint, 1.);
            let left = (x + width / 2 - 150 - PAD).max(0);
            let top = (y + 32 - PAD - 8).max(0);
            let mut patch = frame.crop((
                left,
                top,
                (300 + 2 * PAD).min(w - left),
                (52 + 2 * PAD).min(h - top),
            ));
            patch.fade(
                &hint,
                (
                    x + width / 2 - 150 - left,
                    y + 32 - top - ((1. - t) * 8.).round() as i32,
                ),
                (0, 300),
                20,
                t,
            );
            present_patch(dc, frame, &patch, (left, top), tick);
            return;
        }
        BitBlt(dc, 0, 0, w, h, frame.dc, 0, 0, SRCCOPY);
    }
    pub unsafe fn select_input(&mut self, msg: u32, k: u16, p: Pt) {
        let hw = self.overlay;
        let cancel = msg == WM_RBUTTONDOWN || (msg == WM_KEYDOWN && k == VK_ESCAPE);
        let lost = msg == WM_MOUSEMOVE
            && self.desktop.as_ref().is_some_and(|d| d.start.is_some())
            && GetCapture() != hw;
        if (cancel || lost) && self.adjust.take().is_some() {
            if GetCapture() == hw {
                ReleaseCapture();
            }
            self.desktop.as_mut().unwrap().start = None;
            self.paint(hw);
            return;
        }
        if msg == CLOSE || cancel {
            self.return_to_tray();
            return;
        }
        let Some(d) = self.desktop.as_mut() else {
            return;
        };
        let p = (p.0.clamp(0, d.image.w - 1), p.1.clamp(0, d.image.h - 1));
        if d.picker {
            if msg == WM_MOUSEMOVE || msg == WM_LBUTTONDOWN {
                d.end = p
            }
            if msg == WM_LBUTTONDOWN || (msg == WM_KEYDOWN && k == VK_RETURN) {
                let col = d.image.pixel(d.end);
                let text = hex(col);
                if copy_text(self.main, &text) {
                    self.return_to_tray();
                    self.remember(|styles, _| styles.sample(col));
                    if self.prefs.native {
                        notifications::color(col);
                    }
                    return;
                } else {
                    self.status = "Retry".into()
                }
            }
            if msg == WM_MOUSEMOVE || !self.status.is_empty() {
                self.paint(hw)
            }
            return;
        }
        let free = self
            .adjust
            .as_ref()
            .is_none_or(|a| a.handle == selection::Handle::New);
        if free && d.start.is_none() && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN) {
            let changed = self.targets.point(p);
            d.end = p;
            if msg == WM_MOUSEMOVE {
                if changed {
                    self.paint(hw);
                }
                return;
            }
        }
        let p = d.endpoint(p);
        if let Some(start) = d
            .start
            .filter(|_| free && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP))
        {
            self.targets.update_drag(start, p);
        }
        match msg {
            WM_LBUTTONDOWN => {
                self.motion.reset(self.main);
                SetCapture(hw);
                d.start = Some(p);
                d.end = p
            }
            WM_MOUSEMOVE if d.start.is_some() => {
                d.end = p;
                self.paint(hw)
            }
            WM_LBUTTONUP if d.start.is_some() => {
                ReleaseCapture();
                d.end = p;
                let snap = self.targets.hover.filter(|_| free);
                let r = snap
                    .map(|t| t.rect)
                    .unwrap_or_else(|| d.selection_rect(self.adjust.as_ref()).unwrap());
                d.start = None;
                if r.2 > 1 && r.3 > 1 {
                    self.adjust = None;
                    if self.shot.as_ref().is_some_and(|s| s.view == r) {
                        self.paint(hw);
                        return;
                    }
                    if self.ocr_select {
                        let pixels = ocr::image_data(&d.image.crop(r));
                        self.return_to_tray();
                        self.start_ocr(pixels);
                        return;
                    }
                    if let Some(mode) = self.pending {
                        let area = (d.origin.0 + r.0, d.origin.1 + r.1, r.2, r.3);
                        let target = self.targets.source(r);
                        self.begin_film(area, mode, target);
                        return;
                    }
                    let auto_save = self.auto_save_region();
                    self.edit_region(r);
                    if auto_save {
                        self.motion.reset(self.main);
                        ShowWindow(hw, SW_HIDE);
                        self.act(Action::Save);
                        return;
                    }
                }
                self.paint(hw)
            }
            _ => (),
        }
    }
}
unsafe fn present_patch(dc: HDC, base: &Canvas, patch: &Canvas, (x, y): Pt, tick: bool) {
    if !tick {
        let saved = SaveDC(dc);
        ExcludeClipRect(dc, x, y, x + patch.w, y + patch.h);
        BitBlt(dc, 0, 0, base.w, base.h, base.dc, 0, 0, SRCCOPY);
        RestoreDC(dc, saved);
    }
    BitBlt(dc, x, y, patch.w, patch.h, patch.dc, 0, 0, SRCCOPY);
}
#[test]
fn exact_color() {
    let c = Canvas::new(10, 10);
    c.panel((0, 0, 10, 10), 0x03a4f7, 0);
    assert_eq!(hex(c.pixel((3, 3))), "#03A4F7")
}

#[test]
fn preview_on_light_and_dark() {
    // Render the native overlay over generated content without reading the desktop.
    let (w, h) = (1000, 470);
    let mut app = App::new();
    let r = (164, 62, 592, 224);
    let image = Canvas::new(w, h);
    let out = Canvas::new(w, h);
    image.panel((0, 0, w / 2, h), 0xf5f5fa, 0);
    image.panel((w / 2, 0, w / 2, h), BG, 0);
    for x in (10..w).step_by(20) {
        for y in (10..h).step_by(20) {
            image.panel((x, y, 2, 2), if x < w / 2 { 0xd9d9e1 } else { 0x292a32 }, 1);
        }
    }
    app.desktop = Some(Desktop {
        image,
        frame: Canvas::new(w, h),
        origin: (0, 0),
        picker: false,
        start: None,
        end: (756, 286),
    });
    unsafe { app.edit_region(r) }
    app.bar = ((w - app.bar_width) / 2, 306);
    app.prefs.styles.outline.enabled = true;
    let s = app.shot.as_mut().unwrap();
    s.marks.push(Mark {
        font: editor::default_font(),
        tool: Tool::Arrow,
        pts: vec![(148, 142), (228, 79)],
        outline: app.prefs.styles.outline,
        color: COLORS[0],
        size: 5,
        text: vec![],
    });
    s.render();
    let saved = s.work.rgb();
    unsafe { app.paint_overlay(out.dc) }
    let image = &app.desktop.as_ref().unwrap().image;
    for x in [34, w - 36] {
        assert_eq!(out.pixel((x, 174)), image.pixel((x, 174)));
    }
    assert_eq!(out.crop(r).rgb(), saved);
    assert_ne!(out.pixel((156, 160)), image.pixel((156, 160)));
    let dir = PathBuf::from("target");
    println!(
        "{}",
        output::save(&dir, "floating", false, w as _, h as _, &out.rgb())
            .unwrap()
            .display()
    );
    // Flyouts have to remain reachable even with the toolbar against an edge.
    let menus = Canvas::new(650, 150);
    for (i, pair) in TOOL_PAIRS.into_iter().enumerate() {
        app.bar = if i == 2 {
            (w - app.bar_width, h - BAR_H)
        } else {
            (0, 0)
        };
        app.tool = pair[0];
        app.flyout = Some(pair);
        unsafe { app.paint_overlay(out.dc) }
        for tool in pair {
            let (x, y, bw, bh) = app
                .buttons
                .iter()
                .find(|(_, act)| *act == Action::ToolChoice(tool))
                .unwrap()
                .0;
            assert!(x >= 0 && x + bw <= w && y >= 0 && y + bh <= h);
            assert!(y >= app.bar.1 + BAR_H || y + bh <= app.bar.1);
        }
        if i != 1 {
            let x = app.bar.0;
            let y = if i == 0 { 0 } else { h - 150 };
            menus.blit(
                &out.crop((x, y, 325, 150)),
                (if i == 0 { 0 } else { 325 }, 0, 325, 150),
            );
        }
    }
    println!(
        "{}",
        output::save(
            &dir,
            "tool-menus",
            false,
            menus.w as _,
            menus.h as _,
            &menus.rgb()
        )
        .unwrap()
        .display()
    );
    app.flyout = None;
    app.hide_bar = true;
    unsafe { app.paint_overlay(out.dc) }
    assert_eq!(
        out.crop((0, 306, w, 90)).rgb(),
        app.desktop
            .as_ref()
            .unwrap()
            .image
            .crop((0, 306, w, 90))
            .rgb()
    );
    app.hide_bar = false;
    app.bar = (w - app.bar_width, h - BAR_H);
    app.mouse = (app.bar.0 + 40, app.bar.1 + 20);
    unsafe { app.paint_overlay(out.dc) }
    assert_eq!(app.shot.as_ref().unwrap().work.rgb(), saved);
}

#[test]
fn palette_overlay() {
    let (w, h) = (900, 450);
    let mut app = App::new();
    let image = Canvas::new(w, h);
    image.panel((0, 0, w, h), 0xeff0f7, 0);
    for x in (10..w).step_by(20) {
        for y in (10..h).step_by(20) {
            image.panel((x, y, 2, 2), 0xdadce8, 1);
        }
    }
    app.desktop = Some(Desktop {
        image,
        frame: Canvas::new(w, h),
        origin: (0, 0),
        picker: false,
        start: None,
        end: (760, 380),
    });
    unsafe { app.edit_region((0, 0, w, h)) }
    app.bar = ((w - app.bar_width) / 2, 360);
    app.color = 0x7254e6;
    let s = app.shot.as_mut().unwrap();
    let mark = Mark {
        tool: Tool::Step,
        font: editor::default_font(),
        pts: vec![(148, 225), (222, 147)],
        outline: OutlineStyle::default(),
        color: 0x7254e6,
        size: 5,
        text: vec![49],
    };
    s.marks.push(mark.clone());
    s.marks.push(Mark {
        tool: Tool::Box,
        pts: vec![(170, 80), (350, 130)],
        size: 3,
        ..mark.clone()
    });
    s.marks.push(Mark {
        tool: Tool::Text,
        pts: vec![(192, 87)],
        text: "Snapink".encode_utf16().collect(),
        ..mark.clone()
    });
    s.marks.push(Mark {
        tool: Tool::Pen,
        pts: (0..180)
            .map(|j| {
                let t = j as f32 / 179.;
                (205 + j, (233. - 27. * (t * 10.).sin() - t * 28.) as i32)
            })
            .collect(),
        color: COLORS[0],
        ..mark
    });
    s.render();
    let original = s.work.rgb();
    let out = Canvas::new(w, h);
    unsafe {
        app.open_palette();
        app.paint_overlay(out.dc);
    }
    assert_eq!(app.shot.as_ref().unwrap().work.rgb(), original);
    println!(
        "{}",
        output::save(
            &PathBuf::from("target"),
            "custom-color",
            false,
            w as _,
            h as _,
            &out.rgb()
        )
        .unwrap()
        .display()
    );
    for bar in [(0, 0), (w - app.bar_width, h - BAR_H)] {
        app.bar = bar;
        unsafe { app.open_palette() }
        let (x, y) = app.palette.as_ref().unwrap().origin;
        assert!(x >= 8 && y >= 8 && x + palette::W <= w - 8 && y + palette::H <= h - 8);
        assert!(y > bar.1 + BAR_H || y + palette::H < bar.1);
    }
}
