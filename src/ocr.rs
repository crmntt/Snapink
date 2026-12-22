use super::*;
use std::path::Path;
use windows::{
    core::{Interface, Result as WinResult, HSTRING},
    AI::MachineLearning::*,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

struct Model {
    input: HSTRING,
    output: HSTRING,
    session: LearningModelSession,
}
impl Model {
    fn open(path: &Path) -> WinResult<Self> {
        let model = LearningModel::LoadFromFilePath(&HSTRING::from(path.as_os_str()))?;
        Ok(Self {
            input: model.InputFeatures()?.GetAt(0)?.Name()?,
            output: model.OutputFeatures()?.GetAt(0)?.Name()?,
            session: LearningModelSession::CreateFromModel(&model)?,
        })
    }
    fn run(&self, w: u32, h: u32, data: &[f32]) -> WinResult<(Vec<i64>, Vec<f32>)> {
        let binding = LearningModelBinding::CreateFromSession(&self.session)?;
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&[1, 3, h as _, w as _], data)?;
        binding.Bind(&self.input, &tensor)?;
        let result = self.session.Evaluate(&binding, &HSTRING::new())?;
        let out = result
            .Outputs()?
            .Lookup(&self.output)?
            .cast::<TensorFloat>()?;
        let values = out.GetAsVectorView()?;
        let mut vec = vec![0.; values.Size()? as usize];
        values.GetMany(0, &mut vec)?;
        Ok((out.Shape()?.into_iter().collect(), vec))
    }
}

use image::{
    imageops::{self, FilterType},
    RgbImage,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
};

type Result<T> = std::result::Result<T, &'static str>;
const DET: &str = "/PaddlePaddle/PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d/inference.onnx";
const REC: &str = "/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.onnx";
const DICT: &str = "/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.yml";
const FILES: [(&str, &str, usize, &str); 3] = [
    (
        "det.onnx",
        DET,
        4826518,
        "A431985659DC921974177A95ADCFBB90FD9E51989A5E04D70D0B75F597B6E61D",
    ),
    (
        "rec.onnx",
        REC,
        8042023,
        "7888113072263CB471B93F66DD5E2AD70548DC526FA1ACE760D0D973DD121498",
    ),
    (
        "rec.yml",
        DICT,
        6817,
        "0BBE984570F597AF3638E50BDF2E8276F3AB26A61966096538B3B0D1849F5C84",
    ),
];
const STORAGE: &str = "Could not save OCR models. Check local disk space.";
const ENGINE: &str = "Windows could not run PaddleOCR. Check Windows updates.";
const INVALID: &str = "Unexpected OCR model output.";
const EMPTY: &str = "No text found. Try selecting a smaller area.";

fn valid(data: &[u8], len: usize, digest: &str) -> bool {
    data.len() == len && format!("{:X}", Sha256::digest(data)) == digest
}

// 255 is terminal. A canceled worker can never overwrite the cancel flag.
fn advance(progress: &AtomicU8, n: u8) -> Result<()> {
    if progress.fetch_max(n, Ordering::Relaxed) == 255 {
        Err("OCR canceled")
    } else {
        Ok(())
    }
}
fn prepare(dir: &Path, progress: &AtomicU8) -> Result<()> {
    advance(progress, 0)?;
    fs::create_dir_all(dir).map_err(|_| STORAGE)?;
    let missing: Vec<_> = FILES
        .into_iter()
        .filter(|&(name, _, len, hash)| {
            let path = dir.join(name);
            !fs::metadata(&path).is_ok_and(|m| m.len() == len as u64)
                || !fs::read(path).is_ok_and(|bytes| valid(&bytes, len, hash))
        })
        .collect();
    let total: usize = missing.iter().map(|file| file.2).sum();
    let mut done = 0;
    for (name, url, len, hash) in missing {
        advance(progress, 1)?;
        let bytes = http::get("huggingface.co", url, len, |n| {
            advance(progress, (1 + (done + n) * 78 / total) as u8).is_ok()
        })
        .ok_or("OCR download failed. Check your connection and retry.")?;
        if !valid(&bytes, len, hash) {
            return Err("OCR model verification failed. Please retry.");
        }
        // Never expose a partial file to an inference session.
        let tmp = dir.join(format!("{name}.part"));
        fs::write(&tmp, &bytes)
            .and_then(|_| fs::rename(&tmp, dir.join(name)))
            .map_err(|_| STORAGE)?;
        done += len;
    }
    advance(progress, 80)
}

