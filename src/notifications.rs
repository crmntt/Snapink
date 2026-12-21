use super::*;
use std::path::Path;
use windows::{
    core::{IInspectable, Result, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{
        NotificationSetting, ToastFailedEventArgs, ToastNotification, ToastNotificationManager,
    },
};
const ID: &str = "Snapink.Desktop";
pub const OPEN: u32 = WM_APP + 7;
pub const FAILED: u32 = WM_APP + 8;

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
fn xml(path: &Path, copied: Option<bool>) -> Option<String> {
    let title = saved_title(copied);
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
    let name = path
        .file_name()?
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Some(format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{title}</text><text>{name}</text><image placement="hero" src="{uri}" alt="Screenshot"/></binding></visual><audio silent="true"/></toast>"#
    ))
}
fn send(body: &str, hw: usize, sequence: usize) -> Result<Option<ToastNotification>> {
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
    toast.SetTag(&HSTRING::from("latest"))?;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, _| {
            if hw != 0 {
                unsafe {
                    PostMessageW(hw as HWND, OPEN, sequence, 0);
                }
            }
            Ok(())
        },
    ))?;
    toast.Failed(
        &TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, _| {
            if hw != 0 {
                unsafe {
                    PostMessageW(hw as HWND, FAILED, sequence, 0);
                }
            }
            Ok(())
        }),
    )?;
    notifier.Show(&toast)?;
    Ok(Some(toast))
}
pub fn show(
    path: &Path,
    hw: HWND,
    sequence: usize,
    copied: Option<bool>,
) -> Option<ToastNotification> {
    let body = xml(path, copied)?;
    settings::write(
        r"Software\Classes\AppUserModelId\Snapink.Desktop",
        "DisplayName",
        Some("Snapink"),
    )
    .ok()?;
    send(&body, hw as usize, sequence).ok().flatten()
}

#[test]
fn uri_and_xml() {
    let data = xml(Path::new(r"C:\My #1\A & B (2).png"), Some(true)).unwrap();
    assert!(data.contains("Copied and saved"));
    assert!(data.contains("file:///C:/My%20%231/A%20%26%20B%20%282%29.png"));
    assert!(data.contains("A &amp; B (2).png"));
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
    let path = output::save(
        &std::env::current_dir().unwrap().join("target"),
        "Snapink preview",
        false,
        728,
        360,
        &image.rgb(),
    )
    .unwrap();
    settings::write(
        r"Software\Classes\AppUserModelId\Snapink.Desktop",
        "DisplayName",
        Some("Snapink"),
    )
    .unwrap();
    let _toast = send(&xml(&path, None).unwrap(), 0, 0)
        .unwrap()
        .expect("Windows notifications disabled");
    let history = ToastNotificationManager::History().unwrap();
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let items = history.GetHistoryWithId(&HSTRING::from(ID)).unwrap();
        for item in items {
            let contents = item.Content().unwrap().GetXml().unwrap().to_string();
            if contents.contains("Snapink%20preview") && contents.contains("hero") {
                println!("Windows Notification Center accepted the screenshot image URI.");
                return;
            }
        }
    }
    panic!("No image notification found")
}
