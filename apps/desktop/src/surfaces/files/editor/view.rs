use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI_MED, UI_SMALL, field};
use opencode_ui::widgets::button;
use rune::{El, Key, Span, TextEdit, TextStyle, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, CodeEditor, syntax::SyntaxTheme};

use super::{
    Buffer, Document, EDITORS, Editor, Editors, Save, Tools, buffer, input, open, reload, save,
};
use crate::App;

pub(super) const LINE_HEIGHT: f32 = 20.0;

pub(super) fn code_input(doc: &Document) -> String {
    format!("{}-code", doc.key())
}

pub(super) fn field_key(doc: &Document, name: &str) -> String {
    format!("{}-{name}", doc.key())
}

fn surface(p: &Pal, doc: &Document) -> El {
    col()
        .key(doc.key())
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .fill(p.code_bg)
}

fn rule(p: &Pal) -> El {
    el().w_full().h(1.0).fill(p.border_muted)
}

fn bar(p: &Pal) -> El {
    row()
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(4.0)
        .center_y()
        .fill(p.bg_base)
}

fn path_label(p: &Pal, doc: &Document) -> El {
    let (dir, name) = opencode_kit::path::split(&doc.path);
    let mut label = row().grow(1.0).shrink().min_w(0.0).gap(6.0).center_y();
    if !dir.is_empty() {
        label = label.child(
            text(dir.to_owned())
                .font(UI_SMALL)
                .color(p.muted)
                .shrink()
                .min_w(0.0)
                .truncate_fade(),
        );
    }
    label.child(
        text(name.to_owned())
            .font(UI_MED)
            .color(p.text)
            .shrink()
            .min_w(0.0)
            .truncate_fade(),
    )
}

fn action(
    p: &Pal,
    key: &'static str,
    label: &str,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    button(label, ButtonVariant::Ghost)
        .on_press(press)
        .build(&kit(p))
        .key(key)
}

pub(super) fn edit_button(p: &Pal, sid: &str, doc: Document) -> El {
    let sid = sid.to_owned();
    action(p, "workspace-edit", "Edit file", move |app, tx| {
        open(app, &sid, &doc, tx)
    })
}

pub(super) fn loading(p: &Pal, doc: &Document) -> El {
    surface(p, doc)
        .child(bar(p).child(path_label(p, doc)))
        .child(rule(p))
        .child(col().padding(14.0).child(opencode_ui::widgets::status_row(
            p,
            "workspace-editor-loading",
            "Opening editor…",
        )))
}

fn preview_button(p: &Pal, doc: &Document) -> El {
    let at = doc.clone();
    action(p, "workspace-preview", "Preview", move |app, tx| {
        let editors = &mut app.kernel.slots.get_mut(&EDITORS).0;
        if let Some(Editor::Editing(b)) = editors.get_mut(&at)
            && b.dirty()
        {
            b.save = Save::ConfirmPreview;
        } else {
            editors.remove(&at);
            tx.focus("workspace-edit", false);
        }
        tx.instant();
    })
}

pub(super) fn load_error(p: &Pal, sid: &str, doc: Document, error: &str) -> El {
    let (session, at) = (sid.to_owned(), doc.clone());
    surface(p, &doc)
        .child(
            bar(p)
                .child(path_label(p, &doc))
                .child(preview_button(p, &doc)),
        )
        .child(rule(p))
        .child(
            col()
                .padding(14.0)
                .gap(8.0)
                .child(text(error.to_owned()).font(UI_SMALL).color(p.danger).wrap())
                .child(action(
                    p,
                    "workspace-edit-retry",
                    "Try again",
                    move |app, tx| open(app, &session, &at, tx),
                )),
        )
}

