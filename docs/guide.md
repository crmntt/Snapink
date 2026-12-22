# Snapink guide

## Installing Snapink

- **[Windows installer](https://github.com/crmntt/Snapink/releases/latest/download/Snapink-Setup.exe)** — Quit any running copy from the tray, then run `Snapink-Setup.exe`. Setup installs to `%LOCALAPPDATA%\Programs\Snapink` for your account, adds a Start menu shortcut and lets you choose whether Snapink should start in the tray at sign-in. You can remove it from **Windows Settings → Apps → Installed apps**. Your preferences and saved captures are kept.
- **[Portable EXE](https://github.com/crmntt/Snapink/releases/latest/download/Snapink.exe)** — Keep `Snapink.exe` in a writable folder and run it directly. It creates a Start menu shortcut on first launch and uses the same Windows account preferences as the installed version.

Search for **Snapink** in the Windows Start menu to open the home screen. Both versions share a single shortcut. If you delete it, run `.\Snapink.exe --register-start-menu` in PowerShell from your preferred app folder to restore it.

Look for the purple capture icon in the system tray, including the hidden icons menu. Left-click it to open Snapink. Right-click for **Capture**, **Tools**, **Record** and **Snapink**. Choose a region or full screen under **Record**, then select MP4, GIF or WebP. Closing or minimizing the home window returns to the tray. Launching the executable again opens the existing app.

## Settings

Open **Settings** on the home screen or right-click the tray icon and choose **Settings**. Changes save immediately for your Windows account.

- Click a global shortcut and press a key combination. Use Ctrl or Alt with a letter or number, a function key, or Print Screen. Esc cancels recording. If Windows or another action has claimed the new shortcut, the old binding stays active.
- Choose **Browse** to select the parent folder. Snapink creates a dated subfolder on each day you save a capture. **Reset** restores Pictures.
- **Auto-save after selection** saves a new region screenshot as soon as you release the mouse. It uses the current format, folder, optimization and preview settings. It leaves the clipboard alone. Turn it off to annotate before saving. Full-screen screenshots still open in the editor.
- **Always optimize** is on by default. It increases lossless PNG compression, uses JPEG quality 88 instead of 93, builds a GIF palette from changing pixels, increases WebP compression, and runs a second H.264 compression pass for MP4. Turn it off for faster saves. The tray icon shows progress during longer saves and encoding.
- **Start with Windows** starts the app in the tray when you sign in. This points to the current Snapink.exe. If you move the executable, turn the option back on from the new location.
- **Windows notifications** uses Windows banners for screenshots, recordings, copied colors and available updates. Turning this off silences notifications. Windows controls banner visibility and placement. The most recent recording preview is stored as a small image in `%LOCALAPPDATA%\Snapink\recording-preview.png` when notifications are enabled.
- **On notification click** controls what happens when you click a screenshot or recording banner while Snapink is running. **Open file** is the default. **Show in Explorer** opens the folder with the saved file selected. The **Latest capture** shortcut on the home screen always opens the file.
- **Auto-check updates** checks GitHub for a stable release about once a day. You decide when to install it.

## Updating Snapink

Click **Update** on the home screen, in Settings, in the tray menu or on the Windows update notification. To check manually, use **Settings → Check now** or **Check for updates** in the tray.

Snapink downloads the Windows executable from the selected GitHub release and checks its size and SHA-256 checksum. The button and tray icon show progress. If a capture, recording, save or OCR job is in progress, Snapink waits for it to finish before replacing the EXE and restarting. Your shortcuts, settings and startup path stay the same.

**Upgrading from v0.2.0 or earlier?** Quit Snapink from the tray, replace the old file with the [latest Snapink.exe](https://github.com/crmntt/Snapink/releases/latest/download/Snapink.exe) and open it again. Keep it in a folder you can write to so future updates can replace it in place.

## Copy text with OCR

Press **Alt + Print Screen** or choose **Tools → Copy text (OCR)** in the tray menu. Drag around the text to copy it to the clipboard. This shortcut skips image saving, even with auto-save enabled. Change the shortcut in Settings.

In the editor, the framed **T** next to Copy reads the current selection with its annotations and leaves it open for editing. Use Esc to cancel while it runs. For best results, select upright Latin-script text in a single column. Check the result before relying on exact characters.

On first use, Snapink downloads the [PP-OCRv5 Mobile detector](https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx) and [Latin recognizer with its dictionary](https://huggingface.co/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx) from PaddlePaddle on Hugging Face. These Apache-2.0 models total about 13 MB. The tray icon shows progress. Hover for the percentage or use **Tools → Cancel OCR**. Snapink verifies SHA-256 checksums and caches the files in `%LOCALAPPDATA%\Snapink\ocr\ppocr-v5-latin`. Missing or damaged files are downloaded again on the next attempt.

Windows Machine Learning processes the selected pixels locally. OCR works offline once the models are cached. Snapink keeps the text out of Windows notifications.

## Recording GIFs and videos

Choose **GIF**, **WebP** or **MP4 video** on the home screen, then **Record region** or **Full screen**. You can also start from the tray menu. Hover over an app and click to record its window bounds, or drag to define a custom region. Recording begins on release. Full screen records all displays. Screenshot shortcuts keep their usual behavior.

- A click-through outline marks the capture area. Red means recording and amber means paused. Windows excludes the outline and timer from the recording.
- Drag the timer to move the floating controls. **Pause** and **Resume** exclude idle time. **Stop** finishes and saves the recording. **Abort** discards it. Right-click the tray icon for the same controls.
- A red dot means recording, amber bars mean paused and a green ring shows encoding progress. Click the Windows notification to open the recording or select it in Explorer, depending on your settings.
- **App audio** is off by default. Turn it on beside **MP4 video** or check **App audio for MP4** in the tray menu. Snapink remembers the setting. A window click selects that app. A drag selects the app at the center of the region. Check the audio source shown before releasing. Full screen uses the foreground app when Snapink hides.
- Audio stays with that process and its children when focus changes. Other tabs or windows sharing that process tree can be audible. Snapink never switches to microphone or system-wide sound. App audio requires [Windows process loopback](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/) and an FFmpeg build with AAC encoding. If Windows cannot isolate the app, select an app window or turn off audio.
- Recordings include the mouse pointer. GIF and WebP are silent. Animated GIF and WebP target 12 fps and MP4 targets 24 fps. MP4 pads odd dimensions to the next even pixel. Frame rate depends on the computer and capture size.
- Recording uses a local **ffmpeg.exe** on PATH with libx264. GIF requires GIF support and animated WebP requires the `libwebp_anim` encoder. Windows must support excluding the control bar from capture. The app places temporary video and audio data in the destination folder until processing finishes. If conversion fails after the first pass, Snapink keeps the silent first-pass MP4 for recovery.

## Motion

Snapink follows the Windows animation effects setting. Capture cards lift on hover, settings and format switches slide, and the floating toolbar fades in after selection. Tab hides it immediately. Windows controls native notification animations.

## Default shortcuts

| Shortcut | Action |
| --- | --- |
| Print Screen or Ctrl + Shift + 1 | Click a highlighted window or drag a custom region |
| Alt + Print Screen | Drag to copy text without saving a screenshot |
| Ctrl + Print Screen | Inspect a pixel in HEX and RGB, then click or press Enter to copy its #RRGGBB value |
| Ctrl + Shift + 2 | Capture all displays |
| Ctrl + R | Reselect the screenshot area on the same frozen screen |
| Space + drag | Move the screenshot area while outside text editing |
| Tab | Hide or restore the annotation toolbar |
| Ctrl + Z or Ctrl + Y | Undo or redo |
| Ctrl + C | Copy the annotated screenshot, save it, and return to the tray |
| Ctrl + S | Save and return to the tray |
| Esc | Cancel the active mark, selection, picker or unsaved capture |

## Editing a screenshot

Snapink remembers your last font family, size, bold and italic settings, drawing color and stroke width for your Windows account. The **Recent** button in the font panel lists up to six font families. The color panel shows up to eight recent colors. Canceling a picker preview leaves your history unchanged. Colors copied with Ctrl + Print Screen also appear in the recent swatches and leave your current drawing color unchanged.

Hover over a window to highlight its visible bounds. Click to select the rectangle or press and drag to draw your own. This also works for OCR and reselecting an area. The selection uses screen pixels, so overlapping windows stay visible and a recording stays at the original coordinates if the window moves.

During region selection, the area outside the capture is dimmed. The selected pixels stay at their original brightness. Recording and color picking keep the entire screen at normal brightness. Drag the six dots to move the toolbar. Tab hides it.

### Adjust the capture area

- Drag any edge or corner to resize. The dimensions update as you drag.
- Choose the **cursor** and drag empty space inside the selection to move it. With any tool, you can also hold **Space** and drag after finishing text entry.
- Click **Reselect area** just left of Undo, or press **Ctrl + R**, then drag a fresh rectangle. Press **Esc** or right-click during an adjustment to restore the previous area.

Annotations stay aligned with the screen. Shrinking the area hides marks outside the frame. Expand it again to bring them back. Only the final rectangle is copied or saved.

### Annotate

- **Eraser** restores the original screenshot under the brush, including areas covered by blur. Later annotations can still be drawn over it.
- Hold **Pen** and choose **Blur brush** to paint over irregular areas. Hold **Rectangle** and choose **Blur rectangle** to blur a box. Hold the same button again to switch back. Use the pixel button to change brush diameter or blur strength. Undo and redo work one stroke at a time. Blur is a visual effect and can leave details recognizable.
- **Pen** draws a separate stroke each time you drag. **Box** and **Arrow** draw shapes.
- Hold **Arrow** for a moment and choose **Step**. Click to place numbered circles or drag from a circle to point at something. Hold the same button to switch back. Numbering starts at 1 for each screenshot.
- Choose **Text**, click, type one line and press Enter. The pixel button cycles through sizes. The pen cursor previews the current color and stroke width.
- Click **Aa** to browse installed fonts. Type to search and use the wheel or arrow keys to browse the samples. Enter a size from 1 to 512 px or use the minus and plus buttons. **B** and *I* toggle bold and italic. Ctrl+B and Ctrl+I also work while the panel is open. Changes preview on selected text. **Apply** or Enter keeps the changes, and Esc cancels them. With no text selected, applying a font activates the Text tool.
- Click **Outline** just left of the color swatches to toggle the edge on pen strokes, arrows, boxes, steps and text. Hold it to choose a color and drag **Thickness** from 1 to 8 px. **Auto color** picks a contrasting edge and **Auto** adjusts thickness to the stroke or font size. **Apply** enables the outline and remembers your choices after a restart. Esc cancels the preview. To edit an existing mark, select it with the cursor first.
- Click the **rainbow wheel** to choose a custom color. Drag the hue slider and pick a shade, type or paste a six-digit hex value, or click the eyedropper to sample the original screen through a magnifier. Ctrl+C copies the displayed color. Changes preview on the selected annotation. Choose **Apply** or press Enter to keep the color. Esc or the close button restores the previous color.
- Choose the **cursor**, then click a mark to select it. Drag it to move it or change its color and size. Delete removes a selected stroke or shape. Click a label to place the caret, use Ctrl+A to replace its contents or choose **Aa** to change its font. Enter commits text. Esc cancels the current edit. Edits are available until the capture is saved or dismissed.

The **Copy** button and Ctrl+C in the editor copy the finished image and save one file using the same settings as **Save**. If the clipboard is busy, Snapink still saves the image and reports the clipboard issue. Ctrl+C inside the color panel only copies the hex code.

Choose PNG or JPG on the home screen, or click the format button in the toolbar to switch for the session. Snapink saves full-resolution images under the selected folder in YYYY-MM-DD using the executable name of the window at the selection center, falling back to Screenshot if unavailable. Repeated names get suffixes such as (2).

If a shortcut is busy, use the tray menu. Check whether Windows or another capture app already uses Print Screen. Edit the global shortcuts in Settings to avoid conflicts.

## Development

To package the Windows x64 installer, install [Inno Setup 7](https://jrsoftware.org/isdl.php) and put `ISCC.exe` on your PATH. From the repository root, run the following in PowerShell.

```powershell
cargo build --release --locked
ISCC.exe packaging\Snapink.iss
```

Publish both `target\release\Snapink-Setup.exe` and `target\release\Snapink.exe` on each GitHub release. The app updater uses the standalone EXE. Run `.\packaging\test-setup.ps1` to exercise setup and removal with a separate test directory, shortcut and registry entries.

Run cargo test for geometry, rendering, color and encoding checks. Run cargo test window_flow -- --ignored --nocapture for a brief tray, hotkey, overlay and preview test with generated pixels. Test images stay under target. The ignored preferences_roundtrip test uses an isolated test registry key. The ignored windows_banner test sends a generated image and checks Notification Center.

Run `cargo test --offline encoder_flow -- --ignored --nocapture` with FFmpeg on PATH to encode and decode generated footage. Set `SNAPINK_TEST_RECORDER=1` for the native window_flow test to include the recording controls and outline with generated frames. The ignored github_release test queries the public GitHub API.

Run `cargo test --locked ocr_flow -- --ignored` for recognition on synthetic light and dark images, `ocr_actions` for the two capture paths and `ocr_download` for a fresh download. These tests use caches under `target` and may access Hugging Face.
