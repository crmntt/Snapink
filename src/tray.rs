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
        let temp = if level == 255 { self.icon } else { icon(level) };
        let tip = if let Some(s) = &self.session {
            match level {
                101 => "Recording   ·   Right-click for controls".into(),
                102 => "Paused   ·   Right-click for controls".into(),
                _ => s.label(),
            }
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
            "Snapink  •  Region: {}  •  Color: {}",
            self.key_name(if self.hot[2] { 2 } else { 0 }),
            self.key_name(3)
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
    pub unsafe fn menu(&mut self) {
        let menu = CreatePopupMenu();
        let region = format!(
            "Select region\t{}",
            self.key_name(if self.hot[2] { 2 } else { 0 })
        );
        let picker = format!("Pick color\t{}", self.key_name(3));
        let full = format!("Full screen\t{}", self.key_name(1));
        for (id, item) in [
            region.as_str(),
            full.as_str(),
            picker.as_str(),
            "",
            "Open Snapink",
            "Open capture folder",
            "Settings",
            "",
            "Record region as MP4",
            "Record full screen as MP4",
            "Record region as GIF",
            "Record full screen as GIF",
            "",
            "Quit Snapink",
        ]
        .iter()
        .enumerate()
        {
            AppendMenuW(
                menu,
                if item.is_empty() {
                    MF_SEPARATOR
                } else {
                    MF_STRING
                },
                id + 1,
                wide(item).as_ptr(),
            );
        }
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
            9..=12 => self.act(Action::Film(
                if cmd < 11 { Mode::Video } else { Mode::Gif },
                cmd % 2 == 0,
            )),
            14 => PostQuitMessage(0),
            _ => (),
        }
    }
    pub unsafe fn return_to_tray(&mut self) {
        self.motion.reset(self.main);
        ReleaseCapture();
        ShowWindow(self.overlay, SW_HIDE);
        self.desktop = None;
        self.shade = None;
        self.adjust = None;
        self.palette = None;
        self.fonts = None;
        self.pending = None;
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
