use std::io::Read as _;
use std::path::{Path, PathBuf};

use opencode_plugin_runtime::watcher::confine_path;

use super::Document;

// Rune's editable layout shapes the whole buffer. The virtualized viewer remains available
// for large documents.
const MAX_BYTES: usize = 512 * 1024;

pub(super) enum SaveError {
    Changed,
    Io(String),
}

fn checked_path(doc: &Document) -> Result<PathBuf, String> {
    let (root, path) = confine_path(&doc.root, &doc.path, true)?;
    // Windows canonicalize adds the verbatim drive prefix. The pinned root uses DOS spelling.
    #[cfg(windows)]
    let root = root
        .to_str()
        .map(|s| Path::new(s.strip_prefix(r"\\?\").unwrap_or(s)))
        .ok_or_else(|| "Cannot read the workspace path.".to_owned())?;
    if root != Path::new(&doc.root) {
        return Err("The workspace folder has moved.".into());
    }
    Ok(path)
}

fn read(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Choose a regular text file.".into());
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(
            "This file exceeds the editor’s 512 KiB limit. Open Preview to read it.".into(),
        );
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("This file exceeds the editor’s 512 KiB limit.".into());
    }
    if bytes.contains(&0) {
        return Err("This file contains binary data.".into());
    }
    String::from_utf8(bytes).map_err(|_| "This file uses an encoding other than UTF-8.".into())
}

pub(super) fn load(doc: &Document) -> Result<(PathBuf, String, bool), String> {
    let path = checked_path(doc)?;
    let text = read(&path)?;
    let crlf =
        text.contains("\r\n") && text.match_indices("\r\n").count() == text.matches('\n').count();
    let text = if crlf {
        text.replace("\r\n", "\n")
    } else {
        text
    };
    Ok((path, text, crlf))
}

pub(super) fn save(
    doc: &Document,
    target: &Path,
    baseline: &str,
    snapshot: &str,
    crlf: bool,
) -> Result<(), SaveError> {
    let encode = |text: &str| {
        if crlf {
            text.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            text.to_owned()
        }
    };
    let bytes = encode(snapshot);
    if bytes.len() > MAX_BYTES {
        return Err(SaveError::Io(
            "Save requires a file of 512 KiB or less.".into(),
        ));
    }
    let baseline = encode(baseline);
    let mut changed = false;
    let result = crate::plugin_host::services::workspace::write_confined_atomic_checked(
        &doc.root,
        &doc.path,
        bytes.as_bytes(),
        false,
        |path| {
            if path != target
                || checked_path(doc).as_deref() != Ok(target)
                || read(path).as_deref() != Ok(baseline.as_str())
            {
                changed = true;
                return Err("The file changed on disk.".into());
            }
            Ok(())
        },
    );
    result.map_err(|e| {
        if changed || checked_path(doc).as_deref() != Ok(target) {
            SaveError::Changed
        } else {
            SaveError::Io(e)
        }
    })
}
