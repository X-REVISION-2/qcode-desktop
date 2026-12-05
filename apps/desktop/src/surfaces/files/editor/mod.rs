//! Editable local documents in the existing Files tabs.

#[cfg(not(target_arch = "wasm32"))]
mod disk;
mod input;
mod view;

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use opencode_kernel::Slot;
use rune::{El, TextEdit, Tx};
use session_view::palette::Pal;

use crate::App;

pub(super) static EDITORS: Slot<Editors> = Slot::new();

#[derive(Default)]
pub(super) struct Editors(HashMap<Document, Editor>, TextEdit);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Document {
    root: String,
    path: String,
}

impl Document {
    fn for_tab(app: &App, sid: &str, path: &str) -> Option<Self> {
        if !app.can_write()
            || !app.can_reveal_outside()
            || crate::files::data::is_outside(path)
            || path.trim() != path
        {
            return None;
        }
        let directory = crate::files::links::link_directory(app, sid);
        Some(Self {
            root: app.pinned_local_root(&directory)?,
            path: path.to_owned(),
        })
    }

    fn key(&self) -> String {
        let mut hash = std::hash::DefaultHasher::new();
        self.hash(&mut hash);
        format!("workspace-editor-{:016x}", hash.finish())
    }
}

#[derive(Hash)]
enum Editor {
    Loading,
    Failed(String),
    Editing(Box<Buffer>),
}

#[derive(Hash)]
struct Buffer {
    edit: TextEdit,
    baseline: Arc<str>,
    target: PathBuf,
    crlf: bool,
    save: Save,
    tools: Tools,
    height: u32,
}

#[derive(Hash)]
enum Save {
    Ready,
    Saving,
    Failed(String),
    ChangedOnDisk,
    ConfirmReload,
    ConfirmPreview,
    Reloading,
    ReloadFailed(String),
}

#[derive(Default, Hash)]
enum Tools {
    #[default]
    Closed,
    Find {
        query: TextEdit,
        replacement: Option<TextEdit>,
    },
    GoToLine(TextEdit),
}

impl Buffer {
    fn dirty(&self) -> bool {
        self.edit.text != *self.baseline
    }

    fn can_save(&self) -> bool {
        self.dirty() && matches!(self.save, Save::Ready | Save::Failed(_))
    }
}

fn buffer<'a>(app: &'a mut App, doc: &Document) -> &'a mut Buffer {
    let Some(Editor::Editing(buffer)) = app.kernel.slots.get_mut(&EDITORS).0.get_mut(doc) else {
        unreachable!("input handlers are mounted only for an open editor");
    };
    buffer
}

pub(crate) fn unsaved(app: &App, sid: &str, path: &str) -> bool {
    let Some(doc) = Document::for_tab(app, sid, path) else {
        return false;
    };
    matches!(app.kernel.slots.get(&EDITORS).0.get(&doc), Some(Editor::Editing(b)) if b.dirty())
}

pub(crate) fn tab_closed(app: &mut App, sid: &str, path: &str) {
    let Some(doc) = Document::for_tab(app, sid, path) else {
        return;
    };
    let editors = &mut app.kernel.slots.get_mut(&EDITORS).0;
    match editors.get(&doc) {
        Some(Editor::Editing(b))
            if b.dirty() || matches!(b.save, Save::Saving | Save::Reloading) =>
        {
            crate::status_toast::say(
                app,
                "Unsaved file edits kept",
                "Reopen the file to continue editing.",
            );
        }
        Some(Editor::Loading) | None => {}
        _ => {
            editors.remove(&doc);
        }
    }
}

pub(crate) fn version(app: &App, sid: &str, path: &str, h: &mut impl Hasher) {
    if let Some(doc) = Document::for_tab(app, sid, path) {
        app.kernel.slots.get(&EDITORS).0.get(&doc).hash(h);
    }
}

pub(crate) fn view(app: &App, p: &Pal, sid: &str, path: &str) -> Option<El> {
    let doc = Document::for_tab(app, sid, path)?;
    let content = match app.kernel.slots.get(&EDITORS).0.get(&doc)? {
        Editor::Editing(b) => view::editor(p, sid, doc, b),
        Editor::Loading => view::loading(p, &doc),
        Editor::Failed(error) => view::load_error(p, sid, doc, error),
    };
    Some(content)
}

pub(crate) fn button(app: &App, p: &Pal, sid: &str, path: &str) -> Option<El> {
    Some(view::edit_button(
        p,
        sid,
        Document::for_tab(app, sid, path)?,
    ))
}

fn open(app: &mut App, sid: &str, doc: &Document, tx: &mut Tx) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if Document::for_tab(app, sid, &doc.path).as_ref() != Some(doc) {
            return;
        }
        if matches!(
            app.kernel.slots.get(&EDITORS).0.get(doc),
            Some(Editor::Loading | Editor::Editing(_))
        ) {
            return;
        }
        let start = app
            .kernel
            .slots
            .get(&crate::files::FILES)
            .sessions
            .get(sid)
            .and_then(|ws| ws.docs.get(&doc.path))
            .and_then(|d| d.selection())
            .map_or(1, |s| s.ordered().0 as usize);
        app.promote_preview_tab(&crate::files::data::file_tab_key(&doc.path));
        load(app, doc.clone(), start, tx);
        tx.focus_when_shown(view::code_input(doc), false);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (app, sid, doc, tx);
}

