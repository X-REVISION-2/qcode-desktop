use opencode_ui::focus::FocusExt;
use rune::{Color, Cx, El, TextStyle, col, el, icon, row, spacer, text};
use rune_kit::{Combobox, ComboboxOption};
use rune_theme_opencode::icons as ic;
use session_view::scroller::scroller;

use super::*;
use crate::palette::{Elevate as _, Pal, kit};
use crate::view::{UI, UI_MED};

const BODY: TextStyle = TextStyle::new(14.0, 400.0).lh(21.0);

pub(crate) fn switch(s: &App, p: &Pal) -> El {
    let mut tabs = row()
        .key("workspace-mode")
        .role("tablist")
        .label_static("Workspace mode")
        .no_window_drag()
        .h(28.0)
        .padding(2.0)
        .radius(7.0)
        .fill(p.bg_base);
    for (mode, label, help) in [
        (
            Mode::Chat,
            "Chat",
            "Talk to a model without tools or project access",
        ),
        (
            Mode::Agents,
            "Agents",
            "Work with coding agents in projects",
        ),
    ] {
        let selected = state(s).mode == mode;
        tabs = tabs.child(
            row()
                .key(label)
                .role("tab")
                .label_static(label)
                .focus_selected(selected)
                .focus_inset(p)
                .focusable(true)
                .no_window_drag()
                .px(10.0)
                .h(24.0)
                .center()
                .radius(5.0)
                .fill(if selected {
                    p.pressed
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.hover)
                .help(help)
                .child(
                    text(label)
                        .font(UI_MED)
                        .color(if selected { p.text } else { p.muted }),
                )
                .on_press(move |s: &mut App, tx: &mut rune::Tx| select(s, mode, tx)),
        );
    }
    tabs
}

fn button(p: &Pal, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .focus_inset(p)
        .h(30.0)
        .center_y()
        .px(9.0)
        .gap(6.0)
        .radius(6.0)
        .hover(p.hover)
        .press(p.pressed)
}

fn action(p: &Pal, key: &str, label: &'static str, f: impl Fn() -> Event + 'static) -> El {
    button(p, key, label)
        .child(text(label).font(UI_MED).color(p.text))
        .on_press(move |s: &mut App, tx: &mut rune::Tx| dispatch(s, f(), tx))
}

mod navigation;

const COLUMN: f32 = 880.0;

// Match the shell frame and the new-session page while keeping the project composer unmounted.
pub(crate) fn page(s: &App, p: &Pal, cx: &mut Cx<App>, bar: El) -> El {
    let window = cx.window_size().0 / *s.zoom;
    let wide = !s.narrow();
    let side = sidebar_open(s);
    let side_w = if wide {
        (*s.sidebar_w).min(window - 360.0)
    } else {
        window
    };
    let chrome = crate::view::chrome();
    let mut overlays = Vec::new();
    let mut content = row()
        .key("chat-content")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pt(chrome.top() - chrome.row_h);
    if let Some(book) = library(s) {
        let chat = &book.chats[0];
        if side {
            content = content.child(navigation::sidebar(book, p, side_w, wide));
        }
        if wide || !side {
            let width = (window - if side { side_w } else { 0.0 } - 64.0).clamp(120.0, COLUMN);
            let empty =
                chat.record.turns.is_empty() && !matches!(chat.reply, Reply::Waiting { .. });
            let mut panel = col()
                .key("chat-panel")
                .role("main")
                .grow(1.0)
                .min_w(0.0)
                .ml(8.0)
                .mr(8.0)
                .mb(8.0)
                .radius(10.0)
                .fill(p.bg_base)
                .elevate(p.raised)
                .clip_soft(0.0)
                .child(navigation::header(chat, p, side));
            if empty {
                let above = rune::memo::layout_with("chat-panel", |r| r[3])
                    .map(|h| {
                        el().key("chat-above")
                            .h((0.25375 * h - 48.0).max(0.0))
                            .shrink()
                    })
                    .unwrap_or_else(|| el().key("chat-above").grow(0.3));
                panel = panel.child(above).child(
                    row().w_full().justify_center().child(
                        col()
                            .w(width)
                            .child(crate::egg::view::wordmark(s, p, width, None, p.dark))
                            .child(
                                row().w_full().justify_center().mt(8.0).mb(32.0).child(
                                    text("Chat without tools or project access")
                                        .font(TextStyle::new(11.0, 400.0))
                                        .color(p.muted),
                                ),
                            ),
                    ),
                );
            } else {
                panel = panel.child(transcript(s, chat, p, width));
            }
            panel = panel.child(composer(s, chat, p, width, &mut overlays));
            if empty {
                panel = panel.child(el().key("chat-below").grow(0.7));
            }
            content = content.child(panel);
        }
    } else {
        content = content.center().child(
            text("Loading chats…")
                .key("chat-loading")
                .font(UI)
                .color(p.muted),
        );
    }
    col()
        .key("chat-window")
        .role("window")
        .w_full()
        .h_full()
        .fill(p.bg_deep)
        .child(bar)
        .child(content)
        .children((wide && side).then(|| crate::view::sidebar::resize_handle(s, side_w)))
        .children(overlays)
}

fn transcript(s: &App, chat: &Chat, p: &Pal, width: f32) -> El {
    let mut body = col().pt(20.0).w_full().max_w(COLUMN).gap(22.0).pb(24.0);
    let user = |input: &str| {
        row().w_full().justify_end().child(crate::view::readable(
            p,
            text(input.to_owned())
                .wrap_anywhere()
                .font(BODY)
                .color(p.text)
                .px(14.0)
                .py(10.0)
                .radius(10.0)
                .fill(p.layer1)
                .max_w(width * 0.85),
        ))
    };
    for turn in &chat.record.turns {
        let label = turn.model.as_ref().map_or_else(
            || "Assistant".into(),
            |model| {
                catalog(s)
                    .iter()
                    .find(|m| m.id == model.id && m.provider == model.provider)
                    .map_or_else(|| model.display(), |m| m.name.clone())
            },
        );
        let answer = turn.assistant.clone();
        let copy_key = format!("chat-copy-{}", turn.id);
        let copied = s.copied(&copy_key);
        let footer = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                button(p, "copy", "Copy response")
                    .px(6.0)
                    .help(if copied { "Copied" } else { "Copy response" })
                    .child(
                        icon(
                            if copied {
                                &ic::CHECK
                            } else {
                                &ic::OUTLINE_COPY
                            },
                            16.0,
                        )
                        .color(p.icon_muted),
                    )
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                        tx.copy(answer.clone());
                        s.mark_copied(copy_key.clone(), tx);
                    }),
            )
            .child(
                text(label)
                    .font(TextStyle::new(12.0, 460.0))
                    .color(p.muted)
                    .truncate(),
            );
        let answer = crate::view::markdown_tinted(p, &turn.assistant, 1.0, false, p.text, width);
        body = body.child(
            col()
                .key(turn.id.clone())
                .w_full()
                .child(user(&turn.user).mb(24.0))
                .child(answer)
                .child(footer.mt(8.0)),
        );
    }
    if let Reply::Waiting { input, .. } = &chat.reply {
        body = body
            .child(user(input))
            .child(text("Waiting for reply…").font(UI).color(p.muted));
    }
    scroller("chat-scroll").stick_bottom().build::<App>(
        p,
        col().w_full().grow(1.0).min_h(0.0),
        row().w_full().px(24.0).justify_center().child(body),
    )
}