// The pinned Paddle dictionary contains single Unicode characters, with
// YAML quoting on digits and punctuation. CTC reserves zero for blanks.
fn alphabet(config: &str) -> Result<Vec<char>> {
    let (_, dict) = config.split_once("  character_dict:\n").ok_or(INVALID)?;
    let mut chars = vec!['\0'];
    for line in dict.lines() {
        let s = line.strip_prefix("  - ").ok_or(INVALID)?;
        let ch = match s {
            "''''" => '\'',
            _ => s.trim_matches('\'').chars().next().ok_or(INVALID)?,
        };
        chars.push(ch);
    }
    chars.push(' ');
    if chars.len() != 838 {
        return Err(INVALID);
    }
    Ok(chars)
}

fn pixels(img: &RgbImage, width: u32, detect: bool) -> Vec<f32> {
    let len = (width * img.height()) as usize;
    let mut data = vec![0.; len * 3];
    for (x, y, p) in img.enumerate_pixels() {
        for i in 0..3 {
            let value = p[2 - i] as f32 / 255.;
            data[i * len + (y * width + x) as usize] = if detect {
                (value - [0.485, 0.456, 0.406][i]) / [0.229, 0.224, 0.225][i]
            } else {
                value * 2. - 1.
            };
        }
    }
    data
}

#[derive(Debug, Clone, Copy)]
struct Region {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}
impl Region {
    fn center(self) -> u32 {
        self.y + self.h / 2
    }
    fn same_row(self, other: Self) -> bool {
        self.center().abs_diff(other.center()) * 2 < self.h.min(other.h)
    }
}

