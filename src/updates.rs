use super::*;
use semver::Version;
use std::time::{SystemTime, UNIX_EPOCH};

pub const RELEASES: &str = "https://github.com/crmntt/Snapink/releases/latest";
pub const CHECK: usize = 84;
pub const READY: u32 = WM_APP + 11;
const DAY: u64 = 86400;

fn latest() -> Option<Version> {
    release(&http::get(
        "api.github.com",
        "/repos/crmntt/Snapink/releases/latest",
        1024 * 1024,
        |_| true,
    )?)
}

fn release(data: &[u8]) -> Option<Version> {
    let json: serde_json::Value = serde_json::from_slice(data).ok()?;
    if json["draft"] != false
        || json["prerelease"] != false
        || !json["assets"]
            .as_array()?
            .iter()
            .any(|a| a["name"] == "Snapink.exe" && a["state"] == "uploaded")
    {
        return None;
    }
    let tag = json["tag_name"].as_str()?;
    let v = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    (v.pre.is_empty() && v.build.is_empty()).then_some(v)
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

#[derive(Default)]
pub struct Updates {
    pending: Option<Receiver<Option<Version>>>,
    manual: bool,
    pub available: Option<Version>,
    pub message: String,
}
impl Updates {
    pub fn button(&self) -> String {
        if let Some(v) = &self.available {
            format!("View v{v}")
        } else if self.pending.is_some() {
            "Checking…".into()
        } else {
            "Check now".into()
        }
    }
}
impl App {
    pub unsafe fn start_updates(&mut self) {
        if !self.prefs.updates {
            KillTimer(self.main, CHECK);
            self.updates = Updates::default();
            return;
        }
        SetTimer(self.main, CHECK, 3600 * 1000, None);
        self.updates.available = settings::read(settings::SETTINGS, "LatestRelease")
            .and_then(|v| Version::parse(&v).ok())
            .filter(newer);
        self.check_update(false);
    }

    pub unsafe fn check_update(&mut self, manual: bool) {
        if manual && self.updates.available.is_some() {
            self.open(std::path::Path::new(RELEASES));
            return;
        }
        if self.updates.pending.is_some() {
            self.updates.manual |= manual;
            return;
        }
        if !manual {
            let previous = settings::read(settings::SETTINGS, "LastUpdateCheck")
                .and_then(|s| s.parse().ok())
                .unwrap_or_default();
            if !self.prefs.updates || !due(now(), previous) {
                return;
            }
            if self.desktop.is_some() || self.session.is_some() {
                return;
            }
        }
        let (tx, rx) = mpsc::channel();
        self.updates.pending = Some(rx);
        self.updates.manual = manual;
        self.updates.message.clear();
        let hw = self.main as usize;
        std::thread::spawn(move || {
            if tx.send(latest()).is_ok() {
                PostMessageW(hw as HWND, READY, 0, 0);
            }
        });
    }

    pub unsafe fn finish_update(&mut self) {
        let Some(rx) = self.updates.pending.as_ref() else {
            return;
        };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => None,
            Ok(v) => v,
        };
        self.updates.pending = None;
        if let Some(v) = result {
            let notify = newer(&v) && self.updates.available.as_ref() != Some(&v);
            let _ = settings::write(settings::SETTINGS, "LatestRelease", Some(&v.to_string()));
            let _ = settings::write(
                settings::SETTINGS,
                "LastUpdateCheck",
                Some(&now().to_string()),
            );
            self.updates.available = newer(&v).then_some(v.clone());
            if notify
                && !self.updates.manual
                && self.prefs.native
                && self.desktop.is_none()
                && self.session.is_none()
            {
                notifications::update(&v);
            }
            if self.updates.manual && !newer(&v) {
                self.updates.message = "Snapink is up to date.".into();
            }
        } else if self.updates.manual {
            self.updates.message = "Couldn’t check GitHub Releases. Try again later.".into();
        }
        InvalidateRect(self.main, null_mut(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_windows_releases_only() {
        let body = r#"{"tag_name":"v0.10.0","prerelease":false,"draft":false,"assets":[{"name":"Snapink.exe","state":"uploaded"}]}"#;
        let v = release(body.as_bytes()).unwrap();
        assert!(v > Version::parse("0.9.0").unwrap());
        assert!(!newer(&Version::parse(env!("CARGO_PKG_VERSION")).unwrap()));
        for bad in [
            body.replace("false", "true"),
            body.replace("Snapink.exe", "src.zip"),
            body.replace("v0.10.0", "v2.0.0-alpha"),
            body.replace("v0.10.0", "https://example.com"),
            "{}".into(),
        ] {
            assert!(release(bad.as_bytes()).is_none());
        }
        assert!(!due(100000, 99999));
        assert!(due(100000, 100000 - DAY));
        assert!(due(100000, 110000));
    }
    #[test]
    #[ignore = "Queries the public Snapink GitHub release API"]
    fn github_release() {
        println!(
            "Latest published Windows version: {}",
            latest().expect("No valid Windows release")
        );
    }
}
