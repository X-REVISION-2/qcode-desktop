#!/usr/bin/env bash
# Build the paired, ad hoc signed Apple Silicon release without installing it.
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$root"
export PATH="$HOME/.cargo/bin:$PATH"
[[ $(uname -sm) = 'Darwin arm64' ]] || { echo 'Use an Apple Silicon Mac for this build.' >&2; exit 1; }
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' apps/desktop/Cargo.toml | head -1)
export QCODE_CLI_BINARY=${QCODE_CLI_BINARY:-"$root/../qcode/packaging/qcode/dist/darwin-arm64/bin/qcode-native"}
[[ -x "$QCODE_CLI_BINARY" && $("$QCODE_CLI_BINARY" --version) = "qcode v$version" ]] || {
  echo "Set QCODE_CLI_BINARY to the Darwin ARM64 qcode $version executable." >&2
  exit 1
}
[[ $(lipo -archs "$QCODE_CLI_BINARY") = arm64 ]]
export OPENCODE_RUNE_VERSION="$version" OPENCODE_RUNE_BUILD_CHANNEL=stable
export OPENCODE_RUNE_WINDOW_TITLE="qcode Desktop" OPENCODE_RUNE_APP_NAME="qcode Desktop"
export OPENCODE_RUNE_BUNDLE_ID=com.xrevision2.qcode.native OPENCODE_RUNE_URL_SCHEME=qcode-native
export OPENCODE_RUNE_PROFILE=release-quick OPENCODE_RUNE_PGO_USE=0
export OPENCODE_RUNE_LINK_ORDER=0 OPENCODE_RUNE_COMPACT_UNWIND=0 CARGO_PROFILE_RELEASE_QUICK_DEBUG=0
unset OPENCODE_RUNE_ICON OPENCODE_RUNE_TARGET OPENCODE_RUNE_SKIP_CARGO_BUILD
out="$root/target/qcode-release"
mkdir -p "$out"
stage=$(mktemp -d "$out/stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
apps/editor/build.sh
apps/desktop/scripts/build-app.sh "$out"
app="$out/qcode Desktop.app"
codesign --verify --strict --deep "$app"
cmp "$QCODE_CLI_BINARY" "$app/Contents/Resources/opencode-cli"
for asset in Assets.car QcodeIcon.icns; do
  cmp "apps/desktop/assets/macos/$asset" "$app/Contents/Resources/$asset"
done
test -f "$app/Contents/Frameworks/libqcode_editor.dylib"
ditto "$app" "$stage/qcode Desktop.app"
ln -s /Applications "$stage/Applications"
name="qcode-desktop-v$version-macos-arm64.dmg"
hdiutil create -volname 'qcode Desktop' -srcfolder "$stage" -format UDZO "$stage.dmg"
hdiutil verify "$stage.dmg"
mv "$stage.dmg" "$out/$name"
(cd "$out" && shasum -a 256 "$name" > "$name.sha256" && shasum -a 256 -c "$name.sha256")