// DB probability map to horizontal text runs. Screenshots usually have
// upright text, so grow each connected component into a padded line box.
fn regions(mut scores: Vec<f32>, w: u32, h: u32, img: &RgbImage) -> Result<Vec<Region>> {
    if scores.len() != (w * h) as usize {
        return Err(INVALID);
    }
    let mut todo = Vec::new();
    let mut found = Vec::new();
    for start in 0..scores.len() {
        if scores[start] < 0.3 {
            continue;
        }
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        let mut sum = 0.;
        let mut count = 0;
        todo.push(start as u32);
        while let Some(p) = todo.pop() {
            let score = std::mem::take(&mut scores[p as usize]);
            if score < 0.3 {
                continue;
            }
            let (x, y) = (p % w, p / w);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
            sum += score;
            count += 1;
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let n = ny * w + nx;
                    if scores[n as usize] >= 0.3 {
                        todo.push(n)
                    }
                }
            }
        }
        let (bw, bh) = (right - left, bottom - top);
        if bw < 3 || bh < 3 || sum < 0.55 * count as f32 {
            continue;
        }
        let pad = (3 * bw * bh / (4 * (bw + bh))).max(2);
        let x = left.saturating_sub(pad) * img.width() / w;
        let y = top.saturating_sub(pad) * img.height() / h;
        let end_x = ((right + pad).min(w) * img.width()).div_ceil(w);
        let end_y = ((bottom + pad).min(h) * img.height()).div_ceil(h);
        found.push(Region {
            x,
            y,
            w: end_x - x,
            h: end_y - y,
        });
        if found.len() > 1000 {
            return Err("Too much text. Select a smaller region.");
        }
    }
    found.sort_by_key(|r| r.center());
    let mut rest = found.as_mut_slice();
    while let Some(&first) = rest.first() {
        let len = rest.iter().take_while(|r| first.same_row(**r)).count();
        rest[..len].sort_by_key(|r| r.x);
        rest = &mut rest[len..];
    }
    Ok(found)
}
fn decode(values: &[f32], alphabet: &[char]) -> Result<String> {
    if !values.len().is_multiple_of(alphabet.len()) {
        return Err(INVALID);
    }
    let mut text = String::new();
    let (mut prev, mut confidence, mut n) = (0, 0., 0);
    for step in values.chunks_exact(alphabet.len()) {
        let (i, &score) = step
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .ok_or(INVALID)?;
        if i != 0 && i != prev {
            text.push(alphabet[i]);
            confidence += score;
            n += 1;
        }
        prev = i;
    }
    Ok(if confidence < 0.5 * n as f32 {
        String::new()
    } else {
        text.trim().to_owned()
    })
}
fn recognize(dir: &Path, img: &RgbImage, progress: &AtomicU8) -> Result<String> {
    let alphabet = alphabet(&fs::read_to_string(dir.join("rec.yml")).map_err(|_| STORAGE)?)?;
    let scale = (1920. / img.width().max(img.height()) as f32).min(2.);
    let align = |n: u32| ((n as f32 * scale / 32.).round() as u32).max(1) * 32;
    let (w, h) = (align(img.width()), align(img.height()));
    let detector = Model::open(&dir.join("det.onnx")).map_err(|_| ENGINE)?;
    let scaled = imageops::resize(img, w, h, FilterType::Triangle);
    let (_, scores) = detector
        .run(w, h, &pixels(&scaled, w, true))
        .map_err(|_| ENGINE)?;
    let mut boxes = regions(scores, w, h, img)?;
    drop(detector);
    advance(progress, 90)?;
    if boxes.is_empty()
        && img.height() <= 100
        && img.width() > img.height()
        && img.pixels().any(|p| p != img.get_pixel(0, 0))
    {
        boxes.push(Region {
            x: 0,
            y: 0,
            w: img.width(),
            h: img.height(),
        });
    }
    if boxes.is_empty() {
        return Err(EMPTY);
    }
    let reader = Model::open(&dir.join("rec.onnx")).map_err(|_| ENGINE)?;
    let mut text = String::new();
    let mut last: Option<Region> = None;
    for (i, &r) in boxes.iter().enumerate() {
        let crop = imageops::crop_imm(img, r.x, r.y, r.w, r.h).to_image();
        let width = (48 * r.w).div_ceil(r.h).clamp(1, 3200);
        let resized = imageops::resize(&crop, width, 48, FilterType::Triangle);
        let padded = width.max(320).next_multiple_of(8);
        let (shape, output) = reader
            .run(padded, 48, &pixels(&resized, padded, false))
            .map_err(|_| ENGINE)?;
        if shape.last() != Some(&(alphabet.len() as i64)) {
            return Err(INVALID);
        }
        let line = decode(&output, &alphabet)?;
        if !line.is_empty() {
            if let Some(prev) = last {
                text.push_str(if prev.same_row(r) { " " } else { "\r\n" });
            }
            text.push_str(&line);
            last = Some(r);
        }
        advance(progress, (90 + 9 * (i + 1) / boxes.len()) as u8)?;
    }
    if text.is_empty() {
        Err(EMPTY)
    } else {
        Ok(text)
    }
}
// Keep one COM apartment alive across requests. WinML sessions and all
// captured pixels are released after each job, including error paths.
struct Request {
    dir: PathBuf,
    image: RgbImage,
    progress: Arc<AtomicU8>,
    reply: mpsc::Sender<Result<String>>,
}
#[derive(Default)]
pub struct Worker(Option<mpsc::Sender<Request>>);
impl Worker {
    fn submit(&mut self, dir: PathBuf, image: RgbImage) -> Job {
        let worker = self.0.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Request>();
            std::thread::spawn(move || {
                unsafe {
                    if CoInitializeEx(null_mut(), COINIT_MULTITHREADED as _) < 0 {
                        return;
                    }
                }
                for request in rx {
                    let result = prepare(&request.dir, &request.progress)
                        .and_then(|_| recognize(&request.dir, &request.image, &request.progress));
                    let _ = request.reply.send(result);
                }
                unsafe {
                    windows_sys::Win32::System::Com::CoUninitialize();
                }
            });
            tx
        });
        let (reply, rx) = mpsc::channel();
        let progress = Arc::new(AtomicU8::new(0));
        let _ = worker.send(Request {
            dir,
            image,
            progress: progress.clone(),
            reply,
        });
        Job { rx, progress }
    }
}
pub struct Job {
    rx: Receiver<Result<String>>,
    progress: Arc<AtomicU8>,
}
pub const POLL: usize = 89;
pub fn percent(level: u8) -> u8 {
    match level {
        1..=79 => (((level as u32 - 1) * 100) / 78) as u8,
        _ => level,
    }
}
pub fn label(level: u8) -> String {
    match level {
        0 => "Checking OCR models…".into(),
        1..=79 => format!("Downloading OCR models   {}%", percent(level)),
        _ => "Reading text…".into(),
    }
}

