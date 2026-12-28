use config::{
    json::{self, ParseOptions, Segment},
    json_edit::{FormattingOptions, apply_edits, set_property},
    service::write_user_data_file,
};
use serde_json::Value;
use std::{fs, io, path::Path};

const KEY: &str = "workbench.colorTheme";

/// Apply Desktop's theme within its own portable profile. Scope the managed colors
/// to the two base themes so an explicit editor theme choice still works.
pub fn desktop(data: &Path, palette: &Value) -> io::Result<()> {
    let settings = data.join("user-data/User/settings.json");
    let mut current = match fs::read_to_string(&settings) {
        Ok(contents) => contents,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            serde_json::to_string_pretty(&serde_json::json!({
                "workbench.startupEditor": "none",
                "workbench.iconTheme": "vs-seti",
                "workbench.tree.indent": 12,
                "workbench.editor.tabSizing": "shrink",
                "window.commandCenter": false,
                "window.title": "${activeEditorShort}${separator}${rootName}",
                "editor.fontFamily": "IBM Plex Mono, Menlo, monospace",
                "editor.fontSize": 13,
                "editor.lineHeight": 21,
                "editor.minimap.enabled": false,
                "editor.padding.top": 8,
                "terminal.integrated.fontSize": 13,
                "update.mode": "none"
            }))?
        }
        Err(err) => return Err(err),
    };
    let mut errors = Vec::new();
    let Some(parsed) = json::parse(&current, &mut errors, ParseOptions::default()) else {
        return Ok(());
    };
    // Let the user repair invalid JSONC in the editor.
    if !errors.is_empty() || !parsed.is_object() {
        return Ok(());
    }
    let theme = if palette["dark"] == true {
        "Dark Modern"
    } else {
        "Light Modern"
    };
    if !matches!(
        parsed[KEY].as_str(),
        None | Some("Light Modern" | "Dark Modern")
    ) {
        return Ok(());
    }
    let options = FormattingOptions {
        tab_size: 2,
        insert_spaces: true,
        eol: if current.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
        .into(),
    };
    let mut changed = false;
    let scope = format!("[{theme}]");
    for (key, value) in [
        (KEY, &Value::from(theme)),
        ("workbench.colorCustomizations", &palette["colors"]),
        ("editor.tokenColorCustomizations", &palette["tokens"]),
    ] {
        let mut path = vec![Segment::Key(key.into())];
        let mut existing = &parsed[key];
        if key != KEY {
            path.push(Segment::Key(scope.clone()));
            existing = &existing[&scope];
        }
        if existing != value {
            let edits = set_property(&current, &path, Some(value), &options);
            current = apply_edits(&current, &edits);
            changed = true;
        }
    }
    if changed {
        write_user_data_file(&settings, current.as_bytes())?;
    }
    Ok(())
}
