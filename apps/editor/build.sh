#!/bin/bash
# Build the embedded workbench from pinned source and signed release resources.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cache="$root/target/editor-cache"
mkdir -p "$cache"
cd "$cache"
[[ $(uname -sm) = "Darwin arm64" ]] || { echo 'qcode Editor requires Apple Silicon macOS.' >&2; exit 1; }
export PATH="$cache/cmake-tool/cmake/data/bin:$HOME/.cargo/bin:$cache/zig-aarch64-macos-0.17.1:$PATH"
export ZIG_GLOBAL_CACHE_DIR="$cache/zig-cache"
export VSCODE_SRC="$cache/vscode-1.151.0"
"$here/engine-deps.sh"
geometry="$root/crates/opencode-ui/src/qcode_wordmark/geometry.rs"
icon="$root/apps/desktop/assets/macos/QcodeIcon.icns"
inputs=$(shasum -a 256 "$here"/*.sh "$here/engine.patch" "$here"/src/* "$geometry" "$icon")
if [[ $(cat engine/.inputs 2>/dev/null || true) != "$inputs" ]]; then
    mkdir -p engine
    git -C rscode archive HEAD native port registry | tar xf - -C engine
    (cd engine && patch -p1 < "$here/engine.patch")
    src=engine/native/crates/app/src
    mkdir -p "$src/brand"
    cp "$geometry" "$src/brand/"
    iconutil --convert iconset --output "$cache/QcodeIcon.iconset" "$icon"
    cp "$cache/QcodeIcon.iconset/icon_128x128@2x.png" "$src/qcode.png"
    cp "$here"/src/*.rs "$src/"
    clang -O2 -fobjc-arc -mmacosx-version-min=13 -c "$here/src/host.m" -o "$src/host.o"
    echo "$inputs" >engine/.inputs
fi
(
    cd engine/native
    unset CARGO_TARGET_DIR RUSTC_WRAPPER
    export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
    export CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=symbols
    cargo +stable build --locked --release --lib -p app --features gpui_platform/runtime_shaders
)
archive=RSCode-1.151.0.6-darwin-arm64.zip
if [[ ! -f $archive ]]; then
    curl -fsSL --retry 2 "https://github.com/rokartur/rscode/releases/download/v1.151.0.6/$archive" -o "$archive.part"
    mv "$archive.part" "$archive"
fi
echo "c4923648e276e00bcb4942754e9f2ee3308082ee6b73511ddc4e9058403d2c67  $archive" | shasum -a 256 -c -
stage=$(mktemp -d "$cache/stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
ditto -xk "$archive" "$stage"
codesign --verify --deep --strict "$stage/RSCode.app"
assets="$stage/RSCode.app/Contents/Resources"
dest="$stage/editor/Contents"
mkdir -p "$dest/Frameworks" "$dest/Resources"
cp engine/native/target/release/libqcode_editor.dylib "$dest/Frameworks/"
codesign --force --sign - "$dest/Frameworks/libqcode_editor.dylib"
mv "$assets/app" "$assets/bun" "$dest/Resources/"
sed -i '' 's/"RSCode"/"qcode Editor"/g' "$dest/Resources/app/product.json"
cp "$here/NOTICES.md" "$dest/Resources/Editor-Notices.md"
if [[ -d ../editor ]]; then mv ../editor "$stage/old"; fi
mv "$stage/editor" ../editor
echo "Built $root/target/editor"
