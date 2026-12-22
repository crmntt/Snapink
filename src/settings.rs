use super::*;
use std::{io, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::System::Registry::*;

#[cfg(test)]
pub(super) const SETTINGS: &str = r"Software\Snapink\PreferencesSmoke";
#[cfg(not(test))]
pub(super) const SETTINGS: &str = r"Software\Snapink";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const NAMES: [&str; 5] = [
    "Alternate region",
    "Full screen",
    "Select region",
    "Color picker",
    "Copy text (OCR)",
];
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key(pub u32, pub u16);
const DEFAULT: [Key; NAMES.len()] = [
    Key(MOD_CONTROL | MOD_SHIFT, VK_1),
    Key(MOD_CONTROL | MOD_SHIFT, VK_2),
    Key(0, VK_SNAPSHOT),
    Key(MOD_CONTROL, VK_SNAPSHOT),
    Key(MOD_ALT, VK_SNAPSHOT),
];

pub(super) fn read(key: &str, name: &str) -> Option<String> {
    let mut data = vec![0u16; 32768];
    let mut size = (data.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != 0 {
        return None;
    }
    String::from_utf16(&data[..(size as usize / 2).saturating_sub(1)]).ok()
}
pub fn write(key: &str, name: &str, value: Option<&str>) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    let code = unsafe {
        if let Some(value) = value {
            let data = wide(value);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as _,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr())
        }
    };
    if code == 0 || (value.is_none() && code == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as _))
    }
}
fn start_command() -> io::Result<String> {
    let exe = std::env::current_exe()?;
    let command = format!("\"{}\" --tray", exe.display());
    if command.encode_utf16().count() >= 260 {
        return Err(io::Error::other(
            "Move Snapink to a shorter path to enable startup.",
        ));
    }
    Ok(command)
}
pub fn startup(on: bool) -> io::Result<()> {
    if on {
        write(RUN, "Snapink", Some(&start_command()?))
    } else {
        write(RUN, "Snapink", None)
    }
}
const DRAWING_STYLES: &str = "DrawingStylesV1";
#[cfg(test)]
pub fn clear_test_styles() {
    write(SETTINGS, DRAWING_STYLES, None).unwrap();
}
pub fn save_styles(value: &styles::Styles) -> io::Result<()> {
    write(SETTINGS, DRAWING_STYLES, Some(&value.encode()))
}
pub struct Preferences {
    pub styles: styles::Styles,
    pub updates: bool,
    pub app_audio: bool,
    pub auto_save: bool,
    pub optimize: bool,
    pub keys: [Key; NAMES.len()],
    pub root: Option<PathBuf>,
    pub startup: bool,
    pub native: bool,
    pub reveal_on_click: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            styles: Default::default(),
            updates: true,
            app_audio: false,
            auto_save: false,
            optimize: true,
            keys: DEFAULT,
            root: None,
            startup: false,
            native: true,
            reveal_on_click: false,
        }
    }
}
impl Preferences {
    pub fn load() -> Self {
        let mut prefs = Self {
            styles: read(SETTINGS, DRAWING_STYLES)
                .as_deref()
                .map(styles::Styles::decode)
                .unwrap_or_default(),
            updates: read(SETTINGS, "AutoUpdates").as_deref() != Some("off"),
            app_audio: read(SETTINGS, "AppAudio").as_deref() == Some("on"),
            auto_save: read(SETTINGS, "AutoSaveRegion").as_deref() == Some("on"),
            optimize: read(SETTINGS, "Optimize").as_deref() != Some("off"),
            root: read(SETTINGS, "Folder")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute()),
            native: read(SETTINGS, "Notifications").as_deref() != Some("off"),
            reveal_on_click: read(SETTINGS, "NotificationClick").as_deref() == Some("explorer"),
            startup: read(RUN, "Snapink")
                .is_some_and(|s| start_command().is_ok_and(|cmd| cmd == s)),
            ..Self::default()
        };
        for (i, name) in NAMES.iter().enumerate() {
            if let Some(k) = read(SETTINGS, name).and_then(|v| Key::parse(&v)) {
                prefs.keys[i] = k
            }
        }
        prefs
    }
    pub fn location(&self) -> io::Result<PathBuf> {
        self.root.clone().map_or_else(output::pictures, Ok)
    }
    pub fn folder_label(&self) -> String {
        self.root
            .as_ref()
            .map_or_else(|| "Pictures".into(), |p| p.to_string_lossy().into_owned())
    }
}
impl Key {
    fn parse(s: &str) -> Option<Self> {
        let (m, k) = s.split_once(',')?;
        let key = Key(m.parse().ok()?, k.parse().ok()?);
        key.valid().then_some(key)
    }
    fn valid(self) -> bool {
        let Key(m, k) = self;
        m & !(MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN) == 0
            && (matches!(k, VK_F1..=VK_F24 | VK_SNAPSHOT)
                || (m & (MOD_CONTROL | MOD_ALT | MOD_WIN) != 0
                    && matches!(k,VK_0..=VK_9|VK_A..=VK_Z|VK_NUMPAD0..=VK_NUMPAD9|VK_SPACE|VK_INSERT|VK_HOME|VK_END|VK_PAUSE|VK_SCROLL)))
    }
    pub fn label(self) -> String {
        let mut parts = Vec::new();
        for (mask, word) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
            (MOD_WIN, "Win"),
        ] {
            if self.0 & mask != 0 {
                parts.push(word.to_string())
            }
        }
        parts.push(match self.1 {
            VK_SNAPSHOT => "Print Screen".into(),
            VK_F1..=VK_F24 => format!("F{}", self.1 - VK_F1 + 1),
            VK_NUMPAD0..=VK_NUMPAD9 => format!("Num {}", self.1 - VK_NUMPAD0),
            VK_SPACE => "Space".into(),
            VK_INSERT => "Insert".into(),
            VK_HOME => "Home".into(),
            VK_END => "End".into(),
            VK_PAUSE => "Pause".into(),
            VK_SCROLL => "Scroll Lock".into(),
            _ => char::from_u32(self.1 as _).unwrap_or('?').to_string(),
        });
        parts.join(" + ")
    }
    pub unsafe fn bind(self, hw: HWND, i: usize) -> bool {
        RegisterHotKey(hw, i as i32 + 1, self.0 | MOD_NOREPEAT, self.1 as u32) != 0
    }
}
unsafe fn choose(owner: HWND, initial: &Path) -> windows::core::Result<Option<PathBuf>> {
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            UI::Shell::{
                FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
                FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
            },
        },
    };
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetOptions(
        dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
    )?;
    dialog.SetTitle(w!("Choose a folder for Snapink screenshots"))?;
    let path: Vec<u16> = initial.as_os_str().encode_wide().chain([0]).collect();
    let item: windows::core::Result<IShellItem> =
        SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None);
    if let Ok(item) = item {
        let _ = dialog.SetFolder(&item);
    }
    if let Err(e) = dialog.Show(Some(windows::Win32::Foundation::HWND(owner))) {
        if e.code().0 as u32 == 0x800704c7 {
            return Ok(None);
        }
        return Err(e);
    }
    let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let path = name.to_string();
    CoTaskMemFree(name.0.cast());
    Ok(Some(path?.into()))
}
impl App {
    pub fn key_name(&self, i: usize) -> String {
        if self.hot[i] {
            self.prefs.keys[i].label()
        } else {
            "Shortcut busy".into()
        }
    }
    pub unsafe fn preference(&mut self, a: Action) -> io::Result<()> {
        self.recording = None;
        match a {
            Action::Settings => {
                self.settings = !self.settings;
                self.buttons.clear();
            }
            Action::Record(i) => {
                self.recording = Some(i);
            }
            Action::Startup => {
                startup(!self.prefs.startup)?;
                self.prefs.startup = !self.prefs.startup;
            }
            Action::AutoUpdates => {
                let enabled = !self.prefs.updates;
                write(SETTINGS, "AutoUpdates", (!enabled).then_some("off"))?;
                self.prefs.updates = enabled;
            }
            Action::AppAudio => {
                let enabled = !self.prefs.app_audio;
                write(SETTINGS, "AppAudio", enabled.then_some("on"))?;
                self.prefs.app_audio = enabled;
            }
            Action::AutoSave => {
                let enabled = !self.prefs.auto_save;
                write(SETTINGS, "AutoSaveRegion", enabled.then_some("on"))?;
                self.prefs.auto_save = enabled;
            }
            Action::Optimize => {
                write(
                    SETTINGS,
                    "Optimize",
                    Some(if self.prefs.optimize { "off" } else { "on" }),
                )?;
                self.prefs.optimize = !self.prefs.optimize;
            }
            Action::Notify => {
                let value = if self.prefs.native { "off" } else { "windows" };
                write(SETTINGS, "Notifications", Some(value))?;
                self.prefs.native = !self.prefs.native;
            }
            Action::RevealOnClick => {
                let reveal = !self.prefs.reveal_on_click;
                write(SETTINGS, "NotificationClick", reveal.then_some("explorer"))?;
                self.prefs.reveal_on_click = reveal;
            }
            Action::Browse => {
                let initial = self.prefs.location().unwrap_or_default();
                if let Some(folder) =
                    choose(self.main, &initial).map_err(|e| io::Error::other(e.to_string()))?
                {
                    write(SETTINGS, "Folder", Some(&folder.to_string_lossy()))?;
                    self.prefs.root = Some(folder);
                }
            }
            Action::Pictures => {
                write(SETTINGS, "Folder", None)?;
                self.prefs.root = None;
            }
            _ => (),
        }
        Ok(())
    }
    pub unsafe fn record_key(&mut self, i: usize, msg: u32, k: u16) {
        if msg == WM_HOTKEY {
            if let Some(key) = self.prefs.keys.get(k.wrapping_sub(1) as usize) {
                self.assign(i, *key)
            }
            return;
        }
        if k == VK_ESCAPE {
            self.recording = None;
            self.status.clear();
            return;
        }
        if matches!(k, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN) {
            return;
        }
        let mut mods = 0;
        for (v, m) in [
            (VK_CONTROL, MOD_CONTROL),
            (VK_SHIFT, MOD_SHIFT),
            (VK_MENU, MOD_ALT),
            (VK_LWIN, MOD_WIN),
            (VK_RWIN, MOD_WIN),
        ] {
            if GetKeyState(v as i32) < 0 {
                mods |= m
            }
        }
        self.assign(i, Key(mods, k))
    }
    unsafe fn assign(&mut self, i: usize, key: Key) {
        if !key.valid() {
            self.status =
                "Use Ctrl or Alt with a letter or number, a function key, or Print Screen.".into();
            return;
        }
        if let Some(name) = self
            .prefs
            .keys
            .iter()
            .zip(NAMES)
            .enumerate()
            .find_map(|(j, (other, name))| (i != j && *other == key).then_some(name))
        {
            self.status = format!("Already assigned to {name}. Try another shortcut.");
            return;
        }
        if self.hot[i] && self.prefs.keys[i] == key {
            self.recording = None;
            self.status.clear();
            return;
        }
        // Reserve the new shortcut before releasing the old one.
        let temp = 100 + i as i32;
        if RegisterHotKey(self.main, temp, key.0 | MOD_NOREPEAT, key.1 as _) == 0 {
            self.status = "Windows or another app is using this shortcut. Try another.".into();
            return;
        }
        UnregisterHotKey(self.main, temp);
        if self.hot[i] {
            UnregisterHotKey(self.main, i as i32 + 1);
        }
        let bound = key.bind(self.main, i);
        let result = if bound {
            write(SETTINGS, NAMES[i], Some(&format!("{},{}", key.0, key.1)))
        } else {
            Err(io::Error::other("Shortcut unavailable"))
        };
        if let Err(e) = result {
            if bound {
                UnregisterHotKey(self.main, i as i32 + 1);
            }
            self.hot[i] = self.prefs.keys[i].bind(self.main, i);
            self.status = e.to_string();
            return;
        }
        self.hot[i] = true;
        self.prefs.keys[i] = key;
        self.recording = None;
        self.status.clear();
        if self.in_tray {
            self.tray(NIM_MODIFY, "");
        }
    }
}
#[test]
fn shortcut_formats() {
    for key in DEFAULT {
        assert_eq!(Key::parse(&format!("{},{}", key.0, key.1)), Some(key))
    }
    assert_eq!(Key(0, VK_F10).label(), "F10");
    assert!(!Key(0, VK_A).valid());
    assert!(!Key(MOD_SHIFT, VK_B).valid());
    assert_eq!(DEFAULT[3].label(), "Ctrl + Print Screen");
    assert_eq!(DEFAULT[4].label(), "Alt + Print Screen");
}