#[test]
#[ignore = "Runs the pinned PaddleOCR Mobile models on generated pixels"]
fn ocr_flow() {
    let dir = std::env::current_dir().unwrap().join("target/ocr-test");
    let mut worker = Worker::default();
    for (bg, fg) in [(WHITE, 0x151622), (0x151622, WHITE)] {
        let c = Canvas::new(520, 140);
        c.panel((0, 0, c.w, c.h), bg, 0);
        c.label((20, 10, 480, 55), "Snapink 2026", 34, fg, true, false);
        c.label((20, 75, 480, 38), "Hello World 123", 22, fg, false, false);
        let img = RgbImage::from_raw(c.w as _, c.h as _, c.rgb()).unwrap();
        let time = std::time::Instant::now();
        let job = worker.submit(dir.clone(), img);
        let text = job.rx.recv().unwrap().unwrap();
        println!("{text:?} in {:?}", time.elapsed());
        assert_eq!(text, "Snapink 2026\r\nHello World 123");
    }
    for (size, label) in [
        (15, "Settings"),
        (22, "Olá mundo"),
        (18, ""),
        (18, "Copy text (OCR)"),
    ] {
        let c = Canvas::new(230, 46);
        c.panel((0, 0, c.w, c.h), 0x191a24, 0);
        c.label((10, 0, 210, 46), label, size, WHITE, false, false);
        let result = worker
            .submit(dir.clone(), image_data(&c))
            .rx
            .recv()
            .unwrap();
        if label.is_empty() {
            assert_eq!(result, Err(EMPTY));
        } else {
            assert_eq!(result.as_deref(), Ok(label));
        }
    }
}

#[test]
#[ignore = "Downloads verified model files into a new test cache"]
fn ocr_download() {
    let dir = std::env::current_dir()
        .unwrap()
        .join(format!("target/ocr-download-{}", std::process::id()));
    let progress = AtomicU8::new(0);
    prepare(&dir, &progress).unwrap();
    for (name, _, len, hash) in FILES {
        assert!(valid(&fs::read(dir.join(name)).unwrap(), len, hash));
    }
    assert_eq!(progress.load(Ordering::Relaxed), 80);
}

pub fn image_data(c: &Canvas) -> RgbImage {
    RgbImage::from_raw(c.w as _, c.h as _, c.rgb()).expect("RGB canvas dimensions")
}
fn cache() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(std::env::current_dir().ok()?.join("target/ocr-test"));
    #[cfg(not(test))]
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Snapink/ocr/ppocr-v5-latin"))
}
impl App {
    pub unsafe fn start_ocr(&mut self, img: RgbImage) {
        if self.ocr_job.is_some() {
            return;
        }
        let Some(dir) = cache() else {
            self.ocr_status(STORAGE, true);
            return;
        };
        self.ocr_job = Some(self.ocr_worker.submit(dir, img));
        self.status = label(0);
        self.tray_progress(0);
        SetTimer(self.main, POLL, 70, None);
    }
    unsafe fn ocr_status(&mut self, message: &str, failed: bool) {
        self.status = message.into();
        if self.shot.is_some() {
            self.paint(self.overlay);
        } else {
            if self.prefs.native {
                notifications::ocr(message);
            }
            if failed && !self.prefs.native {
                self.show();
            }
            InvalidateRect(self.main, null_mut(), 0);
        }
    }
    unsafe fn end_ocr(&mut self) {
        KillTimer(self.main, POLL);
        self.ocr_job = None;
        self.tray_progress(255);
    }
    pub unsafe fn cancel_ocr(&mut self) {
        if let Some(job) = &self.ocr_job {
            job.progress.store(255, Ordering::Relaxed);
            self.end_ocr();
            self.ocr_status("OCR canceled", false);
        }
    }
    pub unsafe fn poll_ocr(&mut self) {
        let Some(job) = &self.ocr_job else { return };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                let level = job.progress.load(Ordering::Relaxed);
                if self.meter != level {
                    self.tray_progress(level);
                    self.status = label(level);
                    if self.shot.is_some() {
                        InvalidateRect(self.overlay, null_mut(), 0);
                    }
                }
                return;
            }
            Err(_) => Err(ENGINE),
        };
        self.end_ocr();
        match result {
            Err(e) => self.ocr_status(e, true),
            Ok(text) => {
                #[cfg(not(test))]
                let copied = overlay::copy_text(self.main, &text);
                #[cfg(test)]
                let copied = {
                    self.ocr_text = Some(text);
                    true
                };
                if copied {
                    self.ocr_status("Text copied to clipboard", false);
                } else {
                    self.ocr_status("Clipboard busy. Try copying text again.", true);
                }
            }
        }
    }
}

