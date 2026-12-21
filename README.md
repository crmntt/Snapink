![Snapink — Capture, annotate and record on Windows. Built with Rust.](docs/media/snapink.png)

Press <kbd>Print Screen</kbd> and drag. Draw arrows, number steps or add text right on the screen. Press <kbd>Ctrl</kbd> + <kbd>C</kbd> to **copy and save**.

![Selecting a sunset, pointing out the birds, adding a caption and saving the capture](docs/media/capture.gif)

**Want to skip the editor?** Turn on **Settings → Auto-save after selection**. Release the mouse to save the region straight to your capture folder.

| Capture from the tray | Customize your shortcuts |
| :--- | :--- |
| [![Snapink home with screenshot, GIF, MP4 and color picker controls](docs/media/home.png)](docs/media/home.png) | [![Snapink settings with auto-save enabled](docs/media/settings.png)](docs/media/settings.png) |

## Run on Windows

With Rust installed, run `cargo run --release --locked` from the repository. For GIF and MP4 recording, put FFmpeg on your `PATH`.

[Keyboard shortcuts](docs/guide.md#default-shortcuts) · [Recording](docs/guide.md#recording-gifs-and-videos) · [Full guide](docs/guide.md)