fn composer(s: &App, chat: &Chat, p: &Pal, width: f32, overlays: &mut Vec<El>) -> El {
    let waiting = matches!(chat.reply, Reply::Waiting { .. });
    let ready = s.can_write() && !waiting && !chat.draft.text.trim().is_empty();
    let field = session_view::style::field(&chat.draft, BODY)
        .key(FIELD)
        .label_static("Chat message")
        .w_full()
        .min_h(30.0)
        .placeholder(
            if waiting {
                "Waiting for reply…"
            } else {
                "Message the model…"
            },
            p.muted,
        )
        .color(p.text)
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
        .spellcheck(s.settings.spellcheck)
        // Keep keyboard focus on the composer throughout a reply.
        .read_only(waiting)
        .on_edit(|s: &mut App| &mut editing(s).chats[0].draft)
        .on_input_key(|s: &mut App, ev, tx| {
            if ev.key == Key::Enter
                && !ev.mods.shift
                && !ev.mods.alt
                && library(s).is_some_and(|book| !book.chats[0].draft.is_composing())
            {
                dispatch(s, Event::Send, tx);
                return true;
            }
            false
        });
    let input = scroller("chat-input-scroll").build::<App>(p, col().w_full().max_h(150.0), field);
    let send = session_view::composer::submit_surface(
        button(p, "chat-send", "Send message")
            .size(28.0, 28.0)
            .px(0.0)
            .center(),
        p,
        ready,
    )
    .child(icon(&ic::ARROW_UP, 16.0).color(p.q.submit_text))
    .disabled(!ready)
    .on_press(|s: &mut App, tx: &mut rune::Tx| dispatch(s, Event::Send, tx));
    let controls = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(models(s, p, chat, width, overlays))
        .child(spacer())
        .child(send);
    let input_area = col()
        .key("chat-editor")
        .w_full()
        .gap(6.0)
        .px(8.0)
        .pt(16.0)
        .pb(8.0)
        .radius(12.0)
        .fill(session_view::composer::composer_fill(p))
        .elevate(p.raised)
        .child(input.ml(8.0).mr(8.0))
        .child(controls);
    let mut wrap = col().w_full().max_w(COLUMN).gap(8.0);
    if let Reply::Failed(error) = &chat.reply {
        wrap = wrap.child(
            text(error.clone())
                .role("alert")
                .max_lines(3)
                .help(error.clone())
                .wrap_anywhere()
                .font(UI)
                .color(p.danger),
        );
    } else if !s.can_write() {
        wrap = wrap.child(
            text("Connect to a writable qcode server to send messages.")
                .wrap()
                .font(UI)
                .color(p.muted),
        );
    }
    row()
        .key("chat-composer")
        .w_full()
        .px(24.0)
        .pb(12.0)
        .justify_center()
        .child(wrap.child(input_area))
}

