# DevicesExtend server - Rust build

Rust rewrite of the Python server. Both builds use the same protocol and ports, so the Lumia / iOS / Android apps need no changes. Run only one build (Python **or** Rust) at a time, since they share ports 1212-1219.

## Layout

```
DevicesExtend/
├─ config.cfg        <- shared configuration for both builds
├─ python/           <- Python build
└─ rust/             <- Rust build
```

## Build and run

```
cd rust
cargo build --release
target\release\devicesextend-server.exe     (Windows)
./target/release/devicesextend-server       (Linux)
```

- Data lives next to the executable: `data/config.cfg`, `data/logs/` (`deviceextend.log`, kept across runs, max 15 MB; `devicesextend-crash.log`) and `data/cache/download/` (downloaded ffmpeg and driver packages, reused, do not delete). Older layouts with `config.cfg` or logs next to the executable are moved into `data/` on first run.
- `config.cfg` must be **next to the executable** (inside `data/`); the current and parent directories are not searched. If it is missing, it is created from the template embedded at build time (the same `config.cfg` as at the repo root, so build from the full tree). The `[app] Config: ...` log line shows the file in use. `DEVICESEXTEND_CONFIG` selects another file.
- `ffmpeg` lookup: next to the executable, then `tools/` next to it. If not found, **ffmpeg 5.1** (ffbinaries-prebuilt v5.1) is downloaded, then PATH is tried. Available for Windows 64-bit and Linux x86_64 / x86 / ARM64. Set a fixed path with `ffmpeg_path`; disable the download with `ffmpeg_auto_download = false`. A progress bar is always shown. Windows uses PowerShell; Linux uses curl/wget and unzip (or python3).
- Linux needs `ffmpeg` (with libx264), `xrandr`, and `parec` (package `pulseaudio-utils`) for audio. Building needs the X11 development libraries (`libxcb`).

## Python -> Rust

