use std::sync::LazyLock;

use opencode_ui::keymap::Bind;
use rune::{Key, KeyEvent, KeyPlatform, Keybind, TextEdit, Tx};

use super::{Document, Save, Tools, buffer, save, view};
use crate::App;

pub(super) static SAVE: LazyLock<Keybind> = LazyLock::new(|| Keybind::new("mod+s"));
pub(super) static GO_TO_LINE: LazyLock<Keybind> = LazyLock::new(|| Keybind::new("ctrl+g"));
pub(super) static REPLACE: LazyLock<Keybind> =
    LazyLock::new(|| Keybind::new("ctrl+h").on(KeyPlatform::Mac, "mod+alt+f"));

pub(super) fn position(edit: &TextEdit) -> (usize, usize) {
    let before = &edit.text[..edit.focus];
    let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    (line, column)
}

pub(super) fn line_offset(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line - 2)
        .map_or_else(|| text.rfind('\n').map_or(0, |at| at + 1), |(at, _)| at + 1)
}

pub(super) fn find(app: &mut App, doc: &Document, replace: bool, tx: &mut Tx) {
    let b = buffer(app, doc);
    if let Tools::Find { replacement, .. } = &mut b.tools {
        if replace && replacement.is_none() {
            *replacement = Some(TextEdit::new(""));
        }
    } else {
        let (start, end) = b.edit.range();
        let selected = &b.edit.text[start..end];
        let query = if !selected.contains('\n') && selected.len() <= 256 {
            selected
        } else {
            ""
        };
        let mut query = TextEdit::new(query);
        query.set_selection(0, query.text.len());
        b.tools = Tools::Find {
            query,
            replacement: replace.then(|| TextEdit::new("")),
        };
    }
    tx.focus(
        view::field_key(doc, if replace { "replacement" } else { "find" }),
        false,
    );
    tx.instant();
}

pub(super) fn line_prompt(app: &mut App, doc: &Document, tx: &mut Tx) {
    let b = buffer(app, doc);
    let mut field = TextEdit::new(position(&b.edit).0.to_string());
    field.set_selection(0, field.text.len());
    b.tools = Tools::GoToLine(field);
    tx.focus(view::field_key(doc, "line"), false);
    tx.instant();
}

pub(super) fn close_tools(app: &mut App, doc: &Document, tx: &mut Tx) {
    buffer(app, doc).tools = Tools::Closed;
    tx.focus(view::code_input(doc), false);
    tx.instant();
}

pub(super) fn goto(app: &mut App, doc: &Document, tx: &mut Tx) {
    let b = buffer(app, doc);
    let Tools::GoToLine(field) = &b.tools else {
        return;
    };
    let Ok(line) = field.text.trim().parse::<usize>() else {
        return;
    };
    if line == 0 {
        return;
    }
    let offset = line_offset(&b.edit.text, line);
    b.edit.set_selection(offset, offset);
    reveal(&b.edit, doc, tx);
    close_tools(app, doc, tx);
}

pub(super) fn find_step(app: &mut App, doc: &Document, forward: bool, tx: &mut Tx) {
    let b = buffer(app, doc);
    let Tools::Find { query, .. } = &b.tools else {
        return;
    };
    if query.text.is_empty() {
        return;
    }
    let (start, end) = b.edit.range();
    let matches = || b.edit.text.match_indices(&query.text).map(|(at, _)| at);
    let at = if forward {
        matches().find(|&at| at >= end).or_else(|| matches().next())
    } else {
        matches()
            .take_while(|&at| at < start)
            .last()
            .or_else(|| matches().last())
    };
    if let Some(at) = at {
        b.edit.set_selection(at, at + query.text.len());
        reveal(&b.edit, doc, tx);
        tx.instant();
    }
}

pub(super) fn replace(app: &mut App, doc: &Document, all: bool, tx: &mut Tx) {
    let b = buffer(app, doc);
    let Tools::Find {
        query,
        replacement: Some(replacement),
    } = &b.tools
    else {
        return;
    };
    if query.text.is_empty() || matches!(b.save, Save::Reloading) {
        return;
    }
    if all {
        if !b.edit.text.contains(&query.text) {
            return;
        }
        let new = b.edit.text.replace(&query.text, &replacement.text);
        let caret = b.edit.focus;
        b.edit.set_selection(0, b.edit.text.len());
        b.edit.insert(&new);
        b.edit.set_selection(caret, caret);
        reveal(&b.edit, doc, tx);
        tx.instant();
        return;
    }
    let (a, z) = b.edit.range();
    if b.edit.text[a..z] == query.text {
        b.edit.insert(&replacement.text);
    }
    find_step(app, doc, true, tx);
}

pub(super) fn reveal(edit: &TextEdit, doc: &Document, tx: &mut Tx) {
    let center = (position(edit).0 as f32 - 0.5) * view::LINE_HEIGHT;
    tx.scroll_to_y(
        format!("{}/scroll-scroll-area/scroll", view::code_input(doc)),
        (center - 60.0).max(0.0),
    );
}

pub(super) fn key(app: &mut App, sid: &str, doc: &Document, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if buffer(app, doc).edit.is_composing() {
        return false;
    }
    if SAVE.matches_tx(ev, tx) {
        save(app, sid, doc, tx);
    } else if Bind::Find.matches_tx(ev, tx) {
        find(app, doc, false, tx);
    } else if REPLACE.matches_tx(ev, tx) {
        find(app, doc, true, tx);
    } else if GO_TO_LINE.matches_tx(ev, tx) {
        line_prompt(app, doc, tx);
    } else if matches!(buffer(app, doc).tools, Tools::Find { .. })
        && (Bind::FindNext.matches_tx(ev, tx) || Bind::FindPrev.matches_tx(ev, tx))
    {
        find_step(app, doc, Bind::FindNext.matches_tx(ev, tx), tx);
    } else if ev.key == Key::Function(3) && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        if !matches!(buffer(app, doc).tools, Tools::Find { .. }) {
            find(app, doc, false, tx);
        } else {
            find_step(app, doc, !ev.mods.shift, tx);
        }
    } else if ev.key == Key::Escape && !matches!(buffer(app, doc).tools, Tools::Closed) {
        close_tools(app, doc, tx);
    } else {
        return false;
    }
    true
}