#[test]
#[ignore = "Reserves temporary shortcuts and reloads isolated test preferences"]
fn preferences_roundtrip() {
    unsafe {
        let mut app = App::new();
        app.main = window("Snapink preference test", WS_OVERLAPPEDWINDOW, 0);
        app.settings = true;
        app.hot = [false; NAMES.len()];
        app.prefs.keys[0] = Key(MOD_ALT | MOD_CONTROL, VK_F19);
        app.hot[0] = app.prefs.keys[0].bind(app.main, 0);
        assert!(app.hot[0]);
        app.act(Action::Record(0));
        app.assign(0, DEFAULT[3]);
        assert_eq!(app.recording, Some(0));
        assert!(app.hot[0]);
        let blocked = Key(MOD_CONTROL | MOD_ALT, VK_F20);
        assert!(blocked.bind(app.main, 6));
        app.assign(0, blocked);
        assert_eq!(app.recording, Some(0));
        assert!(app.hot[0]);
        app.assign(0, Key(MOD_ALT | MOD_CONTROL, VK_F21));
        assert!(app.recording.is_none());
        let place = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("Snaps & pictures");
        write(SETTINGS, "Folder", place.to_str()).unwrap();
        write(SETTINGS, "AppAudio", None).unwrap();
        assert!(!Preferences::load().app_audio);
        app.act(Action::AppAudio);
        assert!(Preferences::load().app_audio);
        app.act(Action::AppAudio);
        assert!(!Preferences::load().app_audio);
        write(SETTINGS, "AutoSaveRegion", None).unwrap();
        assert!(!Preferences::load().auto_save);
        app.act(Action::AutoSave);
        assert!(Preferences::load().auto_save);
        app.act(Action::AutoSave);
        assert!(!Preferences::load().auto_save);
        app.preference(Action::AutoUpdates).unwrap();
        assert!(!Preferences::load().updates);
        app.preference(Action::AutoUpdates).unwrap();
        assert!(Preferences::load().updates);
        write(SETTINGS, "NotificationClick", None).unwrap();
        assert!(!Preferences::load().reveal_on_click);
        app.act(Action::RevealOnClick);
        assert!(Preferences::load().reveal_on_click);
        app.act(Action::Notify);
        assert!(Preferences::load().reveal_on_click);
        app.act(Action::RevealOnClick);
        assert!(!Preferences::load().reveal_on_click);
        app.act(Action::Optimize);
        assert!(!Preferences::load().optimize);
        app.act(Action::Optimize);
        assert!(Preferences::load().optimize);
        write(SETTINGS, "Optimize", None).unwrap();
        let loaded = Preferences::load();
        assert_eq!(loaded.keys[0], Key(MOD_ALT | MOD_CONTROL, VK_F21));
        assert_eq!(loaded.location().unwrap(), place);
        assert!(!loaded.native);
        app.act(Action::Pictures);
        assert!(Preferences::load().root.is_none());
        write(SETTINGS, NAMES[0], None).unwrap();
        write(SETTINGS, "Notifications", None).unwrap();
        UnregisterHotKey(app.main, 1);
        UnregisterHotKey(app.main, 7);
        DestroyWindow(app.main);
    }
}
