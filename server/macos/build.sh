#!/bin/bash
# Build DevicesExtend-mac. Output: ./DevicesExtend-mac (command-line binary)
set -e
cd "$(dirname "$0")/rust"
# rustup installs cargo in ~/.cargo/bin, which may not be in PATH yet
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust (cargo) is not installed. Install it with:"
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  echo "then run ./build.sh again (a new Terminal window may be needed)."
  exit 1
fi
cargo build --release
cp target/release/devicesextend-mac ../DevicesExtend-mac
chmod +x ../DevicesExtend-mac
echo "Done: $(cd .. && pwd)/DevicesExtend-mac"
