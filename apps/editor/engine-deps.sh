#!/bin/sh
# Sources and Zig version used by RSCode 1.151.0.6. Cache everything in the build tree.
set -eu
# Run from target/editor-cache.
if [ ! -d rscode ]; then
    git clone --depth 1 --branch v1.151.0.6 https://github.com/rokartur/rscode.git rscode
fi
[ "$(git -C rscode rev-parse HEAD)" = 408c9e284dbfa3ce12127391db5fb3cbb55e3b5d ] || { echo 'Unexpected editor revision.' >&2; exit 1; }
command -v cmake >/dev/null || { echo 'Install CMake to build the native RSCode workbench.' >&2; exit 1; }
if [ ! -d vscode-1.151.0 ]; then
    git clone --depth 1 --branch 1.151.0 https://github.com/microsoft/vscode.git vscode-1.151.0
fi
[ "$(git -C vscode-1.151.0 rev-parse HEAD)" = b0a88f1ae0e77a6c2f8c67a67ff4f514ab307a97 ] || { echo 'Unexpected VS Code revision.' >&2; exit 1; }
zig=zig-aarch64-macos-0.17.1
if [ ! -x "$zig/zig" ]; then
    curl -fsSL --retry 2 -o "$zig.tar.xz" "https://ziglang.org/download/0.17.1/$zig.tar.xz"
    echo "75f1bc7a1e9852f17ec9a0c1895f767c4ec56d46bc8a834920eece1d0359dd8d  $zig.tar.xz" | shasum -a 256 -c -
    tar xf "$zig.tar.xz"
fi
ZIG_GLOBAL_CACHE_DIR="$PWD/zig-cache" ./rscode/port/tools/build/fetch-ghostty-zig-packages

# Rune also uses AccessKit. Give GPUI's Objective-C classes process-unique
# names, keeping the two adapters and their Rust objects independent.
crate=accesskit_macos-0.27.3
archive="${CARGO_HOME:-$HOME/.cargo}/registry/cache/index.crates.io-1949cf8c6b5b557f/$crate.crate"
if [ ! -f "$archive" ]; then
    archive="$PWD/$crate.crate"
    [ -f "$archive" ] || curl -fsSL --retry 2 -o "$archive" "https://static.crates.io/crates/accesskit_macos/$crate.crate"
fi
echo "1b39619ee890fc2143aea1eb3463c27a7bbf345c8d26d3e95ccb7493f1fa70e8  $archive" | shasum -a 256 -c -
if [ ! -f "$crate/.namespaced" ]; then
    tar xf "$archive"
    sed -i '' 's/"AccessKit/"QcodeEditorAccessKit/g' "$crate/src/node.rs" "$crate/src/subclass.rs"
    touch "$crate/.namespaced"
fi