fn status(p: &Pal, sid: &str, doc: &Document, b: &Buffer) -> Option<El> {
    let (notice, recovering) = match &b.save {
        Save::Failed(error) => (format!("Save failed. {error}"), false),
        Save::ChangedOnDisk => (
            "File changed on disk. Your edits are still here.".to_owned(),
            true,
        ),
        Save::ReloadFailed(error) => (format!("Reload failed. {error}"), true),
        Save::ConfirmReload => (
            "Discard your edits and reload the disk version?".to_owned(),
            false,
        ),
        Save::ConfirmPreview => (
            "Discard your edits and return to Preview?".to_owned(),
            false,
        ),
        _ => return None,
    };
    let mut message = col()
        .key("workspace-editor-notice")
        .px(10.0)
        .py(6.0)
        .gap(4.0)
        .fill(p.bg_base)
        .child(text(notice).font(UI_SMALL).color(p.danger).wrap());
    if recovering {
        let at = doc.clone();
        message = message.child(row().child(action(
            p,
            "workspace-editor-review-reload",
            "Reload from disk…",
            move |app, tx| {
                buffer(app, &at).save = Save::ConfirmReload;
                tx.instant();
            },
        )));
    } else if matches!(b.save, Save::ConfirmReload | Save::ConfirmPreview) {
        let preview = matches!(b.save, Save::ConfirmPreview);
        let (confirm, cancel) = (doc.clone(), doc.clone());
        let sid = sid.to_owned();
        message = message.child(
            row()
                .gap(4.0)
                .child(action(
                    p,
                    "workspace-editor-discard",
                    "Discard edits",
                    move |app, tx| {
                        if preview {
                            app.kernel.slots.get_mut(&EDITORS).0.remove(&confirm);
                            tx.focus("workspace-edit", false);
                            tx.instant();
                        } else {
                            reload(app, &sid, &confirm, tx);
                        }
                    },
                ))
                .child(action(
                    p,
                    "workspace-editor-cancel-reload",
                    "Cancel",
                    move |app, tx| {
                        buffer(app, &cancel).save = if preview {
                            Save::Ready
                        } else {
                            Save::ChangedOnDisk
                        };
                        tx.instant();
                    },
                )),
        );
    }
    Some(message)
}