| Python | Rust | Notes |
|---|---|---|
| main.py | main.rs | one thread per server, restarted on panic |
| tools/setup.py, run.bat | (not needed) | Rust is precompiled, no venv/pip |
| tools/debug.py | debug.rs | `debug` in `[python]` |
| tools/streamcfg.py | streamcfg.rs | global variables instead of a temp JSON file |
| tools/session_ctl.py | session_ctl.rs | port 1218 |
| tools/discovery.py | discovery.rs | UDP 1219 |
| tools/monitor_server.py | monitor_server.rs + capture.rs + jpeg.rs + convert.rs | MJPEG 1212 |
| tools/h264_server.py | h264_server.rs | ffmpeg -> RTP -> reassembly -> AVCC |
| tools/audio_sv.py | audio_sv.rs | Windows: WASAPI loopback (cpal). Linux: `parec` |
| tools/mouse_sv.py / keyboard_sv.py / touch_sv.py | mouse_sv.rs / keyboard_sv.rs / touch_sv.rs | Win32 called directly (winapi.rs) |
| tools/*_linux.py / linux_common.py | *_linux.rs / linux_common.rs | X11 + XTest |
| tools/display_mode.py | display_mode.rs | automatic PC resolution (Windows) |
| tools/winpower.py | winpower.rs | keep the PC awake, disable power throttling |
| (display selection) | monitors.rs | shared |
| (command parsing) | protocol.rs | shared, tested |

## Differences from Python

- Scaling and I420 conversion are custom, split by rows across up to 4 threads (`scale_threads`). When the PC screen and cursor do not change, the previous I420 frame is resent.
- Screen capture runs on its own thread and keeps the newest frame, using a ring buffer to avoid reallocating 8 MB per frame.
- Windows captures with the `scrap` crate (DXGI Desktop Duplication). `output_idx` is an index into the display list.
- Linux captures with X11 `GetImage`.
- JPEG uses the pure-Rust `jpeg-encoder` crate; `jpeg.rs` can be switched to `turbojpeg` if it is not fast enough at 1080p.
- macOS: capture through `scrap` only (no mouse, keyboard, touch or audio). See the separate DevicesExtend-mac project.
- When the PC display is in portrait, the capture is rotated by `capture_rotation` (default `auto`; if the image is sideways or skewed, try `0`, `90`, `270`).
- Admin elevation uses `cmd /k`, so the log window stays open when the program stops or fails.

## Video encoder (NVENC / x264)

`encoder = auto` in `[h264_server]`: at startup `h264_nvenc` is test-run with the exact parameters that will be used; if that fails, `libx264` is used and the reason is printed (`[h264] h264_nvenc is not usable: ...`). If NVENC dies or produces no picture for 6 seconds while streaming, it switches to `libx264` (the connection is kept) and logs `h264_nvenc failed while streaming`. `encoder = x264` always uses the CPU. The ffmpeg 5.1 build downloaded for Linux has no NVENC.

## Virtual display (IddSampleDriver, Windows)

- `[monitor_server] output_idx`: `auto` (default) / `0` / `1,2,...`; see `config.cfg`. With a fixed index and no such display: `ERR: No display found for outputting video.`
- The virtual display is enabled only while a device is connected and disabled afterwards (also disabled at startup if it was left on). Needs Admin.
- `[virtual_display] idd_auto_install = ask|true|false`: asks the first time the driver is missing. It downloads the package into `tools/IddSampleDriver`, adds the driver certificate to the trust store with a hidden `certutil`, then installs the driver through SetupAPI. On failure it prints `ERR: An error occurred while installing IddSampleDriver` and offers retry or skip; skip sets the flag to `false`.
- The virtual display resolutions are in `C:\IddSampleDriver\option.txt` (include the device resolution).
- The Python build does not manage the virtual display.

## Graphical interface (Windows)

Two interfaces, chosen by folder (decided by `build.rs` at build time):

- `ui/` present (with `ui/index.html`) -> **HTML** interface in WebView2.
- `ui/` absent (renamed to `ui.bak`, as shipped) -> **native** interface (egui/eframe) in `src/native/`. To go back to HTML, rename `ui.bak` to `ui` and rebuild.
- Both share the core `src/uicore.rs` (state, commands, tray, restart) and the same JSON/command format. The default build compiles both library sets, so the first build is slower; `--no-default-features` gives a console build without a GUI.

Native interface:

- Tabs: Dashboard, Settings, Logs, About. There is no console window; logs are in the Logs tab and program questions (e.g. installing IddSampleDriver) appear as dialogs.
- The Dashboard shows the FFmpeg / Virtual Display Driver cards only while downloading or installing (or on error). After a download, "Ready" shows for 10 seconds and fades out.
- Settings write directly to `config.cfg` and apply on the next run (Auto-Install applies immediately). The `[section].key` names are shown only in Debug Mode.
- The X button hides to the system tray; left-click the tray icon to reopen, right-click to Quit.
- Light/dark is stored in `[gui] theme`.
- The native UI renders with **wgpu** (DirectX 12/Vulkan), so machines without a discrete GPU can run it through the Windows software renderer (WARP) if wgpu selects it. To use OpenGL, remove `eframe/wgpu` from the `gui` feature in `Cargo.toml` and enable `glow`.
- Console mode: `devicesextend-server.exe --console`. No GUI at all: `cargo build --release --no-default-features`.
- Icons: `icon.ico` (embedded in the exe), `assets/app_128.png` (About) and `assets/app_128.rgba` (window/tray icon).

HTML interface (`ui/index.html` + `ui/app.js`, embedded in the exe): runs in WebView2 (crates `wry` + `tao`), which needs the Microsoft Edge WebView2 Runtime. It receives data through `window.__de.push({...})` and sends commands through `window.ipc.postMessage("command\targ")`. WebView2 runs with the GPU disabled to avoid the CPU-heavy SwiftShader renderer; enable it with `[gui] hardware_acceleration = true`.

Lower CPU use: the backend only pushes what changed to the UI. ffmpeg runs at Below normal priority so the UI stays smooth while streaming (`[h264_server] ffmpeg_priority = normal` to change).

## First-run setup

While `[gui] setup_done = false` (default), the native UI shows a setup wizard (`src/native/setup.rs`) instead of the main window, and the **backend does not run** until Finish is clicked.

- Four steps: Welcome, Themes (System / Light / Dark, stored in `[gui] theme`), Terms, Components.
- The terms are loaded from GitHub (`docs/Terms_of_Use.md`, `LICENSE`) with curl (PowerShell as fallback); a copy is cached in `data/cache/download/` for offline viewing. Until they load, the agreement cannot be ticked.
- Finish writes `[h264_server] ffmpeg_auto_download`, `[virtual_display] idd_auto_install`, `[gui] theme` and `[gui] setup_done = true`, reloads the config, then starts the backend.
- An unticked component is not downloaded; install it later in Settings > Add-ons (Install only, no uninstall). To see the wizard again, set `setup_done = false`.

## Connection security

PIN + approval on the computer (Allow / Always allow / Deny, shown on the Dashboard). The client protocol is in `SECURITY.md`. Configure it in `[security]` of `config.cfg` and in Settings. The Python build has a console version of the same protocol.

## Tests

Unit tests cover: `config.cfg` parsing, mouse/keyboard/touch commands, TCP line splitting, coordinate mapping, scaling, BGRA->I420, cursor drawing, RTP reassembly (single/STAP-A/FU-A/lost packets), the drop-old-frames queue, frame size calculation, display mode selection, X11 key table, `xrandr` lines, the security handshake and the connected-device list.

Not verified on real hardware here: screen capture, ffmpeg, audio, Win32 input, touch. Please test on Windows and report problems.

## Crashes

Every panic is written to `devicesextend-crash.log` next to the executable (and printed). Include it when reporting a bug.

## Executable icon

Put `icon.ico` (ideally containing 16/32/48/256 sizes) next to `Cargo.toml` and run `cargo build --release`. Without it the exe uses the default icon. If Windows still shows an old icon, that is the Explorer icon cache: rename the exe or restart Explorer.
