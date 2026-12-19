# DevicesExtend-mac

macOS version of the DevicesExtend display server. It captures the screen and streams it over the local network to the DevicesExtend clients (iOS, Android, Lumia). Runs in Terminal, no GUI.

(Currently under development.)

## What works

| Feature | Status |
|---|---|
| H.264 video (port 1215) | yes, needs ffmpeg with libx264 |
| MJPEG video (port 1212, old apps such as LumiaExtend) | yes |
| Connection security (PIN + approve in console), device list | yes |
| Auto-discovery (UDP 1219), keep the Mac awake (`caffeinate`) | yes |
| Mouse / keyboard / touch from the client | **no** (video only; see "Known limitations") |
| System audio | **no** (see "Known limitations") |
| Virtual display | **no** (use a real second display or an HDMI dummy plug) |

## Build

1. Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (needs Xcode or the Command Line Tools)
2. `./build.sh` (produces `./DevicesExtend-mac`; targets macOS 10.13+ through `rust/.cargo/config.toml`)

## Run

- Double-click `DevicesExtend-mac.command` (opens Terminal), or run `./DevicesExtend-mac`.
- Settings live in `data/config.cfg` next to the program (created on first run from the built-in template). Logs: `data/logs/`.

## ffmpeg

H.264 needs ffmpeg with libx264. Install with `brew install ffmpeg`, or put a static build named `ffmpeg` next to the program, or set `ffmpeg_path` in `config.cfg`. There is no automatic download on macOS.

## Permissions

- macOS 10.15 and later asks for **Screen Recording** permission for Terminal (System Preferences > Security & Privacy). macOS 10.13 does not.
- The firewall may ask to allow incoming connections: allow it.

## Notes

- `rust/vendor/scrap` is scrap 0.5.0 with a patched `Capturer::drop` (macOS crashed with a segmentation fault when a client disconnected quickly).
- Auto resolution sync changes the Mac display to a mode with the device aspect ratio (only if one exists; restored on disconnect or exit).

## Known limitations / not working yet

- **Auto-rotate sync (rotating the Mac display when the device rotates) does not work yet.** The only method tried (IOKit) garbled the display on a tested Mac, so the feature is disabled in this build. When the device is held in portrait, the Mac image is scaled to fit the device instead.
- If a display was left rotated or looks wrong after an earlier test build: run `./DevicesExtend-mac --reset-display`, or set Rotation to Standard in System Preferences > Displays, or sleep and wake the Mac.
- Mouse, keyboard and virtual display are not implemented on macOS.
- **Touch input is not implemented.** Reason: macOS has no public API to inject touch events (multi-touch) into the system, only mouse and keyboard events through CoreGraphics. What is missing for touch: a way to turn the multi-finger data received on port 1216 into something macOS accepts, for example mapping one finger to the mouse and two fingers to scrolling; real multi-touch injection is not possible. It is not planned for now.
- **System audio is not implemented.** Reason: macOS has no public way to capture system audio on older versions (ScreenCaptureKit and process taps need macOS 13/14 or later), so a virtual audio device such as BlackHole would have to be installed and a Multi-Output Device set up in Audio MIDI Setup by hand. What is missing for audio: reading that virtual device (for example through ffmpeg `-f avfoundation`) and sending it on port 1217 in the same 16-bit PCM format as the Windows/Linux builds, plus the user-side setup steps above. It is not planned for now.
- **There is no GUI on macOS; the server runs in Terminal.** No way to build a GUI for the old macOS version used here has been found yet. Configure it in `config.cfg`; logs appear in the Terminal window.
- **Why the macOS build is limited:** the author has little time to invest in macOS and has no real Mac to test on beyond a single old machine, so only the video path is supported and maintained.

## Status

Tested by the author on a single Mac running macOS 10.13: MJPEG, H.264 and auto resolution sync work. Everything else is untested. Please report issues.

