use super::*;
pub const EVENT: u32 = WM_APP + 3;
pub const MENU: u32 = WM_APP + 4;
pub const RESTORE: u32 = WM_APP + 5;
pub const SHOW: u32 = WM_APP + 6;
pub fn taskbar_created() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE
        .get_or_init(|| unsafe { RegisterWindowMessageW(windows_sys::core::w!("TaskbarCreated")) })
}
unsafe fn icon(meter: u8) -> HICON {
    let mut rgba = [0u32; 32 * 32];
    for y in 0..32 {
        for x in 0..32 {
            let a = x.min(31 - x);
            let b = y.min(31 - y);
            if a + b < 5 {
                continue;
            }
            rgba[y * 32 + x] =
                if (6..=13).contains(&a) && (6..=13).contains(&b) && (a < 10 || b < 10) {
                    0xffffffff
                } else {
                    0xff6145dc
                };
        }
    }
    if meter != 255 {
        for y in 0..32 {
            for x in 0..32 {
                let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
                let radius = dx.hypot(dy);
                let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                rgba[y * 32 + x] = if radius > 16. {
                    0
                } else if meter == 101 {
                    if radius < 11. {
                        0xffff3d61
                    } else {
                        0xff1a1b27
                    }
                } else if meter == 102 {
                    if (3.0..7.0).contains(&dx.abs()) && dy.abs() < 8. {
                        0xffffc040
                    } else {
                        0xff1a1b27
                    }
                } else if radius > 10. && angle < (meter as f32 / 100.).max(0.04) {
                    0xff66e2ba
                } else if radius > 10. {
                    0xff594489
                } else {
                    0xff1a1b27
                };
            }
        }
    }
    CreateIcon(
        GetModuleHandleW(null_mut()),
        32,
        32,
        1,
        32,
        [0u8; 128].as_ptr(),
        rgba.as_ptr().cast(),
    )
}
impl App {
    pub unsafe fn tray_progress(&mut self, level: u8) {
        if level == self.meter {
            return;
        }
        self.meter = level;
        if !self.in_tray {
            return;
        }
        let temp = if level == 255 {
            self.icon
        } else if self.ocr_job.is_some() {
            icon(ocr::percent(level))
        } else {
            icon(level)
        };
        let tip = if self.ocr_job.is_some() {
            ocr::label(level)
        } else if let Some(s) = &self.session {
            match level {
                101 => "Recording   ·   Right-click for controls".into(),
                102 => "Paused   ·   Right-click for controls".into(),
                _ => s.label(),
            }
        } else if self.updates.installing() && self.saving.is_none() {
            format!("Updating Snapink   {level}%")
        } else {
            format!("Saving screenshot   {level}%")
        };
        if level == 255 {
            self.tray(NIM_MODIFY, "");
            return;
        }
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: self.main,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP,
            hIcon: temp,
            ..Default::default()
        };
        for (t, v) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *t = v
        }
        Shell_NotifyIconW(NIM_MODIFY, &data);
        DestroyIcon(temp);
    }
    pub unsafe fn tray(&mut self, op: u32, notice: &str) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: self.main,
            uID: 1,
            uCallbackMessage: EVENT,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            ..Default::default()
        };
        if op == NIM_ADD && self.icon.is_null() {
            self.icon = icon(255)
        }
        data.hIcon = self.icon;
        let tip = format!(
            "Snapink  •  Region: {}  •  Color: {}  •  OCR: {}",
            self.key_name(if self.hot[2] { 2 } else { 0 }),
            self.key_name(3),
            self.key_name(4)
        );
        for (t, v) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *t = v
        }
        if !notice.is_empty() {
            data.uFlags |= NIF_INFO;
            for (a, b) in data.szInfo.iter_mut().take(255).zip(notice.encode_utf16()) {
                *a = b
            }
            data.szInfoTitle[..8].copy_from_slice(&wide("Snapink"));
        }
        let ok = Shell_NotifyIconW(op, &data) != 0;
        if op == NIM_ADD {
            self.in_tray = ok;
            if !ok {
                self.status = "Tray unavailable. Keep this window open for shortcuts.".into();
                self.show()
            }
        }
        if op == NIM_DELETE && !self.icon.is_null() {
            DestroyIcon(self.icon);
            self.icon = null_mut()
        }
    }
    pub unsafe fn register_keys(&mut self) {
        for (i, key) in self.prefs.keys.iter().enumerate() {
            self.hot[i] = key.bind(self.main, i);
        }
    }
    unsafe fn tray_menu(&self) -> HMENU {
        let menu = CreatePopupMenu();
        let header = |title: &str| {
            if GetMenuItemCount(menu) > 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            }
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(title).as_ptr());
        };
        let item = |id, title: &str| {
            AppendMenuW(menu, MF_STRING, id, wide(title).as_ptr());
        };
        header("Capture");
        item(
            1,
            &format!(
                "Select region\t{}",
                self.key_name(if self.hot[2] { 2 } else { 0 })
            ),
        );
        item(2, &format!("Full screen\t{}", self.key_name(1)));
        header("Tools");
        item(3, &format!("Pick color\t{}", self.key_name(3)));
        if self.ocr_job.is_some() {
            item(8, &format!("Cancel OCR   ·   {}", ocr::label(self.meter)));
        } else {
            item(4, &format!("Copy text (OCR)\t{}", self.key_name(4)));
        }
        header("Record");
        for (offset, title) in [(0, "Record region"), (1, "Record full screen")] {
            let sub = CreatePopupMenu();
            for (id, format) in [
                (9, "MP4 video"),
                (11, "Animated GIF"),
                (13, "Animated WebP"),
            ] {
                AppendMenuW(sub, MF_STRING, id + offset, wide(format).as_ptr());
            }
            AppendMenuW(menu, MF_POPUP, sub as usize, wide(title).as_ptr());
        }
        AppendMenuW(
            menu,
            MF_STRING
                | if self.prefs.app_audio {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            15,
            wide("App audio for MP4").as_ptr(),
        );
        header("Snapink");
        item(5, "Open Snapink");
        item(6, "Open capture folder");
        item(7, "Settings");
        if self.updates.available.is_some() {
            item(16, &self.updates.button());
        } else {
            item(16, "Check for updates…");
        }
        item(17, "Quit Snapink");
        menu
    }
    pub unsafe fn menu(&mut self) {
        let menu = self.tray_menu();
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.main);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            self.main,
            null_mut(),
        );
        DestroyMenu(menu);
        PostMessageW(self.main, WM_NULL, 0, 0);
        match cmd {
            1 => self.act(Action::Region),
            2 => self.act(Action::Full),
            3 => self.act(Action::Picker),
            4 => self.act(Action::Ocr),
            8 => self.cancel_ocr(),
            5 => {
                self.settings = false;
                self.show()
            }
            6 => self.act(Action::Folder),
            7 => {
                self.settings = true;
                self.status.clear();
                self.show()
            }
            9..=14 => self.act(Action::Film(
                match cmd {
                    9 | 10 => Mode::Video,
                    11 | 12 => Mode::Gif,
                    _ => Mode::Webp,
                },
                cmd % 2 == 0,
            )),
            15 => self.act(Action::AppAudio),
            16 => {
                if self.updates.available.is_none() {
                    self.settings = true;
                    self.recording = None;
                    self.show();
                }
                self.act(Action::CheckUpdates);
            }
            17 => PostQuitMessage(0),
            _ => (),
        }
    }
    pub unsafe fn return_to_tray(&mut self) {
        self.motion.reset(self.main);
        ReleaseCapture();
        ShowWindow(self.overlay, SW_HIDE);
        self.desktop = None;
        self.targets = Default::default();
        self.shade = None;
        self.adjust = None;
        self.palette = None;
        self.fonts = None;
        self.pending = None;
        self.ocr_select = false;
        self.shot = None;
        self.buttons.clear();
        self.status.clear();
        if self.in_tray {
            ShowWindow(self.main, SW_HIDE);
        } else {
            self.show()
        }
    }
}

#[test]
fn tray_categories() {
    unsafe {
        let a = App::new();
        let menu = a.tray_menu();
        for (index, name) in [(0, "Capture"), (4, "Tools"), (8, "Record"), (13, "Snapink")] {
            let mut title = [0; 64];
            let count = GetMenuStringW(menu, index, title.as_mut_ptr(), 64, MF_BYPOSITION);
            assert_eq!(String::from_utf16_lossy(&title[..count as usize]), name);
        }
        assert_eq!(GetMenuItemID(menu, 6), 4);
        for i in 0..2 {
            let formats = GetSubMenu(menu, i + 9);
            assert_eq!(GetMenuItemCount(formats), 3);
            for j in 0..3 {
                assert_eq!(GetMenuItemID(formats, j), (9 + i + j * 2) as u32);
            }
        }
        DestroyMenu(menu);
    }
}