fn catalog(s: &App) -> &[Model] {
    state(s)
        .models
        .get(crate::servers::runtime::active(s))
        .map_or(&[], Vec::as_slice)
}

fn models(s: &App, p: &Pal, chat: &Chat, width: f32, overlays: &mut Vec<El>) -> El {
    let selected = chat.model.as_ref().map(ModelRef::key);
    let mut options = vec![ComboboxOption::new("default", "Server default")];
    for model in catalog(s) {
        let key = format!("{}:{}", model.provider, model.id);
        let mut option =
            ComboboxOption::new(key, format!("{} / {}", model.provider_name, model.name));
        option.detail = model.id.clone();
        options.push(option);
    }
    if let Some(model) = &chat.model
        && !catalog(s)
            .iter()
            .any(|m| m.provider == model.provider && m.id == model.id)
    {
        options.push(ComboboxOption::new(
            model.key(),
            format!("{} / {}", model.provider, model.id),
        ));
    }
    if s.live() {
        options.push(ComboboxOption::new("refresh", "Refresh models"));
    }
    let label = chat.model.as_ref().map_or_else(
        || "Server default".to_owned(),
        |model| {
            catalog(s)
                .iter()
                .find(|m| m.id == model.id && m.provider == model.provider)
                .map_or_else(
                    || model.display(),
                    |m| format!("{} / {}", m.provider_name, m.name),
                )
        },
    );
    let trigger = row()
        .center_y()
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .radius(7.0)
        .hover(p.hover)
        .max_w((width - 100.0).max(90.0))
        .focus_inset(p)
        .child(
            text(label)
                .font(UI_MED)
                .shrink()
                .min_w(0.0)
                .truncate()
                .color(p.faint),
        )
        .child(icon(&ic::CHEVRON_DOWN, 14.0).color(p.muted));
    Combobox::new("chat-model", &state(s).picker, &options, |s: &mut App| {
        &mut state_mut(s).picker
    })
    .trigger(trigger)
    .label("Chat model")
    .width((width - 76.0).clamp(100.0, 310.0))
    .current(Some(selected.as_deref().unwrap_or("default")))
    .disabled(matches!(chat.reply, Reply::Waiting { .. }))
    .on_choose(|s, id, tx| {
        if id == "refresh" {
            refresh_models(s);
            tx.instant();
            return;
        }
        let key = crate::servers::runtime::active(s).clone();
        let model = if id == "default" {
            None
        } else {
            let Some(chosen) = catalog(s)
                .iter()
                .find(|m| format!("{}:{}", m.provider, m.id) == id)
            else {
                return;
            };
            Some(ModelRef {
                id: chosen.id.clone(),
                provider: chosen.provider.clone(),
                variant: String::new(),
            })
        };
        if let Some(Book::Ready(book)) = state_mut(s).books.get_mut(&key) {
            let chat = &mut book.chats[0];
            chat.model = model;
            if matches!(chat.reply, Reply::Failed(_)) {
                chat.reply = Reply::Idle;
            }
        }
        tx.focus(FIELD, false);
        tx.instant();
    })
    .build(&kit(p), overlays)
}
