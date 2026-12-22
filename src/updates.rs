use super::*;
use semver::Version;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CHECK: usize = 84;
pub const POLL: usize = 85;
pub const INSTALL: u32 = WM_APP + 11;
pub const SHOW: u32 = WM_APP + 12;
const DAY: u64 = 86400;
const MAX_SIZE: usize = 32 * 1024 * 1024;
const CHECK_FAILED: &str = "Couldn’t check GitHub Releases. Try again later.";
const DOWNLOAD_FAILED: &str = "Download failed. Check your connection and retry.";
const INVALID: &str = "Couldn’t verify the update. No files were changed.";

struct Release {
    version: Version,
    size: usize,
    digest: String,
}

fn latest() -> Result<Release, &'static str> {
    let data = http::get(
        "api.github.com",
        "/repos/crmntt/Snapink/releases/latest",
        1024 * 1024,
        |_| true,
    )
    .ok_or(CHECK_FAILED)?;
    release(&data).ok_or(INVALID)
}

fn release(data: &[u8]) -> Option<Release> {
    let json: serde_json::Value = serde_json::from_slice(data).ok()?;
    if json["draft"] != false || json["prerelease"] != false {
        return None;
    }
    let version = Version::parse(json["tag_name"].as_str()?.strip_prefix('v')?).ok()?;
    let asset = json["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == "Snapink.exe" && a["state"] == "uploaded")?;
    let size = usize::try_from(asset["size"].as_u64()?).ok()?;
    let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || !(1..=MAX_SIZE).contains(&size)
        || digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(Release {
        version,
        size,
        digest: digest.to_ascii_lowercase(),
    })
}

impl Release {
    fn verified(&self, bytes: &[u8]) -> bool {
        bytes.len() == self.size && format!("{:x}", Sha256::digest(bytes)) == self.digest
    }

    fn download(&self, mut progress: impl FnMut(u8) -> bool) -> Result<Vec<u8>, &'static str> {
        // Pin the path to the checked stable tag, even if 'latest' changes mid-download.
        let path = format!(
            "/crmntt/Snapink/releases/download/v{}/Snapink.exe",
            self.version
        );
        let mut last = 0;
        let bytes = http::get("github.com", &path, self.size, |n| {
            let percent = (n * 99 / self.size) as u8;
            if percent == last {
                return true;
            }
            last = percent;
            progress(percent)
        })
        .ok_or(DOWNLOAD_FAILED)?;
        if !self.verified(&bytes) {
            return Err(INVALID);
        }
        Ok(bytes)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn newer(version: &Version) -> bool {
    version
        .cmp_precedence(&Version::parse(env!("CARGO_PKG_VERSION")).unwrap())
        .is_gt()
}
fn due(current: u64, previous: u64) -> bool {
    previous == 0 || current < previous || current - previous >= DAY
}

enum Event {
    Checked(Version),
    Progress(u8),
    Downloaded(Vec<u8>),
    Failed(&'static str),
}

fn fetch(requested: Option<Version>, tx: &mpsc::Sender<Event>) -> Result<Event, &'static str> {
    // Re-fetch metadata on click. The cached version is only a display hint.
    let release = latest()?;
    if requested.as_ref() != Some(&release.version) || !newer(&release.version) {
        return Ok(Event::Checked(release.version));
    }
    release
        .download(|p| tx.send(Event::Progress(p)).is_ok())
        .map(Event::Downloaded)
}

#[derive(Default)]
pub struct Updates {
    pending: Option<Receiver<Event>>,
    manual: bool,
    pub available: Option<Version>,
    pub message: String,
    progress: Option<u8>,
    ready: Option<Vec<u8>>,
    pub banner: Option<windows::UI::Notifications::ToastNotification>,
}
impl Updates {
    pub fn button(&self) -> String {
        if self.ready.is_some() {
            "Waiting…".into()
        } else if let Some(p) = self.progress {
            format!("Updating {p}%")
        } else if self.pending.is_some() {
            "Checking…".into()
        } else if let Some(v) = &self.available {
            format!("Update v{v}")
        } else {
            "Check now".into()
        }
    }
    pub fn installing(&self) -> bool {
        self.progress.is_some()
    }
}

impl App {
    pub fn update_busy(&self) -> bool {
        self.desktop.is_some()
            || self.session.is_some()
            || self.saving.is_some()
            || self.ocr_job.is_some()
            || self.shot.is_some()
            || self.recording.is_some()
    }

    pub unsafe fn start_updates(&mut self) {
        if !self.prefs.updates {
            KillTimer(self.main, CHECK);
            if !self.updates.installing() {
                KillTimer(self.main, POLL);
                self.updates = Updates::default();
            }
            return;
        }
        SetTimer(self.main, CHECK, 3600 * 1000, None);
        if self.updates.pending.is_some() || self.updates.installing() {
            return;
        }
        self.updates.available = settings::read(settings::SETTINGS, "LatestRelease")
            .and_then(|v| Version::parse(&v).ok())
            .filter(newer);
        self.check_update(false);
    }

    pub unsafe fn check_update(&mut self, manual: bool) {
        if self.updates.installing() || self.updates.pending.is_some() {
            return;
        }
        if !manual {
            let previous = settings::read(settings::SETTINGS, "LastUpdateCheck")
                .and_then(|s| s.parse().ok())
                .unwrap_or_default();
            if !self.prefs.updates || !due(now(), previous) || self.update_busy() {
                return;
            }
        }
        let requested = if manual {
            self.updates.available.clone()
        } else {
            None
        };
        self.updates.message.clear();
        if requested.is_some() {
            self.updates.progress = Some(0);
            self.updates.message =
                "Downloading and verifying the update. Snapink will restart when idle.".into();
        }
        let (tx, rx) = mpsc::channel();
        self.updates.pending = Some(rx);
        self.updates.manual = manual;
        SetTimer(self.main, POLL, 100, None);
        InvalidateRect(self.main, null_mut(), 0);
        std::thread::spawn(move || {
            let event = fetch(requested, &tx).unwrap_or_else(Event::Failed);
            let _ = tx.send(event);
        });
    }

    unsafe fn checked(&mut self, v: Version) {
        let notify = newer(&v) && self.updates.available.as_ref() != Some(&v);
        let _ = settings::write(settings::SETTINGS, "LatestRelease", Some(&v.to_string()));
        let _ = settings::write(
            settings::SETTINGS,
            "LastUpdateCheck",
            Some(&now().to_string()),
        );
        self.updates.available = newer(&v).then_some(v.clone());
        self.updates.message.clear();
        if notify && !self.updates.manual && self.prefs.native && !self.update_busy() {
            self.updates.banner = notifications::update(&v, self.main);
        }
        if self.updates.manual && !newer(&v) {
            self.updates.message = "Snapink is up to date.".into();
        }
    }

    pub unsafe fn finish_update(&mut self) {
        let busy = self.update_busy();
        if let Some(rx) = &self.updates.pending {
            let event = loop {
                match rx.try_recv() {
                    Ok(Event::Progress(p)) => self.updates.progress = Some(p),
                    Ok(event) => break Some(event),
                    Err(mpsc::TryRecvError::Empty) => break None,
                    Err(_) => break Some(Event::Failed(DOWNLOAD_FAILED)),
                }
            };
            if let Some(event) = event {
                self.updates.pending = None;
                match event {
                    Event::Checked(v) => self.checked(v),
                    Event::Failed(message) => {
                        if self.updates.manual {
                            self.updates.message = message.into();
                        }
                    }
                    Event::Downloaded(bytes) => {
                        self.updates.ready = Some(bytes);
                        self.updates.progress = Some(100);
                        self.updates.message =
                            "Update ready. Snapink will restart when your current task finishes."
                                .into();
                    }
                    Event::Progress(_) => unreachable!(),
                }
                InvalidateRect(self.main, null_mut(), 0);
            }
        }
        if self.updates.pending.is_some() {
            if let Some(p) = self.updates.progress {
                if !busy && self.meter != p {
                    self.tray_progress(p);
                    InvalidateRect(self.main, null_mut(), 0);
                }
            }
            return;
        }
        if self.updates.installing() && busy {
            return;
        }
        KillTimer(self.main, POLL);
        if self.updates.progress.take().is_some() {
            self.tray_progress(255);
            if let Some(bytes) = self.updates.ready.take() {
                match installer::restart(&bytes, IsWindowVisible(self.main) == 0) {
                    Ok(()) => {
                        PostQuitMessage(0);
                        return;
                    }
                    Err(message) => self.updates.message = message.into(),
                }
            }
            if !self.updates.message.is_empty() {
                self.status.clear();
                self.settings = true;
                self.show();
            }
        }
        InvalidateRect(self.main, null_mut(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_windows_releases_only() {
        let body = serde_json::json!({
            "tag_name":"v0.10.0", "prerelease":false, "draft":false,
            "assets":[{"name":"Snapink.exe","state":"uploaded","size":3,
                "digest":format!("sha256:{:x}",Sha256::digest(b"abc"))}]
        })
        .to_string();
        let r = release(body.as_bytes()).unwrap();
        assert!(r.version > Version::parse("0.9.0").unwrap());
        assert!(!newer(&Version::parse(env!("CARGO_PKG_VERSION")).unwrap()));
        assert!(!newer(&Version::parse("0.1.0").unwrap()));
        assert!(r.verified(b"abc"));
        assert!(!r.verified(b"abcd"));
        assert!(!r.verified(b"ab"));
        assert!(!r.verified(b"ABC"));
        for bad in [
            body.replace("false", "true"),
            body.replace("Snapink.exe", "src.zip"),
            body.replace("uploaded", "pending"),
            body.replace("v0.10.0", "v2.0.0-alpha"),
            body.replace("v0.10.0", "https://example.com"),
            body.replace("sha256:", "md5:"),
            body.replace("digest", "missing"),
            body.replace("\"size\":3", "\"size\":999999999"),
            body.replace("\"size\":3", "\"size\":0"),
            "{}".into(),
        ] {
            assert!(release(bad.as_bytes()).is_none());
        }
        assert!(!due(100000, 99999));
        assert!(due(100000, 100000 - DAY));
        assert!(due(100000, 110000));
    }

    #[test]
    fn update_controls_and_busy_guard() {
        let mut app = App::new();
        assert_eq!(app.updates.button(), "Check now");
        app.updates.available = Some(Version::new(0, 3, 0));
        assert_eq!(app.updates.button(), "Update v0.3.0");
        for settings in [false, true] {
            app.settings = settings;
            app.layout(&Canvas::new(760, 480));
            assert_eq!(
                app.buttons
                    .iter()
                    .filter(|(_, a)| *a == Action::CheckUpdates)
                    .count(),
                1
            );
        }
        assert!(!app.update_busy());
        app.saving = Some(mpsc::channel().1);
        assert!(app.update_busy());
        app.updates.progress = Some(37);
        assert_eq!(app.updates.button(), "Updating 37%");
        app.updates.ready = Some(Vec::new());
        assert_eq!(app.updates.button(), "Waiting…");
        unsafe { app.finish_update() };
        assert!(app.updates.ready.is_some());
    }

    #[test]
    #[ignore = "Downloads and verifies the public GitHub release without running it"]
    fn github_release() {
        let r = latest().unwrap();
        let mut progress = 0;
        let bytes = r
            .download(|p| {
                assert!(p > progress);
                progress = p;
                true
            })
            .unwrap();
        assert_eq!(progress, 99);
        assert!(bytes.starts_with(b"MZ"));
        println!(
            "Verified Windows version {} ({} bytes, SHA-256 {})",
            r.version,
            bytes.len(),
            r.digest
        );
    }
}
