# Snapink guide

Run Snapink.exe on Windows. Look for the purple capture icon in the system tray, including the hidden icons menu. Left-click it to open Snapink. Right-click for captures, the color picker, the capture folder, GIF and MP4 recording or **Quit Snapink**. Closing or minimizing the home window returns to the tray. Launching the executable again opens the existing app.

## Settings

Open **Settings** on the home screen or right-click the tray icon and choose **Settings**. Changes save immediately for your Windows account.

- Click a global shortcut and press a key combination. Use Ctrl or Alt with a letter or number, a function key, or Print Screen. Esc cancels recording. If Windows or another action has claimed the new shortcut, the old binding stays active.
- Choose **Browse** to select the parent folder. Snapink creates a dated subfolder on each day you save a capture. **Reset** restores Pictures.
- **Auto-save after selection** saves a new region screenshot as soon as you release the mouse. It uses the current format, folder, optimization and preview settings. It leaves the clipboard alone. Turn it off to annotate before saving. Full-screen screenshots still open in the editor.
- **Always optimize** is on by default. It increases lossless PNG compression, uses JPEG quality 88 instead of 93, builds a GIF palette from changing pixels, and runs a second H.264 compression pass for MP4. Turn it off for faster saves. The tray icon shows progress during longer saves and encoding.
- **Start with Windows** starts the app in the tray when you sign in. This points to the current Snapink.exe. If you move the executable, turn the option back on from the new location.
- **Windows notifications** sends a silent screenshot image to Windows after saving. Windows controls banner visibility and placement. The latest image may stay in Notification Center. Turn this off for the short-lived Snapink preview. If native notifications are unavailable or the file is on a network share, Snapink uses its own preview.

## Recording GIFs and videos

Choose **GIF** or **MP4 video** on the home screen, then **Record region** or **Full screen**. You can also start from the tray menu. Dragging a region starts recording as soon as you release the mouse. Full screen records all displays. Screenshot shortcuts keep their usual behavior.

- Drag the timer to move the floating controls. **Pause** and **Resume** exclude idle time. **Stop** finishes and saves the recording. **Abort** discards it. Right-click the tray icon for the same controls.
- A red dot means recording, amber bars mean paused and a green ring shows encoding progress. Click the corner preview to open the saved file.
- Recordings include the mouse pointer and have no audio. GIF targets 12 fps and MP4 targets 24 fps. MP4 pads odd dimensions to the next even pixel. Frame rate depends on the computer and capture size.
- Recording uses a local **ffmpeg.exe** on PATH with libx264 and GIF support. Windows must support excluding the control bar from capture. The app places temporary video data in the destination folder until processing finishes. If conversion fails after the first pass, Snapink keeps that MP4 for recovery.

## Motion

Snapink follows the Windows animation effects setting. Capture cards lift on hover, settings and format switches slide, and the floating toolbar fades in after selection. Tab hides it immediately. Snapink previews slide in and out. Windows controls native notification animations.

## Default shortcuts

| Shortcut | Action |
| --- | --- |
| Print Screen or Ctrl + Shift + 1 | Drag to select a region |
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

During region selection, the area outside the capture is dimmed. The selected pixels stay at their original brightness. Recording and color picking keep the entire screen at normal brightness. Drag the six dots to move the toolbar. Tab hides it.

### Adjust the capture area

- Drag any edge or corner to resize. The dimensions update as you drag.
- Choose the **cursor** and drag empty space inside the selection to move it. With any tool, you can also hold **Space** and drag after finishing text entry.
- Click **Reselect area** just left of Undo, or press **Ctrl + R**, then drag a fresh rectangle. Press **Esc** or right-click during an adjustment to restore the previous area.

Annotations stay aligned with the screen. Shrinking the area hides marks outside the frame. Expand it again to bring them back. Only the final rectangle is copied or saved.

### Annotate

- **Pen** draws a separate stroke each time you drag. **Box** and **Arrow** draw shapes.
- Hold **Arrow** for a moment and choose **Step**. Click to place numbered circles or drag from a circle to point at something. Hold the same button to switch back. Numbering starts at 1 for each screenshot.
- Choose **Text**, click, type one line and press Enter. The pixel button cycles through sizes. The pen cursor previews the current color and stroke width.
- Click **Aa** to browse installed fonts. Type to search and use the wheel or arrow keys to browse the samples. Enter a size from 1 to 512 px or use the minus and plus buttons. **B** and *I* toggle bold and italic. Ctrl+B and Ctrl+I also work while the panel is open. Changes preview on selected text. **Apply** or Enter keeps the changes, and Esc cancels them. With no text selected, applying a font activates the Text tool.
- Click the **rainbow wheel** to choose a custom color. Drag the hue slider and pick a shade, type or paste a six-digit hex value, or click the eyedropper to sample the original screen through a magnifier. Ctrl+C copies the displayed color. Changes preview on the selected annotation. Choose **Apply** or press Enter to keep the color. Esc or the close button restores the previous color.
- Choose the **cursor**, then click a mark to select it. Drag it to move it or change its color and size. Delete removes a selected stroke or shape. Click a label to place the caret, use Ctrl+A to replace its contents or choose **Aa** to change its font. Enter commits text. Esc cancels the current edit. Edits are available until the capture is saved or dismissed.

The **Copy** button and Ctrl+C in the editor copy the finished image and save one file using the same settings as **Save**. If the clipboard is busy, Snapink still saves the image and reports the clipboard issue. Ctrl+C inside the color panel only copies the hex code.

Choose PNG or JPG on the home screen, or click the format button in the toolbar to switch for the session. Snapink saves full-resolution images under the selected folder in YYYY-MM-DD using the executable name of the window at the selection center, falling back to Screenshot if unavailable. Repeated names get suffixes such as (2). Click the preview to open the file while Snapink is running. Right-click a Snapink preview to dismiss it.

If a shortcut is busy, use the tray menu. Check whether Windows or another capture app already uses Print Screen. Edit the global shortcuts in Settings to avoid conflicts.

## Development

Build with Rust for Windows using cargo build --release --locked. Run cargo test for geometry, rendering, color and encoding checks. Run cargo test window_flow -- --ignored --nocapture for a brief tray, hotkey, overlay and preview test with generated pixels. Test images stay under target. The ignored preferences_roundtrip test uses an isolated test registry key. The ignored windows_banner test sends a generated image and checks Notification Center.

Run `cargo test --offline encoder_flow -- --ignored --nocapture` with FFmpeg on PATH to encode and decode generated footage. Set `SNAPINK_TEST_RECORDER=1` for the native window_flow test to include the recording controls and preview with generated frames.
