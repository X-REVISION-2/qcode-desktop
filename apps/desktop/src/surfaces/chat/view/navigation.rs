//! Recent local conversations share the page on desktop and use the full width in a small window.
use super::*;

use crate::view::sidebar as nav;

pub(super) fn header(chat: &Chat, p: &Pal, side: bool) -> El {
    let mut header = row()
        .key("chat-header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .center_y()
        .gap(8.0);
    if !chat.record.turns.is_empty() {
        header = header.child(
            text(chat.record.title())
                .font(UI_MED)
                .color(p.text)
                .min_w(0.0)
                .shrink()
                .truncate(),
        );
    }
    if !side {
        header = header.child(spacer()).child(
            button(p, "chat-new", "New chat")
                .help("New chat")
                .child(icon(&ic::EDIT, 16.0).color(p.icon_muted))
                .on_press(|s: &mut App, tx: &mut rune::Tx| dispatch(s, Event::New, tx)),
        );
    }
    header
}

pub(super) fn sidebar(book: &Library, p: &Pal, width: f32, wide: bool) -> El {
    let new = nav::action_row(
        p,
        "chat-new",
        &ic::EDIT,
        "New chat",
        crate::keymap::Bind::TabNew.keycaps(),
        false,
    )
    .on_press(|s: &mut App, tx: &mut rune::Tx| dispatch(s, Event::New, tx));
    let search = row()
        .key("chat-search")
        .w_full()
        .h(28.0)
        .center_y()
        .px(8.0)
        .gap(8.0)
        .radius(6.0)
        .hover(p.hover)
        .child(icon(&ic::MAGNIFYING_GLASS, 16.0).color(p.faint))
        .child(
            rune::text_input(&book.search, TextStyle::new(13.0, 440.0).lh(16.0))
                .single_line()
                .key("chat-filter")
                .label_static("Search chats")
                .placeholder("Search chats", p.faint)
                .color(p.text)
                .caret(p.text, p.selection)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut App| &mut editing(s).search),
        )
        .children((!book.search.text.is_empty()).then(|| {
            button(p, "clear-chat-filter", "Clear search")
                .px(4.0)
                .child(icon(&ic::CLOSE, 14.0).color(p.muted))
                .on_press(|s: &mut App, tx: &mut rune::Tx| {
                    editing(s).search = TextEdit::default();
                    tx.focus("chat-filter", false);
                })
        }));
    let query = book.search.text.trim().to_lowercase();
    let mut list = col().w_full().gap(2.0);
    let mut count = 0;
    for (i, chat) in book.chats.iter().enumerate() {
        if chat.empty() {
            continue;
        }
        let title = if chat.record.turns.is_empty() {
            match &chat.reply {
                Reply::Waiting { input, .. } => input.chars().take(90).collect(),
                _ => format!(
                    "Draft · {}",
                    chat.draft.text.chars().take(80).collect::<String>()
                ),
            }
        } else {
            chat.record.title()
        };
        if !query.is_empty()
            && !title.to_lowercase().contains(&query)
            && !chat.record.turns.iter().any(|t| {
                t.user.to_lowercase().contains(&query)
                    || t.assistant.to_lowercase().contains(&query)
            })
        {
            continue;
        }
        count += 1;
        let id = chat.record.id.clone();
        let mut item = row()
            .key(id.clone())
            .w_full()
            .center_y()
            .h(28.0)
            .radius(6.0)
            .hover_group_focus()
            .hover(p.hover);
        if matches!(&book.panel, Panel::Delete(target) if target==&id) {
            item = item
                .child(
                    button(p, "keep", "Cancel")
                        .px(6.0)
                        .h(24.0)
                        .child(icon(&ic::CLOSE, 14.0).color(p.muted))
                        .on_press(|s: &mut App, tx: &mut rune::Tx| {
                            dispatch(s, Event::Show(Panel::History), tx)
                        }),
                )
                .child(spacer())
                .child(
                    action(p, "confirm", "Delete chat", move || {
                        Event::Remove(id.clone())
                    })
                    .px(6.0)
                    .h(24.0)
                    .fill(p.pressed),
                );
        } else {
            let open = id.clone();
            let delete = button(p, "delete", "Delete chat")
                .help("Delete chat")
                .h(24.0)
                .px(5.0)
                .child(icon(&ic::TRASH, 15.0).color(p.icon_muted))
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    dispatch(s, Event::Show(Panel::Delete(id.clone())), tx)
                });
            item = item
                .fill(if i == 0 {
                    p.pressed
                } else {
                    Color::TRANSPARENT
                })
                .child(
                    button(p, "open", &title)
                        .h(28.0)
                        .px(8.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .hover(Color::TRANSPARENT)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                            dispatch(s, Event::Open(open.clone()), tx)
                        })
                        .child(
                            text(title)
                                .font(UI_MED)
                                .color(if i == 0 { p.text } else { p.faint })
                                .truncate()
                                .min_w(0.0)
                                .shrink(),
                        ),
                )
                .child(if !wide {
                    delete
                } else {
                    delete.group_opacity(0.0, 1.0)
                });
        }
        list = list.child(item);
    }
    if count == 0 {
        list = list.child(
            text(if query.is_empty() {
                "No chats yet"
            } else {
                "No matching chats"
            })
            .font(UI)
            .color(p.muted)
            .px(8.0)
            .py(6.0),
        );
    }
    col()
        .key("chat-sidebar")
        .role("navigation")
        .w(width)
        .h_full()
        .pl(nav::INSET_START)
        .pr(nav::INSET_END)
        .pb(10.0)
        .child(col().w_full().gap(3.0).child(new).child(search))
        .child(
            nav::rows::section_title(
                p,
                "chat-list-title",
                if query.is_empty() {
                    "Chats"
                } else {
                    "Search results"
                },
            )
            .mt(16.0)
            .mb(4.0),
        )
        .child(scroller("chat-history-scroll").build::<App>(
            p,
            col().w_full().grow(1.0).min_h(0.0),
            list,
        ))
}
