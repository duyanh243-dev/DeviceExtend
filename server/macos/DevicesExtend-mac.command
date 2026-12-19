#!/bin/bash
# Double-click in Finder: opens Terminal and runs the server.
cd "$(dirname "$0")"
if [ ! -x ./DevicesExtend-mac ]; then
  echo "DevicesExtend-mac is not built yet. Run ./build.sh first."
  read -n 1 -s -r -p "Press any key to close..."
  exit 1
fi
./DevicesExtend-mac
echo
read -n 1 -s -r -p "Server stopped. Press any key to close..."
