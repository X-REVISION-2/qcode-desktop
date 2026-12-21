//! A qcode addition to the normal toolbar in packages/app/src/composer/editor/editor.tsx.
//! Ultra borrows the strongest reasoning level without changing saved preferences.
use opencode_ui::focus::FocusExt;
use rune::{Align, Color, El, Icon, Tx, el, icon, row, text};
use rune_theme_opencode::icons as ic;

use crate::App;
use crate::modes::{self, Mode};
use crate::palette::Pal;
use crate::pickers::PickerHost;
use crate::popup::{self, Item, Menu};
use crate::shell::chrome::{aura, particles};
use crate::view::{UI, narrow};

const KEY: &str = "composer-mode";
static SPARK: Icon = Icon {
    name: "qcode-mode",
    view: 16.0,
    body: r#"<path d="M6.5 2.5C7.1 6.9 8.1 7.9 12.5 8.5C8.1 9.1 7.1 10.1 6.5 14.5C5.9 10.1 4.9 9.1.5 8.5C4.9 7.9 5.9 6.9 6.5 2.5ZM12.5 1V5M10.5 3H14.5" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" stroke-linecap="round" fill="none"/>"#,
};
static ULTRA: Icon = Icon {
    name: "qcode-ultra",
    view: 16.0,
    body: r#"<path d="M9.5 1L2.5 9H7L6.5 15L13.5 7H9L9.5 1Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round" fill="none"/>"#,
};
static INFINITY: Icon = Icon {
    name: "qcode-infinity",
    view: 16.0,
    body: r#"<path d="M8 8C6.6 6 5.5 4.7 3.9 4.7C.1 4.7.1 11.3 3.9 11.3C7 11.3 9 4.7 12.1 4.7C15.9 4.7 15.9 11.3 12.1 11.3C10.5 11.3 9.4 10 8 8Z" stroke="currentColor" stroke-width="1.45" fill="none"/>"#,
};

pub(super) fn ink(p: &Pal) -> Color {
    rune::color::hex(if p.dark { "#ceb1ff" } else { "#6a2fba" }).unwrap()
}

pub(super) fn width(s: &App, expanded: bool) -> f32 {
    if expanded { 56.0 + narrow::text_w(modes::current(s).mode.name(), UI) } else { 28.0 }
}

pub(super) fn trigger(s: &App, p: &Pal, expanded: bool) -> El {
    let mode = modes::current(s).mode;
    let open = s.popup.open_at(KEY);
    let glyph = match mode {
        Mode::Standard => &SPARK,
        Mode::Ultra => &ULTRA,
        Mode::Infinity => &INFINITY,
    };
    let color = if mode == Mode::Standard { p.muted } else { ink(p) };
    let label = if mode == Mode::Ultra {
        "Ultra · Check work before replying".to_owned()
    } else {
        format!("Composer mode · {}", mode.name())
    };
    let mut button = row()
        .key(KEY)
        .role("button")
        .label(label.clone())
        .expanded(open)
        .size(width(s, expanded), 28.0)
        .center()
        .gap(5.0)
        .radius(6.0)
        .hover(p.hover)
        .press(p.pressed)
        .focus_inset(p)
        .child(icon(glyph, 16.0).color(color));
    if open {
        button = button.fill(p.pressed);
    } else {
        button = button.help(label).help_above();
    }
    if expanded {
        button = button.child(text(mode.name()).font(UI).color(color)).child(icon(&ic::CHEVRON_DOWN, 14.0).color(color));
    }
    popup::menu_button(button, KEY, show)
}

fn show(s: &mut App, tx: &mut Tx) {
    let current = modes::current(s);
    let following = current.infinity() && current.following();
    let ultra = if following {
        "Pause goal and review work".to_owned()
    } else if let Some(level) = modes::strongest(s, &s.selection().model) {
        format!("{} effort + self-check", opencode_kit::model::capitalize(level))
    } else {
        "Check work before replying".to_owned()
    };
    let menu = Menu::new("Composer mode")
        .above()
        .align(Align::End)
        .gap(6.0)
        .item(Item::new("standard", "Standard").icon(&SPARK).radio(current.mode == Mode::Standard).hint(if following {
            "Pause goal"
        } else {
            "Normal replies"
        }))
        .item(Item::new("ultra", "Ultra").icon(&ULTRA).radio(current.mode == Mode::Ultra).hint(ultra))
        .item(Item::new("infinity", "Infinity").icon(&INFINITY).radio(current.infinity()).hint(if current.following() {
            "Following goal"
        } else {
            "Keep working toward a goal"
        }))
        .hug();
    let route = (*s.route).clone();
    popup::open_drawn(s, menu, KEY, tx, move |s, picked, tx| {
        if *s.route != route {
            return;
        }
        let next = match picked {
            Some("standard") => Mode::Standard,
            Some("ultra") => Mode::Ultra,
            Some("infinity") => Mode::Infinity,
            _ => return,
        };
        modes::choose(s, next, tx);
    });
}

pub(super) fn decoration(s: &App, p: &Pal) -> Option<El> {
    let state = modes::current(s);
    if state.mode == Mode::Standard && !modes::returning(s) {
        return None;
    }
    let edge = Some(0.0);
    let glow = el()
        .key("composer-aura")
        .pin(edge, edge, edge, edge)
        .radius(session_view::composer::RADIUS)
        .effect_bleed(50.0)
        .effect(aura::PURPLE)
        .effect_data([u8::from(p.dark) as f32, 0x9333ff as f32, if p.dark { 0.56 } else { 0.84 }, 12.5]);
    Some(
        el().key("mode-effects")
            .pin(edge, edge, edge, edge)
            .inert()
            .a11y_hidden()
            .children((state.mode != Mode::Standard).then_some(glow))
            .child(particles::field(p, particles::COMPOSER)),
    )
}
