//! User-created colour themes in Settings › Appearance.
use opencode_kernel::Slot;
use rune::{El, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{App, palette::Pal};

pub(crate) static EDITOR: Slot<Editor> = Slot::new();
const STORE: &str = "custom-themes.v1";
const NAMESPACE: &str = crate::storage::DEV;
const FIELDS: [(&str, &str); 6] = [
    ("Background", "background-bg-base"),
    ("Sidebar", "background-bg-deep"),
    ("Surface", "background-bg-layer-01"),
    ("Text", "text-text-base"),
    ("Muted text", "text-text-muted"),
    ("Accent", "text-text-accent"),
];
const DEFAULTS: [[&str; 6]; 2] = [
    ["#fafafa", "#f2f2f2", "#eeeeee", "#171717", "#6f6f6f", "#054dfd"],
    ["#151515", "#101010", "#242424", "#ededed", "#a0a0a0", "#7c9cff"],
];

#[derive(Clone, Serialize, Deserialize)]
struct Theme {
    id: String,
    name: String,
    colors: [[String; 6]; 2],
}

pub(crate) struct Editor {
    themes: Vec<Theme>,
    selected: Option<String>,
    name: TextEdit,
    colors: [[TextEdit; 6]; 2],
    dark: bool,
    error: Option<&'static str>,
}

impl Default for Editor {
    fn default() -> Self {
        Self { themes: Vec::new(), selected: None, name: TextEdit::new(""), colors: DEFAULTS.map(|mode| mode.map(TextEdit::new)), dark: true, error: None }
    }
}

fn register(theme: &Theme) {
    let tokens = std::array::from_fn(|mode| {
        let mut map = Map::new();
        for (i, (_, key)) in FIELDS.iter().enumerate() {
            map.insert((*key).into(), Value::String(theme.colors[mode][i].clone()));
        }
        // The accent also colours icons and focus indicators.
        for key in ["icon-icon-accent", "icon-icon-accent-hover", "text-text-accent-hover", "border-border-focus"] {
            map.insert(key.into(), Value::String(theme.colors[mode][5].clone()));
        }
        for key in ["text-strong", "text-stronger", "syntax-variable"] {
            map.insert(key.into(), Value::String(theme.colors[mode][3].clone()));
        }
        for key in ["background-stronger", "surface-raised-stronger-non-alpha"] {
            map.insert(key.into(), Value::String(theme.colors[mode][2].clone()));
        }
        map
    });
    crate::themes::register(&theme.id, &theme.name, tokens);
}

pub(crate) fn load(s: &mut App) {
    let themes: Vec<Theme> = crate::storage::json(NAMESPACE, STORE).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    for theme in &themes { register(theme); }
    let selected = themes.iter().find(|theme| theme.id == s.settings.theme).map(|theme| theme.id.clone());
    s.kernel.slots.get_mut(&EDITOR).themes = themes;
    if let Some(id) = selected { edit(s, Some(&id)); }
}

fn edit(s: &mut App, id: Option<&str>) {
    let state = s.kernel.slots.get_mut(&EDITOR);
    let theme = id.and_then(|id| state.themes.iter().find(|t| t.id == id)).cloned();
    state.selected = theme.as_ref().map(|t| t.id.clone());
    state.name = TextEdit::new(theme.as_ref().map_or("", |t| t.name.as_str()));
    state.colors = match theme {
        Some(t) => t.colors.map(|mode| mode.map(|color| TextEdit::new(&color))),
        None => DEFAULTS.map(|mode| mode.map(TextEdit::new)),
    };
    state.error = None;
}

fn color(value: &str) -> Option<rune::Color> {
    value.is_ascii().then(|| rune::color::hex(value)).flatten()
}

fn save(s: &mut App, tx: &mut Tx) {
    let state = s.kernel.slots.get_mut(&EDITOR);
    let name = state.name.text.trim().to_owned();
    if name.is_empty() { state.error = Some("Enter a theme name."); return; }
    if state.colors.iter().flatten().any(|field| color(field.text.trim()).is_none()) {
        state.error = Some("Enter a valid hex color for every field, such as #7c9cff.");
        return;
    }
    let id = state.selected.clone().unwrap_or_else(|| {
        let mut n = 1;
        while state.themes.iter().any(|t| t.id == format!("custom:theme-{n}")) { n += 1; }
        format!("custom:theme-{n}")
    });
    let theme = Theme { id: id.clone(), name, colors: std::array::from_fn(|m| std::array::from_fn(|i| state.colors[m][i].text.trim().to_owned())) };
    if let Some(old) = state.themes.iter_mut().find(|t| t.id == id) { *old = theme.clone(); } else { state.themes.push(theme.clone()); }
    state.selected = Some(id.clone());
    state.error = None;
    let saved = serde_json::to_value(&state.themes).unwrap_or(Value::Null);
    crate::storage::set_json(NAMESPACE, STORE, &saved);
    register(&theme);
    s.set_theme(&id, tx);
}

fn button(p: &Pal, key: String, label: &str) -> El {
    row().key(key).role("button").label(label.to_owned()).h(28.0).px(8.0).center_y().radius(5.0)
        .focus_ring(1.0, 1.0, p.accent).hover(p.hover).child(text(label.to_owned()).font(TextStyle::new(12.0, 600.0)).color(p.text))
}

pub(crate) fn view(s: &App, p: &Pal) -> El {
    let state = s.kernel.slots.get(&EDITOR);
    let mode = usize::from(state.dark);
    let field = |key: String, label: &str, edit: &TextEdit, mode: usize, index: usize| {
        text_input(edit, TextStyle::new(13.0, 440.0)).key(key).label(label.to_owned()).single_line().max_len(9)
            .w(120.0).h(28.0).px(7.0).center_y().border(1.0, p.border).fill(p.bg_base).radius(5.0)
            .color(p.text).caret(p.text, p.pressed).on_edit(move |s: &mut App| &mut s.kernel.slots.get_mut(&EDITOR).colors[mode][index])
    };
    let mut content = col().key("custom-theme-editor").w_full().gap(10.0).pt(16.0)
        .child(text("Custom themes").font(TextStyle::new(14.0, 600.0)).color(p.text))
        .child(text("Create a theme with separate light and dark colors. Save to apply it and add it to the theme picker.").font(TextStyle::new(12.0, 400.0)).color(p.muted).wrap());
    let mut choices = col().w_full().gap(2.0).items_start().child(button(p, "custom-theme-new".into(), "New theme").on_press(|s: &mut App, tx: &mut Tx| { edit(s, None); tx.instant(); }));
    for theme in &state.themes {
        let id = theme.id.clone();
        choices = choices.child(button(p, format!("custom-theme-select-{id}"), &theme.name).on_press(move |s: &mut App, tx: &mut Tx| { edit(s, Some(&id)); tx.instant(); }));
    }
    content = content.child(choices);
    let name = text_input(&state.name, TextStyle::new(13.0, 440.0)).key("custom-theme-name").label("Theme name").placeholder("Theme name", p.muted)
        .single_line().max_len(80).w_full().h(28.0).px(7.0).center_y().border(1.0, p.border).fill(p.bg_base).radius(5.0)
        .color(p.text).caret(p.text, p.pressed).on_edit(|s: &mut App| &mut s.kernel.slots.get_mut(&EDITOR).name);
    content = content.child(name);
    let mut modes = row().gap(6.0);
    for (dark, label) in [(false, "Light"), (true, "Dark")] {
        let b = button(p, format!("custom-theme-mode-{label}"), label);
        modes = modes.child(if state.dark == dark { b.fill(p.pressed) } else { b }.on_press(move |s: &mut App, tx: &mut Tx| { s.kernel.slots.get_mut(&EDITOR).dark = dark; tx.instant(); }));
    }
    content = content.child(modes);
    for (i, (label, _)) in FIELDS.iter().enumerate() {
        let color = color(state.colors[mode][i].text.trim()).unwrap_or(p.bg_base);
        content = content.child(row().w_full().gap(10.0).center_y()
            .child(text(*label).font(TextStyle::new(13.0, 440.0)).color(p.text).grow(1.0))
            .child(el().size(20.0, 20.0).radius(4.0).fill(color).border(1.0, p.border))
            .child(field(format!("custom-theme-color-{mode}-{i}"), label, &state.colors[mode][i], mode, i)));
    }
    content.children(state.error.map(|error| text(error).font(TextStyle::new(12.0, 400.0)).color(p.danger).wrap().role("alert")))
        .child(button(p, "custom-theme-save".into(), "Save and apply").fill(p.layer2).on_press(save))
}
