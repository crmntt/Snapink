use super::*;
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
};

pub fn pictures() -> io::Result<PathBuf> {
    unsafe {
        let mut ptr = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut ptr) < 0 {
            return Err(io::Error::other("Cannot locate Pictures"));
        }
        let mut n = 0;
        while *ptr.add(n) != 0 {
            n += 1
        }
        use std::os::windows::ffi::OsStringExt;
        let path = std::ffi::OsString::from_wide(std::slice::from_raw_parts(ptr, n));
        CoTaskMemFree(ptr.cast());
        Ok(path.into())
    }
}
pub fn today() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
pub unsafe fn app_name(p: Pt, overlay: HWND) -> String {
    let mut pid = 0;
    let point = POINT { x: p.0, y: p.1 };
    let mut hw = WindowFromPoint(point);
    // During selection the overlay covers the app being captured.
    if hw == overlay {
        for _ in 0..1024 {
            hw = GetWindow(hw, GW_HWNDNEXT);
            if hw.is_null() {
                break;
            }
            let mut r = RECT::default();
            if IsWindowVisible(hw) != 0
                && IsIconic(hw) == 0
                && GetWindowRect(hw, &mut r) != 0
                && PtInRect(&r, point) != 0
                && GetWindowLongW(hw, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0
            {
                break;
            }
        }
    }
    GetWindowThreadProcessId(hw, &mut pid);
    process_name(pid).unwrap_or_else(|| "Screenshot".into())
}
pub unsafe fn process_name(pid: u32) -> Option<String> {
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if !proc.is_null() {
        let mut buf = vec![0; 32768];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(proc);
        if ok != 0 {
            let name = String::from_utf16_lossy(&buf[..n as usize]);
            if let Some(s) = Path::new(&name).file_stem() {
                return Some(s.to_string_lossy().chars().take(100).collect());
            }
        }
    }
    None
}
#[cfg(test)]
pub fn save(dir: &Path, name: &str, jpg: bool, w: u32, h: u32, data: &[u8]) -> io::Result<PathBuf> {
    encode(dir, name, jpg, w, h, data, false, None)
}
pub fn reserve(dir: &Path, name: &str, ext: &str) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(dir)?;
    let mut i = 1;
    loop {
        let suffix = if i == 1 {
            String::new()
        } else {
            format!(" ({i})")
        };
        let path = dir.join(format!("{name}{suffix}.{ext}"));
        match File::create_new(&path) {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => i += 1,
            Err(e) => return Err(e),
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub fn encode(
    dir: &Path,
    name: &str,
    jpg: bool,
    w: u32,
    h: u32,
    data: &[u8],
    optimize: bool,
    progress: Option<&std::sync::atomic::AtomicU8>,
) -> io::Result<PathBuf> {
    let (path, file) = reserve(dir, name, if jpg { "jpg" } else { "png" })?;
    let update = |v| {
        if let Some(m) = progress {
            m.store(v, std::sync::atomic::Ordering::Relaxed)
        }
    };
    let result = (|| -> io::Result<()> {
        let mut out = BufWriter::new(file);
        update(10);
        if jpg {
            image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut out,
                if optimize { 88 } else { 93 },
            )
            .encode(data, w, h, image::ExtendedColorType::Rgb8)
            .map_err(io::Error::other)?;
        } else {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_compression(if optimize {
                png::Compression::High
            } else {
                png::Compression::Fast
            });
            let mut writer = enc.write_header()?;
            if progress.is_some() {
                let mut stream = writer.stream_writer()?;
                let mut done = 0;
                for rows in data.chunks(w as usize * 3 * 32) {
                    stream.write_all(rows)?;
                    done += rows.len();
                    update((10 + done * 88 / data.len()) as u8);
                }
                stream.finish()?;
            } else {
                writer.write_image_data(data)?;
            }
            writer.finish()?;
        }
        update(99);
        out.flush()
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}
#[test]
fn formats_and_collisions() {
    let dir = std::env::temp_dir().join(format!(
        "snapink-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let save_one = |jpg| save(&dir, "editor", jpg, 1, 1, &[255, 0, 42]).unwrap();
    let p = save_one(false);
    assert!(p.ends_with("editor.png"));
    let p2 = save_one(false);
    assert!(p2.ends_with("editor (2).png"));
    let mut reader = png::Decoder::new(std::io::BufReader::new(File::open(&p).unwrap()))
        .read_info()
        .unwrap();
    let mut rgb = [0; 3];
    reader.next_frame(&mut rgb).unwrap();
    assert_eq!(rgb, [255, 0, 42]);
    drop(reader);
    let j = save_one(true);
    assert_eq!(image::open(&j).unwrap().width(), 1);
    let progress = std::sync::atomic::AtomicU8::new(0);
    let data: Vec<_> = (0..960 * 3 * 300).map(|i| (i % 251) as u8).collect();
    let png = encode(
        &dir,
        "stream",
        false,
        960,
        300,
        &data,
        true,
        Some(&progress),
    )
    .unwrap();
    assert_eq!(progress.load(std::sync::atomic::Ordering::Relaxed), 99);
    let mut reader = png::Decoder::new(std::io::BufReader::new(File::open(&png).unwrap()))
        .read_info()
        .unwrap();
    let mut decoded = vec![0; data.len()];
    reader.next_frame(&mut decoded).unwrap();
    assert_eq!(decoded, data);
    drop(reader);
    for f in [p, p2, j, png] {
        fs::remove_file(f).unwrap()
    }
    fs::remove_dir(dir).unwrap();
}
