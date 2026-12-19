# Python server

Full Python build of the DevicesExtend server. Run `main.py`; `config.cfg` sits next to it (same file as the Rust build). Each `[section]` maps to one Python file and each key name to a variable name.

- A missing file or key falls back to the default value in the code. `DEVICESEXTEND_CONFIG=<path>` selects another file.
- `setup.py` edits only the line it changes, so comments in `config.cfg` are preserved.
- `capture_rotation` and the `[rust]` section are Rust-only.
- If ffmpeg is missing, `main.py` checks right after the pip step (`tools/ffmpeg_get.py`) and downloads ffmpeg 5.1 into `tools/` using only the standard library. Keys: `ffmpeg_auto_download`, `ffmpeg_url`. The progress bar is always shown.
- `h264_server.py` supports NVENC with automatic fallback to libx264 (keys `encoder`, `nvenc_preset`, `nvenc_tune`, `nvenc_profile`), like the Rust build.

## Connection security

PIN (HMAC-SHA256) and device approval on the console, using the same protocol as the Rust build. Configure it in the `[security]` section of `config.cfg` (`enabled`, `pin`, `approve_timeout`, `trusted_devices`). Connections from this machine (127.0.0.1) are always allowed.