pub(super) fn editor(p: &Pal, sid: &str, doc: Document, b: &Buffer) -> El {
    let (line, column) = input::position(&b.edit);
    let lang = crate::code_view::lang_for_path(&doc.path);
    let (find_doc, goto_doc, save_doc) = (doc.clone(), doc.clone(), doc.clone());
    let session = sid.to_owned();
    let saving = matches!(b.save, Save::Saving);
    let toolbar = bar(p)
        .key("workspace-editor-toolbar")
        .child(path_label(p, &doc))
        .child(
            action(p, "workspace-editor-find", "Find", move |app, tx| {
                input::find(app, &find_doc, false, tx)
            })
            .help_keys(opencode_ui::keymap::Bind::Find.keycaps()),
        )
        .child(
            action(p, "workspace-editor-goto", "Go to", move |app, tx| {
                input::line_prompt(app, &goto_doc, tx)
            })
            .help_keys(
                input::GO_TO_LINE
                    .chords()
                    .iter()
                    .copied()
                    .flat_map(opencode_ui::keymap::caps)
                    .collect::<Vec<_>>(),
            ),
        )
        .child(preview_button(p, &doc).disabled(matches!(b.save, Save::Saving | Save::Reloading)))
        .child(
            button(
                if saving { "Saving…" } else { "Save" },
                ButtonVariant::Outline,
            )
            .shortcut(input::SAVE.label())
            .on_press(move |app: &mut App, tx: &mut Tx| save(app, &session, &save_doc, tx))
            .build(&kit(p))
            .key("workspace-editor-save")
            .disabled(!b.can_save()),
        );

    let (at, keys, size_doc) = (doc.clone(), doc.clone(), doc.clone());
    let sid_owned = sid.to_owned();
    let mut code = CodeEditor::new(&b.edit)
        .label("Source editor")
        .language_opt(lang.map(str::to_owned))
        .syntax_theme(
            p.syntax
                .syntax(SyntaxTheme::from_kit(&kit(p)), p.diff_add, p.diff_del),
        )
        .style(TextStyle::new(13.0, 440.0).mono().lh(LINE_HEIGHT))
        .height(b.height as f32)
        .plain()
        .scroll_bar(true)
        .auto_close_pairs(true)
        .selection_style(p.field_selection)
        .reveal_caret_on_focus(true)
        .read_only(matches!(b.save, Save::Reloading))
        .on_edit(move |app: &mut App| {
            let Editors(documents, detached) = app.kernel.slots.get_mut(&EDITORS);
            match documents.get_mut(&at) {
                Some(Editor::Editing(b)) => &mut b.edit,
                _ => detached,
            }
        })
        .on_key(move |app: &mut App, ev, tx| {
            input::key(app, &sid_owned, &keys, ev, tx) || app.shortcut(ev, tx)
        });

    if let Tools::Find { query, .. } = &b.tools {
        let (a, z) = b.edit.range();
        if a != z && b.edit.text[a..z] == query.text {
            code = code.spans(vec![Span::new(a, z).bg(p.v2.border_focus.alpha(0.38), 0.0)]);
        }
    }
    let body = col()
        .key("workspace-editor-viewport")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout_tx(move |app: &mut App, [_, _, _, height], tx| {
            let height = height.round().max(1.0) as u32;
            let editors = &mut app.kernel.slots.get_mut(&EDITORS).0;
            if let Some(Editor::Editing(b)) = editors.get_mut(&size_doc)
                && b.height != height
            {
                b.height = height;
            } else {
                tx.live_only();
            }
        })
        .child(code.build(&kit(p)).key(code_input(&doc)));
    let state = if saving {
        "Saving…"
    } else if matches!(b.save, Save::Reloading) {
        "Reloading…"
    } else if b.dirty() {
        "Unsaved"
    } else {
        "Saved"
    };
    let footer = row()
        .key("workspace-editor-status")
        .w_full()
        .h(25.0)
        .px(10.0)
        .gap(12.0)
        .center_y()
        .fill(p.bg_base)
        .child(
            text(state)
                .font(UI_SMALL)
                .color(if b.dirty() { p.text } else { p.muted })
                .grow(1.0),
        )
        .child(
            text(format!("Ln {line}, Col {column}"))
                .font(UI_SMALL)
                .color(p.muted),
        )
        .child(
            text(if b.crlf { "CRLF" } else { "LF" })
                .font(UI_SMALL)
                .color(p.muted),
        )
        .child(
            text(lang.unwrap_or("Plain text").to_owned())
                .font(UI_SMALL)
                .color(p.muted),
        );
    surface(p, &doc)
        .child(toolbar)
        .child(rule(p))
        .children(status(p, sid, &doc, b))
        .children(tools(p, sid, &doc, b))
        .child(body)
        .child(rule(p))
        .child(footer)
}

#[derive(Clone, Copy)]
enum Field {
    Query,
    Replacement,
    Line,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Query => "find",
            Self::Replacement => "replacement",
            Self::Line => "line",
        }
    }
}

