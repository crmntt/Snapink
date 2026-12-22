use super::*;
use std::path::Path;
use windows::{
    core::{IInspectable, Interface, Result, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{
        NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
    },
};
pub const ID: &str = "Snapink.Desktop";
pub const OPEN: u32 = WM_APP + 7;

pub unsafe fn reveal(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut item = null_mut();
    if SHParseDisplayName(name.as_ptr(), null_mut(), &mut item, 0, null_mut()) < 0 || item.is_null()
    {
        return false;
    }
    // With a single absolute item ID, the shell opens its parent and selects it.
    let result = SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0);
    CoTaskMemFree(item.cast());
    result >= 0
}

pub fn initialize() {
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(wide(ID).as_ptr());
    }
}
pub fn saved_title(copied: Option<bool>) -> &'static str {
    match copied {
        Some(true) => "Copied and saved",
        Some(false) => "Saved · Clipboard unavailable",
        None => "Screenshot saved",
    }
}
fn image_uri(path: &Path) -> Option<String> {
    let mut uri = String::from("file:///");
    let file = path.to_str()?.replace('\\', "/");
    if !file.as_bytes().get(1).is_some_and(|&b| b == b':') {
        return None;
    }
    for b in file.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~:/".contains(&b) {
            uri.push(b as char)
        } else {
            uri.push_str(&format!("%{b:02X}"))
        }
    }
    Some(uri)
}
fn xml(path: &Path, title: &str, image: Option<&Path>) -> Option<String> {
    let hero = image
        .and_then(image_uri)
        .map(|uri| format!(r#"<image placement="hero" src="{uri}" alt="Capture"/>"#))
        .unwrap_or_default();
    let name = path
        .file_name()?
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Some(format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{title}</text><text>{name}</text>{hero}</binding></visual><audio silent="true"/></toast>"#
    ))
}
fn send(body: &str, tag: &str, hw: usize, sequence: usize) -> Result<Option<ToastNotification>> {
    if settings::write(
        r"Software\Classes\AppUserModelId\Snapink.Desktop",
        "DisplayName",
        Some("Snapink"),
    )
    .is_err()
    {
        return Ok(None);
    }
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(ID))?;
    // Windows may return ERROR_NOT_FOUND until the first notification is delivered.
    if notifier
        .Setting()
        .is_ok_and(|s| s != NotificationSetting::Enabled)
    {
        return Ok(None);
    }
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(body))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(tag))?;
    let update = tag == "updates";
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            if hw != 0 {
                let action = if !update {
                    OPEN
                } else if args
                    .as_ref()
                    .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                    .and_then(|a| a.Arguments().ok())
                    .is_some_and(|a| a == "update")
                {
                    updates::INSTALL
                } else {
                    updates::SHOW
                };
                unsafe {
                    PostMessageW(hw as HWND, action, sequence, 0);
                }
            }
            Ok(())
        },
    ))?;
    notifier.Show(&toast)?;
    Ok(Some(toast))
}
pub fn update(v: &semver::Version, main: HWND) -> Option<ToastNotification> {
    send(
        &format!(
            r#"<toast><visual><binding template="ToastGeneric"><text>Snapink v{v} available</text><text>Choose Update to download and restart Snapink.</text></binding></visual><actions><action content="Update" arguments="update"/></actions><audio silent="true"/></toast>"#
        ),
        "updates",
        main as usize,
        0,
    ).ok().flatten()
}
pub fn ocr(message: &str) {
    // Only status messages, never recognized text, enter notification history.
    let _ = send(
        &format!(
            r#"<toast><visual><binding template="ToastGeneric"><text>Snapink OCR</text><text>{message}</text></binding></visual><audio silent="true"/></toast>"#
        ),
        "ocr",
        0,
        0,
    );
}
pub fn color(col: u32) {
    let _ = send(
        &format!(
            r#"<toast><visual><binding template="ToastGeneric"><text>Color copied</text><text>#{col:06X}</text></binding></visual><audio silent="true"/></toast>"#
        ),
        "color",
        0,
        0,
    );
}

