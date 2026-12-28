# qcode Editor

Desktop owns the window and event loop. On first use, [the Rune host](../desktop/src/workspace/system/editor.rs) loads a GPUI library that attaches the workbench to the same window. [host.m](src/host.m) handles view placement, transitions and focus. [embedded.rs](src/embedded.rs) connects the two runtimes. The standalone qcode-ide checkout is deprecated and no longer needed.

## Preview

Use an Apple Silicon Mac with macOS 15 or later, Command Line Tools, Git, CMake, the repository Rust toolchain and current stable Rust via rustup. From the repository root run

```sh
apps/editor/build.sh
cargo run -p opencode-desktop -- --fixture apps/desktop/assets/fixture.json
```

The first build downloads pinned RSCode, VS Code and Zig sources or tools. It verifies the upstream archive and app signature before extracting the extension host and resources. [engine.patch](engine.patch) applies to the pinned native source. Change the tracked patch or files under src, rebuild and restart Desktop. Generated files in target/editor-cache and target/editor are local build output. See [notices](NOTICES.md) before changing these dependencies.

Both renderers use [the same switcher dimensions](../desktop/src/shell/view/switcher.rs), Desktop zoom and Inter. Reserve the switcher’s space in each toolbar and keep its position fixed during the crossfade.

Use **Editor** at the right of the title bar or **⌥⌘A**. Check opening a local folder, editing a file, returning to the session, and switching back with the same selection and unsaved buffer. Check the empty editor and a theme with a different background, including with Reduce Motion enabled.

## Branding

Desktop and Editor share [the wordmark grid](../../crates/opencode-ui/src/qcode_wordmark/geometry.rs). The [macOS catalog and icon](../desktop/assets/macos) are the compiled exports from qcode Desktop 1.5.2. Keep both together when updating [QcodeIcon.icon](../desktop/assets/QcodeIcon.icon). Reserve the app icon for Finder and the Dock. Use the dotted wordmark by itself in the empty editor and text in the title bar. Keep all app icons out of the workbench, including tabs, menus and tooltips.

## Release

Build the matching Darwin ARM64 binary in the sibling qcode repository or set QCODE_CLI_BINARY to its absolute path. From the Desktop repository root run `apps/desktop/scripts/release-qcode.sh`. It rebuilds Editor, signs the app ad hoc, checks the embedded CLI and icons, and writes the app, disk image and SHA-256 file under target/qcode-release without installing anything. The disk image is not notarized.