#[cfg(not(target_arch = "wasm32"))]
fn load(app: &mut App, doc: Document, line: usize, tx: &mut Tx) {
    app.kernel
        .slots
        .get_mut(&EDITORS)
        .0
        .insert(doc.clone(), Editor::Loading);
    let deliver = app.deliverer();
    crate::plugin_host::tasks::run(move || {
        let result = disk::load(&doc);
        deliver(Box::new(move |app, tx| {
            let editors = &mut app.kernel.slots.get_mut(&EDITORS).0;
            if !matches!(editors.get(&doc), Some(Editor::Loading)) {
                return;
            }
            let state = match result {
                Ok((target, text, crlf)) => {
                    let mut edit = TextEdit::new(text.clone());
                    let offset = input::line_offset(&text, line);
                    edit.set_selection(offset, offset);
                    input::reveal(&edit, &doc, tx);
                    Editor::Editing(Box::new(Buffer {
                        edit,
                        baseline: Arc::from(text),
                        target,
                        crlf,
                        save: Save::Ready,
                        tools: Tools::Closed,
                        height: 80,
                    }))
                }
                Err(error) => Editor::Failed(error),
            };
            editors.insert(doc, state);
            tx.instant();
        }));
    });
    tx.instant();
}

fn save(app: &mut App, sid: &str, doc: &Document, tx: &mut Tx) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if Document::for_tab(app, sid, &doc.path).as_ref() != Some(doc) {
            return;
        }
        let b = buffer(app, doc);
        if !b.can_save() {
            return;
        }
        let snapshot = b.edit.text.clone();
        let baseline = b.baseline.clone();
        let crlf = b.crlf;
        let target = b.target.clone();
        b.save = Save::Saving;
        let deliver = app.deliverer();
        let (sid, doc) = (sid.to_owned(), doc.clone());
        crate::plugin_host::tasks::run(move || {
            let result = disk::save(&doc, &target, &baseline, &snapshot, crlf);
            deliver(Box::new(move |app, tx| {
                let b = buffer(app, &doc);
                b.save = match result {
                    Ok(()) => {
                        b.baseline = Arc::from(snapshot);
                        Save::Ready
                    }
                    Err(disk::SaveError::Changed) => Save::ChangedOnDisk,
                    Err(disk::SaveError::Io(error)) => Save::Failed(error),
                };
                if matches!(b.save, Save::Ready)
                    && Document::for_tab(app, &sid, &doc.path).as_ref() == Some(&doc)
                {
                    crate::files::ops::read_file(app, &sid, &doc.path, true);
                }
                tx.instant();
            }));
        });
        tx.instant();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (app, sid, doc, tx);
}

fn reload(app: &mut App, sid: &str, doc: &Document, tx: &mut Tx) {
    #[cfg(not(target_arch = "wasm32"))]
    if Document::for_tab(app, sid, &doc.path).as_ref() == Some(doc) {
        // Keep the buffer intact until the replacement has actually been read.
        let deliver = app.deliverer();
        let doc = doc.clone();
        buffer(app, &doc).save = Save::Reloading;
        crate::plugin_host::tasks::run(move || {
            let result = disk::load(&doc);
            deliver(Box::new(move |app, tx| {
                let b = buffer(app, &doc);
                match result {
                    Ok((target, text, crlf)) => {
                        let offset = input::line_offset(&text, input::position(&b.edit).0);
                        b.edit = TextEdit::new(text.clone());
                        b.edit.set_selection(offset, offset);
                        b.target = target;
                        b.crlf = crlf;
                        b.baseline = Arc::from(text);
                        b.save = Save::Ready;
                    }
                    Err(error) => b.save = Save::ReloadFailed(error),
                }
                tx.focus(view::code_input(&doc), false);
                tx.instant();
            }));
        });
        tx.instant();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (app, sid, doc, tx);
}

/// Window close and platform quit requests leave the editor available while there are unsaved files.
pub(crate) fn hold_close(app: &mut App, tx: &mut Tx) -> bool {
    if !app.kernel.slots.get(&EDITORS).0.values().any(
        |entry| matches!(entry, Editor::Editing(b) if b.dirty() || matches!(b.save, Save::Saving)),
    ) {
        return false;
    }
    app.reveal();
    crate::status_toast::say(
        app,
        "Unsaved file edits",
        "Save your edits or discard them from Preview before closing.",
    );
    tx.instant();
    true
}

pub(crate) fn quit_request(app: &mut App, tx: &mut Tx) -> rune::QuitResponse {
    if hold_close(app, tx) {
        rune::QuitResponse::Defer
    } else {
        rune::QuitResponse::Quit
    }
}
