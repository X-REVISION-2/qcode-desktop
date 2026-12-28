//! Load qcode Editor on first use. Rune owns the window and the event loop.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::{App, status_toast};
use opencode_ui::palette::{Pal, flat};
use rune::Tx;
use serde_json::{Value, json};

struct Editor {
    library: PathBuf,
    resources: PathBuf,
}

fn editor() -> Option<&'static Editor> {
    static EDITOR: OnceLock<Option<Editor>> = OnceLock::new();
    EDITOR
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let parent = exe.parent()?;
            let (contents, assets) = if parent.ends_with("Contents/MacOS") {
                (parent.parent()?.to_owned(), "Resources")
            } else {
                // Only a development binary looks outside its bundle.
                (
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../target/editor/Contents"),
                    "Resources",
                )
            };
            let library = contents.join("Frameworks/libqcode_editor.dylib");
            let resources = contents.join(assets);
            (library.is_file()
                && resources.join("app/product.json").is_file()
                && resources.join("bun").is_file())
            .then_some(Editor { library, resources })
        })
        .as_ref()
}

pub(crate) fn available() -> bool {
    editor().is_some()
}

pub(crate) fn open(s: &mut App, _: &mut Tx) {
    let Some(editor) = editor() else {
        status_toast::fail(
            s,
            "Editor unavailable",
            "Build qcode Editor and restart qcode Desktop.",
        );
        return;
    };
    let dir = s.composer_directory();
    let folder = if s.can_reveal_outside() && Path::new(&dir).is_absolute() && dir != "/" {
        opencode_feature_open_in::pinned_open_in_root(&dir, Some(&s.home))
    } else {
        None
    };
    let request = json!({
        "resources": editor.resources,
        "folder": folder,
        "zoom": s.effective_zoom(),
        "caption": crate::view::chrome().caption_w,
        "palette": palette(&crate::palette::pal(s.plugins.dark.get())),
        "reduced": *s.appearance_state.reduced_motion,
    });
    if let Err(error) = platform::show(&editor.library, request) {
        status_toast::fail(s, "Couldn’t open qcode Editor", error);
    }
}

#[allow(unsafe_code)]
mod platform {
    use super::*;
    use std::ffi::{CString, c_char};

    type Show = unsafe extern "C" fn(*const c_char) -> i32;

    fn load(library: &Path) -> Option<Show> {
        let path = CString::new(library.as_os_str().as_encoded_bytes()).ok()?;
        // SAFETY: Load only the paired library. Its AppKit classes and GPUI
        // callbacks stay registered for the entire lifetime of the process.
        unsafe {
            let module = libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if module.is_null() {
                return None;
            }
            let entry = libc::dlsym(module, c"qcode_editor_show".as_ptr());
            if entry.is_null() {
                return None;
            }
            Some(std::mem::transmute::<*mut libc::c_void, Show>(entry))
        }
    }

    pub(super) fn show(library: &Path, request: Value) -> Result<(), &'static str> {
        static SHOW: OnceLock<Option<Show>> = OnceLock::new();
        let show = SHOW
            .get_or_init(|| load(library))
            .ok_or("Unable to load the editor library.")?;
        let message = CString::new(request.to_string()).map_err(|_| "Invalid editor request.")?;
        // SAFETY: The title bar and shortcut run on the main thread. The
        // editor copies the request before this synchronous call returns.
        match unsafe { show(message.as_ptr()) } {
            0 => Ok(()),
            _ => Err("Unable to open the editor workspace. See the Desktop log for details."),
        }
    }
}

// VS Code color IDs used by the native RSCode workbench. Flatten translucent
// surfaces against their actual backdrop, leaving hover and selection as tints.
fn palette(p: &Pal) -> Value {
    let mut colors = serde_json::Map::new();
    let mut paint = |color: rune::Color, roles: &[&str]| {
        for role in roles {
            colors.insert((*role).into(), Value::String(color.hex()));
        }
    };
    paint(
        p.bg_deep,
        &[
            "modernUI.shellBackground",
            "modernUI.inactiveShellBackground",
            "titleBar.activeBackground",
            "titleBar.inactiveBackground",
            "sideBar.background",
            "sideBarSectionHeader.background",
            "activityBar.background",
            "editorGroupHeader.tabsBackground",
            "tab.inactiveBackground",
            "statusBar.background",
            "statusBar.noFolderBackground",
        ],
    );
    paint(
        p.bg_base,
        &[
            "editor.background",
            "editorGutter.background",
            "editorGroup.emptyBackground",
            "tab.activeBackground",
            "panel.background",
            "terminal.background",
            "editorWidget.background",
        ],
    );
    paint(
        flat(p.layer1, p.bg_deep),
        &[
            "input.background",
            "dropdown.background",
            "quickInput.background",
        ],
    );
    paint(
        flat(p.row_active, p.bg_deep),
        &[
            "toolbar.activeBackground",
            "list.activeSelectionBackground",
            "list.inactiveSelectionBackground",
        ],
    );
    paint(
        p.text,
        &[
            "foreground",
            "editor.foreground",
            "titleBar.activeForeground",
            "input.foreground",
            "tab.activeForeground",
            "sideBar.foreground",
            "sideBarTitle.foreground",
            "sideBarSectionHeader.foreground",
            "panelTitle.activeForeground",
            "terminal.foreground",
            "activityBar.foreground",
            "list.activeSelectionForeground",
            "list.inactiveSelectionForeground",
            "editorLineNumber.activeForeground",
        ],
    );
    paint(
        p.muted,
        &[
            "descriptionForeground",
            "tab.inactiveForeground",
            "activityBar.inactiveForeground",
            "statusBar.foreground",
            "statusBar.noFolderForeground",
            "titleBar.inactiveForeground",
            "panelTitle.inactiveForeground",
            "icon.foreground",
        ],
    );
    paint(
        p.faint,
        &["editorLineNumber.foreground", "input.placeholderForeground"],
    );
    paint(
        p.border_muted,
        &[
            "tab.border",
            "editorGroupHeader.tabsBorder",
            "panel.border",
            "sideBar.border",
            "activityBar.border",
            "titleBar.border",
            "statusBar.border",
            "editorGroup.border",
            "input.border",
        ],
    );
    paint(
        p.hover,
        &[
            "list.hoverBackground",
            "toolbar.hoverBackground",
            "editor.lineHighlightBackground",
            "tab.hoverBackground",
        ],
    );
    paint(
        p.accent,
        &[
            "activityBar.activeBorder",
            "tab.activeBorderTop",
            "panelTitle.activeBorder",
            "editorCursor.foreground",
            "textLink.foreground",
        ],
    );
    paint(p.accent, &["focusBorder", "list.focusOutline"]);
    paint(
        p.selection,
        &["editor.selectionBackground", "terminal.selectionBackground"],
    );
    paint(
        p.success,
        &[
            "gitDecoration.addedResourceForeground",
            "editorGutter.addedBackground",
        ],
    );
    paint(
        p.warning,
        &[
            "gitDecoration.modifiedResourceForeground",
            "editorGutter.modifiedBackground",
        ],
    );
    paint(
        p.danger,
        &[
            "gitDecoration.deletedResourceForeground",
            "editorGutter.deletedBackground",
        ],
    );
    let c = &p.syntax;
    json!({
        "dark": p.dark,
        "colors": colors,
        "tokens": {
            "comments": c.comment.hex(), "strings": c.string.hex(), "keywords": c.keyword.hex(),
            "numbers": c.constant.hex(), "types": c.ty.hex(), "functions": c.primitive.hex(), "variables": c.variable.hex()
        }
    })
}