// MP4 and animated images aren't reliable toast hero sources. Keep one
// small PNG for the latest recording, with a text-only toast on failure.
fn poster(thumb: &Canvas) -> Option<PathBuf> {
    #[cfg(test)]
    let dir = std::env::current_dir().ok()?.join("target");
    #[cfg(not(test))]
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Snapink");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("recording-preview.png");
    let mut png = png::Encoder::new(
        std::fs::File::create(&path).ok()?,
        thumb.w as _,
        thumb.h as _,
    );
    png.set_color(png::ColorType::Rgb);
    png.set_compression(png::Compression::Fast);
    let mut out = png.write_header().ok()?;
    out.write_image_data(&thumb.rgb()).ok()?;
    out.finish().ok()?;
    Some(path)
}
impl App {
    pub fn notify_saved(&mut self, path: PathBuf, thumb: Canvas, recording: bool) {
        self.sequence = self.sequence.wrapping_add(1);
        self.banner = None;
        if self.prefs.native {
            let title = if recording {
                "Recording saved"
            } else {
                saved_title(self.copied)
            };
            let image = if recording {
                poster(&thumb)
            } else {
                Some(path.clone())
            };
            self.banner = xml(&path, title, image.as_deref()).and_then(|body| {
                send(&body, "latest", self.main as usize, self.sequence)
                    .ok()
                    .flatten()
            });
        }
        self.last = Some((path, thumb));
    }
}

#[test]
fn uri_and_xml() {
    let path = Path::new(r"C:\My #1\A & B (2).png");
    let data = xml(path, saved_title(Some(true)), Some(path)).unwrap();
    let video = xml(Path::new("clip.mp4"), "Recording saved", Some(path)).unwrap();
    assert!(
        video.contains("Recording saved") && video.contains("clip.mp4") && video.contains(".png")
    );
    assert!(!xml(path, "Recording saved", None)
        .unwrap()
        .contains("<image"));
    assert!(data.contains("Copied and saved"));
    assert!(data.contains("file:///C:/My%20%231/A%20%26%20B%20%282%29.png"));
    assert!(data.contains("A &amp; B (2).png"));
}
#[test]
#[ignore = "Opens Explorer with a generated capture selected"]
fn reveal_capture() {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join("Snapink Explorer test");
    let file = output::save(&dir, "Café & notes #1", false, 2, 2, &[128; 12]).unwrap();
    unsafe {
        assert!(CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as _) >= 0);
        let mut app = App::new();
        app.prefs.reveal_on_click = true;
        app.last = Some((file.clone(), Canvas::new(2, 2)));
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from(
            xml(&file, "Screenshot saved", None).unwrap(),
        ))
        .unwrap();
        app.banner = Some(ToastNotification::CreateToastNotification(&doc).unwrap());
        app.input(&MSG {
            message: OPEN,
            wParam: app.sequence,
            ..Default::default()
        });
        assert!(app.status.is_empty());
        println!("Selected {}", file.display());
        drop(app);
        drop(doc);
        CoUninitialize();
    }
}

#[test]
#[ignore = "Displays one native banner using a generated test image"]
fn windows_banner() {
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            null_mut(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as _,
        );
    }
    initialize();
    let image = Canvas::new(728, 360);
    image.panel((0, 0, 728, 360), BG, 0);
    image.panel((42, 42, 644, 276), 0x6744e9, 36);
    image.label(
        (0, 0, 728, 360),
        "Snapink   /   Preview",
        52,
        WHITE,
        true,
        true,
    );
    let mut app = App::new();
    let filename = format!("Test-{}.webp", std::process::id());
    app.notify_saved(PathBuf::from(&filename), image, true);
    assert!(app.banner.is_some(), "Windows notifications disabled");
    let history = ToastNotificationManager::History().unwrap();
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let items = history.GetHistoryWithId(&HSTRING::from(ID)).unwrap();
        for item in items {
            let contents = item.Content().unwrap().GetXml().unwrap().to_string();
            if contents.contains(&filename)
                && contents.contains("recording-preview.png")
                && contents.contains("hero")
                && contents.contains("Recording saved")
            {
                println!("Windows Notification Center accepted the recording banner and preview.");
                return;
            }
        }
    }
    panic!("No image notification found")
}