#[test]
fn ctc_blank_repeats_and_confidence() {
    let chars = ['\0', 'A', 'B'];
    let mut values = Vec::new();
    for class in [1, 1, 0, 1, 2, 0] {
        let mut scores = [0.; 3];
        scores[class] = 0.99;
        values.extend(scores);
    }
    assert_eq!(decode(&values, &chars).unwrap(), "AAB");
    assert_eq!(decode(&[0.1, 0.4, 0.2], &chars).unwrap(), "");
    assert!(decode(&values[1..], &chars).is_err());
    let progress = AtomicU8::new(255);
    assert!(advance(&progress, 10).is_err());
    assert_eq!(progress.load(Ordering::Relaxed), 255);
    assert_eq!(percent(79), 100);
    assert!(!valid(b"bad", 3, FILES[0].3));
}
#[test]
#[ignore = "Uses only generated pixels and an isolated OCR cache. Leaves the real clipboard untouched."]
fn ocr_actions() {
    unsafe {
        let mut a = App::new();
        a.prefs.native = false;
        a.prefs.auto_save = true;
        a.main = window("OCR test", WS_POPUP, 0);
        a.overlay = window("OCR overlay", WS_POPUP, 0);
        a.in_tray = true;
        let desktop = || {
            let image = Canvas::new(960, 600);
            image.panel((0, 0, 960, 600), WHITE, 0);
            image.label((45, 44, 450, 56), "Snapink 2026", 32, 0, true, false);
            image.label((45, 180, 450, 56), "Excluded text", 32, 0, true, false);
            Desktop {
                image,
                frame: Canvas::new(960, 600),
                origin: (0, 0),
                picker: false,
                start: Some((20, 25)),
                end: (480, 120),
            }
        };
        let wait = |a: &mut App| {
            let start = std::time::Instant::now();
            while a.ocr_job.is_some() && start.elapsed().as_secs() < 30 {
                std::thread::sleep(std::time::Duration::from_millis(25));
                a.input(&MSG {
                    hwnd: a.main,
                    message: WM_TIMER,
                    wParam: POLL,
                    ..Default::default()
                });
            }
            assert_eq!(a.meter, 255);
            assert_eq!(a.ocr_text.as_deref(), Some("Snapink 2026"), "{}", a.status);
        };
        a.ocr_select = true;
        a.desktop = Some(desktop());
        a.select_input(WM_LBUTTONUP, 0, (480, 120));
        assert!(a.ocr_job.is_some() && a.desktop.is_none() && a.saving.is_none());
        wait(&mut a);
        a.ocr_text = None;
        a.desktop = Some(desktop());
        a.edit_region((20, 25, 460, 95));
        a.paint_overlay(Canvas::new(960, 600).dc);
        let (x, y, _, _) = a
            .buttons
            .iter()
            .find(|(_, act)| *act == Action::Ocr)
            .unwrap()
            .0;
        a.input(&MSG {
            hwnd: a.overlay,
            message: WM_LBUTTONDOWN,
            lParam: ((x + 12) + ((y + 12) << 16)) as _,
            ..Default::default()
        });
        assert!(a.ocr_job.is_some() && a.shot.is_some());
        wait(&mut a);
        assert!(a.shot.is_some() && a.saving.is_none());
        DestroyWindow(a.overlay);
        DestroyWindow(a.main);
    }
}
