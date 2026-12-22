![Snapink — Capture, annotate and record on Windows. Built with Rust.](docs/media/snapink.png)

<p align="center">
  <a href="https://github.com/crmntt/Snapink/releases/latest/download/Snapink.exe"><img src="docs/media/download.svg" alt="Download Snapink for Windows x64" width="320"></a>
</p>

Run `Snapink.exe` once, then search for **Snapink** in the Windows Start menu. For GIF, animated WebP and MP4 recording, add FFmpeg to your `PATH`. Turn on **App audio** to include sound from the selected app in MP4 recordings. [Release notes and checksum](https://github.com/crmntt/Snapink/releases/latest)

From v0.2.1 onward, click **Update** in Snapink or the tray menu to download the next release and restart. [Updating Snapink](docs/guide.md#updating-snapink)

Press <kbd>Print Screen</kbd> and click a window or drag a region. Draw arrows, number steps, erase strokes or blur an area right on the screen. Press <kbd>Ctrl</kbd> + <kbd>C</kbd> to **copy and save**.

Prefer to find captures in their folder? Choose **Settings → On notification click → Show in Explorer**.

Press <kbd>Alt</kbd> + <kbd>Print Screen</kbd> and drag to **copy text**. [PaddleOCR Mobile](docs/guide.md#copy-text-with-ocr) runs locally after a one-time 13 MB download.

![Selecting a sunset, pointing out the birds, adding a caption and saving the capture](docs/media/capture.gif)

**Want to skip the editor?** Turn on **Settings → Auto-save after selection**. Release the mouse to save the region straight to your capture folder.

| Capture from the tray | Customize your shortcuts |
| :--- | :--- |
| [![Snapink home with screenshot, GIF, WebP, MP4 and color picker controls](docs/media/home.png)](docs/media/home.png) | [![Snapink settings with auto-save enabled](docs/media/settings.png)](docs/media/settings.png) |

## Build from source

With Rust installed on Windows, run `cargo run --release --locked` from the repository.

[Keyboard shortcuts](docs/guide.md#default-shortcuts) · [Recording](docs/guide.md#recording-gifs-and-videos) · [Full guide](docs/guide.md)