fn tool_field(
    p: &Pal,
    sid: &str,
    doc: &Document,
    edit: &TextEdit,
    kind: Field,
    label: &'static str,
) -> El {
    let (at, keys) = (doc.clone(), doc.clone());
    let sid = sid.to_owned();
    field(edit, UI_SMALL)
        .key(field_key(doc, kind.name()))
        .label(label)
        .placeholder(label, p.muted)
        .spellcheck(false)
        .color(p.text)
        .selection_style(p.field_selection)
        .h(27.0)
        .grow(1.0)
        .shrink()
        .min_w(40.0)
        .px(7.0)
        .radius(4.0)
        .fill(p.code_bg)
        .border(
            1.0,
            if edit.focused {
                p.v2.border_focus
            } else {
                p.border_muted
            },
        )
        .on_edit(move |app: &mut App| {
            let Editors(documents, detached) = app.kernel.slots.get_mut(&EDITORS);
            let Some(Editor::Editing(b)) = documents.get_mut(&at) else {
                return detached;
            };
            match (&mut b.tools, kind) {
                (Tools::Find { query, .. }, Field::Query) => query,
                (
                    Tools::Find {
                        replacement: Some(edit),
                        ..
                    },
                    Field::Replacement,
                )
                | (Tools::GoToLine(edit), Field::Line) => edit,
                _ => detached, // A blur from a tool that just closed.
            }
        })
        .on_input_key(move |app: &mut App, ev, tx| {
            if ev.key != Key::Enter {
                return input::key(app, &sid, &keys, ev, tx) || app.shortcut(ev, tx);
            }
            match kind {
                Field::Query => input::find_step(app, &keys, !ev.mods.shift, tx),
                Field::Replacement => input::replace(app, &keys, false, tx),
                Field::Line => input::goto(app, &keys, tx),
            }
            true
        })
}

fn tools(p: &Pal, sid: &str, doc: &Document, b: &Buffer) -> Option<El> {
    let at = doc.clone();
    let close = action(
        p,
        "workspace-editor-close-tools",
        "Close",
        move |app, tx| input::close_tools(app, &at, tx),
    );
    let content = match &b.tools {
        Tools::Closed => return None,
        Tools::GoToLine(edit) => {
            let at = doc.clone();
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(tool_field(p, sid, doc, edit, Field::Line, "Line number"))
                .child(action(p, "workspace-editor-jump", "Go", move |app, tx| {
                    input::goto(app, &at, tx)
                }))
                .child(close)
        }
        Tools::Find { query, replacement } => {
            let (prev, next, toggle) = (doc.clone(), doc.clone(), doc.clone());
            let count = if query.text.is_empty() {
                0
            } else {
                b.edit.text.matches(&query.text).count()
            };
            let mut find = col().gap(4.0).w_full().child(
                row()
                    .w_full()
                    .gap(4.0)
                    .center_y()
                    .child(tool_field(p, sid, doc, query, Field::Query, "Find in file"))
                    .child(
                        text(if query.text.is_empty() {
                            String::new()
                        } else {
                            format!("{count} found")
                        })
                        .font(UI_SMALL)
                        .color(p.muted),
                    )
                    .child(
                        action(p, "workspace-editor-previous", "Prev", move |app, tx| {
                            input::find_step(app, &prev, false, tx)
                        })
                        .disabled(count == 0),
                    )
                    .child(
                        action(p, "workspace-editor-next", "Next", move |app, tx| {
                            input::find_step(app, &next, true, tx)
                        })
                        .disabled(count == 0),
                    )
                    .children(replacement.is_none().then(|| {
                        action(
                            p,
                            "workspace-editor-show-replace",
                            "Replace…",
                            move |app, tx| input::find(app, &toggle, true, tx),
                        )
                    }))
                    .child(close),
            );
            if let Some(edit) = replacement {
                let (one, all) = (doc.clone(), doc.clone());
                find = find.child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .center_y()
                        .child(tool_field(
                            p,
                            sid,
                            doc,
                            edit,
                            Field::Replacement,
                            "Replace with",
                        ))
                        .child(
                            action(p, "workspace-editor-replace", "Replace", move |app, tx| {
                                input::replace(app, &one, false, tx)
                            })
                            .disabled(count == 0),
                        )
                        .child(
                            action(
                                p,
                                "workspace-editor-replace-all",
                                "Replace all",
                                move |app, tx| input::replace(app, &all, true, tx),
                            )
                            .disabled(count == 0),
                        ),
                );
            }
            find
        }
    };
    Some(
        col()
            .key("workspace-editor-tools")
            .w_full()
            .fill(p.bg_base)
            .child(col().px(8.0).py(4.0).child(content))
            .child(rule(p)),
    )
}
