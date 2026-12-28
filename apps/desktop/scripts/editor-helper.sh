#!/usr/bin/env bash
# Install the native editor before signing the containing Desktop application.
set -euo pipefail
contents=${1:?usage: editor-helper.sh APP/Contents}
root=$(cd "$(dirname "$0")/../../.." && pwd)
source_contents="$root/target/editor/Contents"
library=libqcode_editor.dylib
if [[ ! -f "$source_contents/Frameworks/$library" ]]; then
  "$root/apps/editor/build.sh"
fi
codesign --verify --strict "$source_contents/Frameworks/$library"
mkdir -p "$contents/Frameworks" "$contents/Resources"
cp "$source_contents/Frameworks/$library" "$contents/Frameworks/"
ditto "$source_contents/Resources" "$contents/Resources"
# Cargo uses its absolute output path as the library ID. Keep the bundle relocatable.
install_name_tool -id "@rpath/$library" "$contents/Frameworks/$library"
codesign --force --sign "${MAC_APP_SIGN:--}" "$contents/Frameworks/$library"
