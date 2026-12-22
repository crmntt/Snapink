//! Process-scoped WASAPI capture. Never open a default audio endpoint.
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    mem::ManuallyDrop,
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Interface, Ref, Result as WinResult, HRESULT},
    Win32::{
        Media::Audio::*,
        System::{
            Com::{
                CoInitializeEx, CoUninitialize, StructuredStorage::*, BLOB, COINIT_MULTITHREADED,
            },
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Variant::VT_BLOB,
        },
    },
};

pub const RATE: u32 = 44100;
const FRAME: usize = 4;
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> WinResult<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub struct Audio {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    _com: Apartment,
    output: BufWriter<File>,
    written: u64,
    frequency: i64,
}
fn failure(e: windows::core::Error) -> io::Error {
    io::Error::other(format!(
        "App audio unavailable ({:#X}). Try Windows 11 or turn off app audio.",
        e.code().0
    ))
}
impl Audio {
    pub fn open(pid: u32, path: &Path) -> io::Result<Self> {
        if pid == 0 {
            return Err(io::Error::other("Select an app window for sound."));
        }
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(failure)?;
            let com = Apartment;
            let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: pid,
                        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                    },
                },
            };
            // The activation BLOB borrows stack memory, not COM-allocated memory.
            let blob = ManuallyDrop::new(PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_BLOB,
                        Anonymous: PROPVARIANT_0_0_0 {
                            blob: BLOB {
                                cbSize: size_of_val(&params) as u32,
                                pBlobData: std::ptr::from_mut(&mut params).cast(),
                            },
                        },
                        ..Default::default()
                    }),
                },
            });
            let (tx, rx) = mpsc::channel();
            let callback: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
            let op = ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&*blob),
                &callback,
            )
            .map_err(failure)?;
            rx.recv_timeout(Duration::from_secs(6))
                .map_err(|_| io::Error::other("App audio activation timed out."))?;
            let mut hr = HRESULT::default();
            let mut object = None;
            op.GetActivateResult(&mut hr, &mut object)
                .map_err(failure)?;
            hr.ok().map_err(failure)?;
            let client: IAudioClient = object
                .ok_or_else(|| io::Error::other("App audio unavailable."))?
                .cast()
                .map_err(failure)?;
            let fmt = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 2,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * FRAME as u32,
                nBlockAlign: FRAME as u16,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                    10_000_000,
                    0,
                    &fmt,
                    None,
                )
                .map_err(failure)?;
            let capture = client.GetService().map_err(failure)?;
            let mut frequency = 0;
            QueryPerformanceFrequency(&mut frequency).map_err(failure)?;
            let output = BufWriter::new(File::create(path)?);
            Ok(Self {
                client,
                capture,
                _com: com,
                output,
                written: 0,
                frequency,
            })
        }
    }
    pub fn start(&self) -> io::Result<()> {
        unsafe { self.client.Start().map_err(failure) }
    }
    pub fn drain(&mut self, start: Option<Instant>) -> io::Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize().map_err(failure)? != 0 {
                let mut data = std::ptr::null_mut();
                let (mut frames, mut flags, mut qpc) = (0, 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))
                    .map_err(failure)?;
                let write = if let Some(start) = start {
                    let silent = data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let bytes = if silent {
                        None
                    } else {
                        Some(std::slice::from_raw_parts(data, frames as usize * FRAME))
                    };
                    let mut now = 0;
                    let age = if qpc > 0
                        && flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0
                        && QueryPerformanceCounter(&mut now).is_ok()
                    {
                        (now as f64 / self.frequency as f64 - qpc as f64 / 10_000_000.).max(0.)
                    } else {
                        frames as f64 / RATE as f64
                    };
                    let at = ((start.elapsed().as_secs_f64() - age) * RATE as f64).round() as u64;
                    self.packet(at, frames as u64, bytes)
                } else {
                    Ok(())
                };
                self.capture.ReleaseBuffer(frames).map_err(failure)?;
                write?;
            }
        }
        Ok(())
    }
    fn packet(&mut self, at: u64, frames: u64, bytes: Option<&[u8]>) -> io::Result<()> {
        // Some renderers stop sending packets entirely while quiet.
        if at > self.written + RATE as u64 / 50 {
            self.pad(at)?;
        }
        if let Some(bytes) = bytes {
            self.output.write_all(bytes)?;
            self.written += frames;
        } else {
            self.pad(self.written + frames)?;
        }
        Ok(())
    }
    fn pad(&mut self, end: u64) -> io::Result<()> {
        while self.written < end {
            let n = (end - self.written).min(2048);
            self.output
                .write_all(&[0; 2048 * FRAME][..n as usize * FRAME])?;
            self.written += n;
        }
        Ok(())
    }
    pub fn finish(mut self, seconds: f64) -> io::Result<()> {
        unsafe {
            self.client.Stop().map_err(failure)?;
        }
        let length = (seconds * RATE as f64).round() as u64;
        self.pad(length)?;
        self.output.flush()?;
        self.output.get_ref().set_len(length * FRAME as u64)
    }
}
#[test]
#[ignore = "Checks process loopback using only this silent test process"]
fn process_audio() {
    let file = Path::new("target/audio-check.pcm");
    let mut audio = Audio::open(std::process::id(), file).unwrap();
    audio.start().unwrap();
    let now = Instant::now();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(10));
        audio.drain(Some(now)).unwrap();
    }
    println!("frames {}", audio.written);
    audio.finish(0.3).unwrap();
    assert_eq!(std::fs::metadata(file).unwrap().len(), 52920);
}
