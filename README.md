![Snapink — Capture, annotate and record on Windows. Built with Rust.](docs/media/snapink.png)

<p align="center">
  <a href="https://github.com/crmntt/Snapink/releases/latest"><img src="https://img.shields.io/github/v/release/crmntt/Snapink?label=release&amp;logo=github&amp;labelColor=22232e&amp;color=805cf6" alt="Latest release"></a>
  <a href="https://github.com/crmntt/Snapink/releases"><img src="https://img.shields.io/github/downloads/crmntt/Snapink/total?label=downloads&amp;labelColor=22232e&amp;color=45cfa4" alt="Total downloads"></a>
  <a href="https://github.com/crmntt/Snapink/stargazers"><img src="https://img.shields.io/github/stars/crmntt/Snapink?style=flat&amp;label=stars&amp;labelColor=22232e&amp;color=ffbd54" alt="GitHub stars"></a>
  <a href="https://github.com/crmntt/Snapink/commits/main/"><img src="https://img.shields.io/github/last-commit/crmntt/Snapink?label=last%20commit&amp;labelColor=22232e&amp;color=729dff" alt="Last commit"></a>
</p>

<p align="center">
  <a href="https://github.com/crmntt/Snapink/releases/latest/download/Snapink-Setup.exe"><img src="docs/media/download.svg" alt="Download the Windows x64 installer" width="270"></a>
  &nbsp;
  <a href="https://github.com/crmntt/Snapink/releases/latest/download/Snapink.exe"><img src="docs/media/portable.svg" alt="Download the portable Windows x64 EXE" width="270"></a>
</p>

**Installer** adds Snapink to your Start menu and lets you choose whether to start with Windows. **Portable** runs directly from a folder you choose. [Release notes and checksums](https://github.com/crmntt/Snapink/releases/latest)

Press <kbd>Print Screen</kbd> and click a window or drag a region. Draw arrows, number steps, erase strokes or blur an area right on the screen. Press <kbd>Ctrl</kbd> + <kbd>C</kbd> to **copy and save**.

Prefer to find captures in their folder? Choose **Settings → On notification click → Show in Explorer**.

Press <kbd>Alt</kbd> + <kbd>Print Screen</kbd> and drag to **copy text**. [PaddleOCR Mobile](docs/guide.md#copy-text-with-ocr) runs locally after a one-time 13 MB download.

![Selecting a sunset, pointing out the birds, adding a caption and saving the capture](docs/media/capture.gif)

Record GIF, animated WebP or MP4 with FFmpeg on your `PATH`. Enable **App audio** for sound from the selected app in MP4 recordings.

**Want to skip the editor?** Turn on **Settings → Auto-save after selection**. Release the mouse to save the region straight to your capture folder.

| Capture from the tray | Customize your shortcuts |
| :--- | :--- |
| [![Snapink home with screenshot, GIF, WebP, MP4 and color picker controls](docs/media/home.png)](docs/media/home.png) | [![Snapink settings with auto-save enabled](docs/media/settings.png)](docs/media/settings.png) |

## Build from source

With Rust installed on Windows, run `cargo run --release --locked` from the repository.

[Installation](docs/guide.md#installing-snapink) · [Updates](docs/guide.md#updating-snapink) · [Keyboard shortcuts](docs/guide.md#default-shortcuts) · [Recording](docs/guide.md#recording-gifs-and-videos) · [Full guide](docs/guide.md)
