#!/bin/zsh
# Fetches CMake into .deps. Nothing is installed system-wide.
set -eu
cd "${0:A:h}/.."
pip=(python3 -m pip install --quiet --upgrade --only-binary :all: --no-deps)
$pip --target .deps/cmake cmake==4.5.1
xcrun metal --version >/dev/null 2>&1 || echo "Metal Toolchain is missing, run: xcodebuild -downloadComponent MetalToolchain"
