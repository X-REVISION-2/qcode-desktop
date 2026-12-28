#!/usr/bin/env bash
# Installs a build as "qcode Desktop.app" in ~/Applications and relaunches it without the window
# blinking (the repo's scripts/mac-app). Pass app arguments after the binary path:
#   apps/desktop/scripts/bundle.sh target/release/opencode-desktop --live
#   MAC_APP_FLAGS="--wait-idle 20" apps/desktop/scripts/bundle.sh ...   (unattended rebuilds)
set -euo pipefail
cd "$(dirname "$0")/.."
BIN=${1:-../../target/release/opencode-desktop}
shift || true
test -x "$BIN" || { echo "no binary at $BIN (build with: cargo build --release -p opencode-desktop)" >&2; exit 1; }
BUNDLE_ID=${OPENCODE_RUNE_BUNDLE_ID:-anomaly.opencode-rune.dev}
if [[ $(uname -m) == arm64 ]]; then
  # Stage with Rune's usual plist, then let mac-app atomically install the signed bundle.
  stage=$(mktemp -d "${TMPDIR:-/tmp}/qcode-desktop.XXXXXX")
  trap 'rm -rf "$stage"' EXIT
  app="$stage/qcode Desktop.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$BIN" "$app/Contents/MacOS/opencode-desktop"
  cp assets/macos/Assets.car assets/macos/QcodeIcon.icns "$app/Contents/Resources/"
  plutil -create xml1 "$app/Contents/Info.plist"
  plist="$app/Contents/Info.plist"
  plutil -insert CFBundleName -string "qcode Desktop" "$plist"
  plutil -insert CFBundleDisplayName -string "qcode Desktop" "$plist"
  plutil -insert CFBundleIdentifier -string "$BUNDLE_ID" "$plist"
  plutil -insert CFBundleExecutable -string opencode-desktop "$plist"
  plutil -insert CFBundleIconFile -string QcodeIcon "$plist"
  plutil -insert CFBundleIconName -string QcodeIcon "$plist"
  plutil -insert CFBundlePackageType -string APPL "$plist"
  plutil -insert CFBundleShortVersionString -string 0.0.1 "$plist"
  plutil -insert LSMinimumSystemVersion -string 13.0 "$plist"
  plutil -insert NSHighResolutionCapable -bool YES "$plist"
  scripts/editor-helper.sh "$app/Contents"
  codesign --force --sign "${MAC_APP_SIGN:--}" "$app"
  codesign --verify --deep --strict "$app"
  if [[ -n "${QCODE_STAGE_DIR:-}" ]]; then
    mkdir -p "$QCODE_STAGE_DIR"
    mv "$app" "$QCODE_STAGE_DIR/"
    exit 0
  fi
  # shellcheck disable=SC2086
  ../../scripts/mac-app --name "qcode Desktop" --id "$BUNDLE_ID" --exe opencode-desktop \
    --bundle "$app" ${MAC_APP_FLAGS:-} -- "$@"
  exit
fi
# shellcheck disable=SC2086
exec ../../scripts/mac-app --name "qcode Desktop" --id "$BUNDLE_ID" --exe opencode-desktop \
  --bin "$BIN" --icon assets/macos/QcodeIcon.icns ${MAC_APP_FLAGS:-} -- "$@"
