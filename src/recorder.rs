use super::*;
use std::{
    fs,
    io::{self, BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU8, Ordering::Relaxed},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

pub const POLL: usize = 71;
const ACTIVE: u8 = 0;
const PAUSED: u8 = 1;
const STOP: u8 = 2;
const ABORT: u8 = 3;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Image,
    Gif,
    Video,
}
impl Mode {
    fn ext(self) -> &'static str {
        if self == Self::Gif {
            "gif"
        } else {
            "mp4"
        }
    }
}
type ResultFile = io::Result<Option<(PathBuf, Vec<u8>)>>;
pub struct Session {
    mode: Mode,
    signal: Arc<AtomicU8>,
    progress: Arc<AtomicU8>,
    result: Receiver<ResultFile>,
    started: Instant,
    paused: Option<Instant>,
    phase: u8,
}
struct Job {
    dir: PathBuf,
    name: String,
    mode: Mode,
    rect: Box4,
    optimize: bool,
    signal: Arc<AtomicU8>,
    progress: Arc<AtomicU8>,
}

fn ffmpeg() -> io::Result<Command> {
    let path = std::env::var_os("PATH")
        .and_then(|p| {
            std::env::split_paths(&p)
                .filter(|d| d.is_absolute())
                .map(|d| d.join("ffmpeg.exe"))
                .find(|f| f.is_file())
        })
        .ok_or_else(|| io::Error::other("FFmpeg is missing from PATH."))?;
    let mut c = Command::new(path);
    c.creation_flags(0x08000000)
        .args(["-nostdin", "-loglevel", "error", "-n"])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    Ok(c)
}
struct Temp {
    dir: PathBuf,
    keep_source: bool,
}
impl Drop for Temp {
    fn drop(&mut self) {
        // The directory was exclusively created for this recording.
        if !self.keep_source {
            let _ = fs::remove_file(self.dir.join("source.mp4"));
        }
        for name in ["result.mp4", "result.gif", "palette.png"] {
            let _ = fs::remove_file(self.dir.join(name));
        }
        let _ = fs::remove_dir(&self.dir);
    }
}
impl Job {
    fn run(&self, mut grab: impl FnMut(&Canvas) -> io::Result<()>) -> ResultFile {
        let (_, _, w, h) = self.rect;
        let fps = if self.mode == Mode::Gif { 12 } else { 24 };
        let mut command = ffmpeg()?;
        fs::create_dir_all(&self.dir)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = self
            .dir
            .join(format!(".snapink-{}-{stamp}", std::process::id()));
        fs::create_dir(&tmp)?;
        let mut tmp = Temp {
            dir: tmp,
            keep_source: false,
        };
        let source = tmp.dir.join("source.mp4");

        let mut child = command
            .args([
                "-f",
                "rawvideo",
                "-pixel_format",
                "bgra",
                "-video_size",
                &format!("{w}x{h}"),
                "-framerate",
                &fps.to_string(),
                "-i",
                "pipe:0",
                "-an",
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                if self.optimize { "13" } else { "18" },
                "-pix_fmt",
                "yuv420p",
                "-threads",
                "6",
            ])
            .arg(&source)
            .stdin(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let frame = Canvas::new(w, h);
        let thumb = Canvas::new(296, 164);
        thumb.panel((0, 0, 296, 164), BG, 0);
        let mut count = 0u64;
        let mut start = Instant::now();
        let period = Duration::from_secs_f64(1. / fps as f64);
        let mut next = start;
        let capture = (|| -> io::Result<()> {
            loop {
                match self.signal.load(Relaxed) {
                    ABORT => break,
                    STOP if count > 0 => break,
                    PAUSED => {
                        let pause = Instant::now();
                        while self.signal.load(Relaxed) == PAUSED {
                            thread::sleep(Duration::from_millis(15))
                        }
                        let elapsed = pause.elapsed();
                        start += elapsed;
                        next += elapsed;
                        continue;
                    }
                    _ => (),
                }
                if let Some(wait) = next.checked_duration_since(Instant::now()) {
                    thread::sleep(wait.min(Duration::from_millis(10)));
                    continue;
                }
                grab(&frame)?;
                if count == 0 {
                    thumb.blit(&frame, fit((0, 0, 296, 164), w, h));
                }
                frame.write_bgra(&mut input)?;
                count += 1;
                next += period;
                if next < Instant::now() {
                    next = Instant::now()
                }
            }
            Ok(())
        })();
        let seconds = start.elapsed().as_secs_f64().max(1. / fps as f64);
        drop(input);
        if capture.is_err() || self.signal.load(Relaxed) == ABORT {
            let _ = child.kill();
        }
        let status = child.wait()?;
        if self.signal.load(Relaxed) == ABORT {
            return Ok(None);
        }
        capture?;
        if !status.success() {
            return Err(io::Error::other(
                "Recording failed. Check FFmpeg and available disk space.",
            ));
        }
        let result = self.encode(
            &tmp.dir,
            &source,
            count,
            seconds * fps as f64 / count as f64,
        );
        match result {
            Ok(Some(path)) => Ok(Some((path, thumb.bgra()))),
            Ok(None) => Ok(None),
            Err(err) => {
                // Keep the complete first pass if conversion or optimization fails.
                if self.signal.load(Relaxed) == ABORT {
                    return Ok(None);
                }
                let name = format!("{} - recovered", self.name);
                let saved = match self.publish(&source, &name, "mp4") {
                    Ok(path) => path,
                    Err(_) => {
                        tmp.keep_source = true;
                        source
                    }
                };
                Err(io::Error::other(format!(
                    "Encoding failed. Original saved in {}. {err}",
                    saved.display()
                )))
            }
        }
    }
    fn publish(&self, source: &std::path::Path, name: &str, ext: &str) -> io::Result<PathBuf> {
        let (path, file) = output::reserve(&self.dir, name, ext)?;
        drop(file);
        if let Err(e) = fs::rename(source, &path) {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        Ok(path)
    }
    fn encode(
        &self,
        tmp: &std::path::Path,
        source: &std::path::Path,
        count: u64,
        ratio: f64,
    ) -> io::Result<Option<PathBuf>> {
        let (_, _, w, h) = self.rect;
        let dest = tmp.join(format!("result.{}", self.mode.ext()));
        self.progress.store(3, Relaxed);

        let prepare = || -> io::Result<Command> {
            let mut cmd = ffmpeg()?;
            cmd.args([
                "-progress",
                "pipe:1",
                "-stats_period",
                "0.15",
                "-itsscale",
                &ratio.to_string(),
                "-i",
            ])
            .arg(source);
            Ok(cmd)
        };
        let mut cmd = prepare()?;
        if self.mode == Mode::Gif {
            let crop = format!("crop={w}:{h}:0:0:exact=1");
            if self.optimize {
                let palette = tmp.join("palette.png");
                let mut pass = prepare()?;
                pass.args([
                    "-vf",
                    &format!("{crop},palettegen=stats_mode=diff"),
                    "-frames:v",
                    "1",
                    "-update",
                    "1",
                ])
                .arg(&palette);
                if !self.finish_pass(pass, count, 3, 23)? {
                    return Ok(None);
                }
                let filter=format!("[0:v]{crop}[v];[v][1:v]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle");
                cmd.arg("-i").arg(&palette).args(["-lavfi", &filter]);
            } else {
                cmd.args(["-vf", &crop]);
            }
            cmd.args(["-loop", "0", "-fps_mode", "vfr"]);
        } else {
            if self.optimize {
                cmd.args([
                    "-c:v",
                    "libx264",
                    "-crf",
                    "21",
                    "-preset",
                    "veryfast",
                    "-threads",
                    "6",
                    "-fps_mode",
                    "vfr",
                ]);
            } else {
                cmd.args(["-c:v", "copy"]);
            }
            cmd.args(["-movflags", "+faststart"]);
        }
        cmd.arg(&dest);
        let low = self.progress.load(Relaxed);
        if !self.finish_pass(cmd, count, low, 99 - low)? {
            return Ok(None);
        }
        if self.signal.load(Relaxed) == ABORT {
            return Ok(None);
        }
        let path = self.publish(&dest, &self.name, self.mode.ext())?;
        self.progress.store(100, Relaxed);
        Ok(Some(path))
    }
    fn finish_pass(&self, mut cmd: Command, count: u64, low: u8, span: u8) -> io::Result<bool> {
        let mut child = cmd.stdout(Stdio::piped()).spawn()?;
        let out = child.stdout.take().unwrap();
        let meter = self.progress.clone();
        let reader = thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(n) = line
                    .strip_prefix("frame=")
                    .and_then(|s| s.trim().parse::<u64>().ok())
                {
                    meter.store(low + (n.min(count) * span as u64 / count) as u8, Relaxed)
                }
            }
        });
        let status = loop {
            if self.signal.load(Relaxed) == ABORT {
                let _ = child.kill();
            }
            if let Some(s) = child.try_wait()? {
                break s;
            }
            thread::sleep(Duration::from_millis(35))
        };
        let _ = reader.join();
        if self.signal.load(Relaxed) == ABORT {
            return Ok(false);
        }
        if !status.success() {
            return Err(io::Error::other("FFmpeg could not finish the recording."));
        }
        self.progress.store(low + span, Relaxed);
        Ok(true)
    }
}
#[cfg(not(test))]
fn desktop_pixels(c: &Canvas, (x, y, _, _): Box4) -> io::Result<()> {
    unsafe {
        let screen = GetDC(null_mut());
        let ok = BitBlt(c.dc, 0, 0, c.w, c.h, screen, x, y, SRCCOPY | CAPTUREBLT);
        ReleaseDC(null_mut(), screen);
        if ok == 0 {
            return Err(io::Error::other("Screen capture failed."));
        }
        let mut cur = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as _,
            ..Default::default()
        };
        if GetCursorInfo(&mut cur) != 0 && cur.flags == CURSOR_SHOWING {
            let mut icon = ICONINFO::default();
            if GetIconInfo(cur.hCursor, &mut icon) != 0 {
                DrawIconEx(
                    c.dc,
                    cur.ptScreenPos.x - x - icon.xHotspot as i32,
                    cur.ptScreenPos.y - y - icon.yHotspot as i32,
                    cur.hCursor,
                    0,
                    0,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                DeleteObject(icon.hbmMask);
                DeleteObject(icon.hbmColor);
            }
        }
        Ok(())
    }
}
impl Session {
    fn new(job: Job) -> Self {
        let (tx, result) = mpsc::channel();
        let state = Self {
            mode: job.mode,
            signal: job.signal.clone(),
            progress: job.progress.clone(),
            started: Instant::now(),
            paused: None,
            phase: ACTIVE,
            result,
        };
        thread::spawn(move || {
            #[cfg(not(test))]
            let result = job.run(|c| desktop_pixels(c, job.rect));
            #[cfg(test)]
            let result = job.run(|c| {
                c.panel((0, 0, c.w, c.h), 0x256fa6, 0);
                Ok(())
            });
            let _ = tx.send(result);
        });
        state
    }
    fn change(&mut self, to: u8) {
        if self.phase == ABORT || (self.phase == STOP && to != ABORT) {
            return;
        }
        if let Some(start) = self.paused.take() {
            self.started += start.elapsed()
        }
        if to == PAUSED {
            self.paused = Some(Instant::now())
        }
        self.phase = to;
        self.signal.store(to, Relaxed);
    }
    pub fn label(&self) -> String {
        let elapsed = self
            .paused
            .unwrap_or_else(Instant::now)
            .duration_since(self.started)
            .as_secs();
        match self.phase {
            STOP => format!(
                "Encoding {}   {}%",
                self.mode.ext().to_uppercase(),
                self.progress.load(Relaxed)
            ),
            ABORT => "Discarding…".into(),
            _ => format!(
                "{}   {:02}:{:02}",
                if self.phase == PAUSED {
                    "Paused".into()
                } else {
                    self.mode.ext().to_uppercase()
                },
                elapsed / 60,
                elapsed % 60
            ),
        }
    }
    pub fn draw(&self, c: &Canvas) {
        c.ui((0, 0, 436, 56), 2, |b| {
            b.panel((0, 0, 436, 56), INK, 0);
            b.panel(
                (16, 22, 12, 12),
                if self.phase == PAUSED {
                    0xffb243
                } else {
                    0xff4566
                },
                6,
            );
            if self.phase >= STOP {
                b.label((40, 0, 284, 56), &self.label(), 16, WHITE, true, true);
                if self.phase == STOP {
                    b.panel((340, 9, 82, 38), 0x303141, 10);
                    b.label((340, 9, 82, 38), "Abort", 15, 0xffacb7, true, true);
                }
                return;
            }
            b.label((38, 0, 126, 56), &self.label(), 15, WHITE, true, false);
            for (i, name) in [
                if self.phase == PAUSED {
                    "Resume"
                } else {
                    "Pause"
                },
                "Stop",
                "Abort",
            ]
            .iter()
            .enumerate()
            {
                let r = (160 + i as i32 * 90, 9, 82, 38);
                b.panel(r, if i == 1 { 0x744bf1 } else { 0x303141 }, 10);
                b.label(
                    r,
                    name,
                    15,
                    if i == 2 { 0xffacb7 } else { WHITE },
                    true,
                    true,
                )
            }
        })
    }
}
impl App {
    pub unsafe fn begin_film(&mut self, rect: Box4, mode: Mode) {
        self.motion.reset(self.main);
        self.desktop = None;
        self.pending = None;
        ShowWindow(self.overlay, SW_HIDE);
        DwmFlush();
        let (x, y, w, h) = rect;
        let name = output::app_name((x + w / 2, y + h / 2), self.overlay);
        let dir = match self.prefs.location() {
            Ok(p) => p.join(output::today()),
            Err(e) => {
                self.status = e.to_string();
                self.show();
                return;
            }
        };
        let mut mon = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromPoint(
                POINT {
                    x: x + w / 2,
                    y: y + h / 2,
                },
                MONITOR_DEFAULTTONEAREST,
            ),
            &mut mon,
        );
        let r = mon.rcWork;
        let left = (x + w / 2 - 218).clamp(r.left, (r.right - 436).max(r.left));
        let top = if y + h + 72 < r.bottom {
            y + h + 8
        } else if y > r.top + 72 {
            y - 64
        } else {
            r.top + 16
        };
        SetWindowRgn(self.controls, CreateRoundRectRgn(0, 0, 437, 57, 26, 26), 0);
        if SetWindowDisplayAffinity(self.controls, WDA_EXCLUDEFROMCAPTURE) == 0 {
            self.status = "Windows could not exclude recording controls.".into();
            self.show();
            return;
        }
        let job = Job {
            dir,
            name,
            mode,
            rect,
            optimize: self.prefs.optimize,
            signal: Arc::new(AtomicU8::new(ACTIVE)),
            progress: Arc::new(AtomicU8::new(0)),
        };
        SetWindowPos(
            self.controls,
            HWND_TOPMOST,
            left,
            top,
            436,
            56,
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        self.session = Some(Session::new(job));
        self.paint(self.controls);
        SetTimer(self.main, POLL, 100, None);
    }
    pub unsafe fn film_input(&mut self, m: &MSG, p: Pt) {
        let Some(s) = &mut self.session else { return };
        if m.hwnd == self.controls {
            if m.message == CLOSE {
                s.change(STOP)
            }
            if m.message == WM_LBUTTONDOWN {
                if inside((160, 9, 82, 38), p) {
                    s.change(if s.phase == PAUSED { ACTIVE } else { PAUSED })
                } else if inside((250, 9, 82, 38), p) {
                    s.change(STOP)
                } else if inside((340, 9, 82, 38), p) {
                    s.change(ABORT)
                } else if p.0 < 156 {
                    ReleaseCapture();
                    SendMessageW(
                        self.controls,
                        WM_NCLBUTTONDOWN,
                        HTCAPTION as _,
                        GetMessagePos() as _,
                    );
                }
                self.paint(self.controls);
            }
            return;
        }
        if m.message == tray::MENU {
            if m.lParam as u32 == WM_RBUTTONUP {
                let menu = CreatePopupMenu();
                if s.phase < STOP {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        1,
                        wide(if s.phase == ACTIVE { "Pause" } else { "Resume" }).as_ptr(),
                    );
                    AppendMenuW(menu, MF_STRING, 2, wide("Stop and save").as_ptr());
                }
                AppendMenuW(menu, MF_STRING, 3, wide("Abort and discard").as_ptr());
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
                    1 => s.change(if s.phase == ACTIVE { PAUSED } else { ACTIVE }),
                    2 => s.change(STOP),
                    3 => s.change(ABORT),
                    _ => (),
                }
                self.paint(self.controls);
            } else if m.lParam as u32 == WM_LBUTTONUP {
                SetForegroundWindow(self.controls);
            }
            return;
        }
        if m.hwnd != self.main || m.message != WM_TIMER || m.wParam != POLL {
            return;
        }
        match s.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                let progress = match s.phase {
                    ACTIVE => 101,
                    PAUSED => 102,
                    _ => s.progress.load(Relaxed),
                };
                self.tray_progress(progress);
                self.paint(self.controls);
            }
            result => {
                KillTimer(self.main, POLL);
                ShowWindow(self.controls, SW_HIDE);
                self.session = None;
                self.tray_progress(255);
                match result {
                    Ok(Ok(Some((path, data)))) => {
                        let mut thumb = Canvas::new(296, 164);
                        thumb.load_bgra(&data);
                        self.last = Some((path, thumb));
                        self.color_notice = None;
                        self.sequence = self.sequence.wrapping_add(1);
                        self.banner = None;
                        self.preview(320, 246, 4800)
                    }
                    Ok(Ok(None)) => self.tray(NIM_MODIFY, "Recording discarded."),
                    e => {
                        self.status = match e {
                            Ok(Err(e)) => e.to_string(),
                            _ => "Recorder stopped unexpectedly.".into(),
                        };
                        self.show()
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "Uses FFmpeg and synthetic moving shapes, no desktop access"]
fn encoder_flow() {
    for (mode, optimize, abort) in [
        (Mode::Video, true, false),
        (Mode::Gif, true, false),
        (Mode::Video, false, false),
        (Mode::Gif, false, false),
        (Mode::Video, true, true),
    ] {
        let job = Job {
            dir: PathBuf::from("target/record-test"),
            name: format!("test-{optimize}"),
            mode,
            rect: (0, 0, 321, 181),
            optimize,
            signal: Arc::new(AtomicU8::new(ACTIVE)),
            progress: Arc::new(AtomicU8::new(0)),
        };
        let mut n = 0;
        let file = job
            .run(|c| {
                c.panel((0, 0, c.w, c.h), BG, 0);
                c.panel((20 + n * 15, 56, 54, 54), 0x8765fe, 27);
                n += 1;
                if n == 4 {
                    let flag = job.signal.clone();
                    flag.store(PAUSED, Relaxed);
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(140));
                        flag.store(ACTIVE, Relaxed);
                    });
                }
                if n == 12 {
                    job.signal.store(if abort { ABORT } else { STOP }, Relaxed)
                }
                Ok(())
            })
            .unwrap();
        if abort {
            assert!(file.is_none());
            continue;
        }
        let path = file.unwrap().0;
        assert!(path.metadata().unwrap().len() > 100);
        assert_eq!(job.progress.load(Relaxed), 100);
        assert!(ffmpeg()
            .unwrap()
            .arg("-i")
            .arg(&path)
            .args(["-f", "null", "-"])
            .status()
            .unwrap()
            .success());
        println!("{}", path.display());
    }
}
