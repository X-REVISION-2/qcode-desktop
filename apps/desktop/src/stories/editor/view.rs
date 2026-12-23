use rune::{Color, El, Key, TextEdit, TextStyle, Tx, col, el, icon, row, text, text_input};

use super::{CANVAS, Elements, HANDLE_SIZE, Node, Reset, State, drag, inspect, model, state, state_mut};
use crate::{App, palette::Pal};
use model::{Field, Profile};

const BODY: TextStyle = TextStyle::new(12.0, 400.0);
const LABEL: TextStyle = TextStyle::new(12.0, 600.0);
const PIN: Option<f32> = Some(0.0);

pub(crate) fn stage(s: &App, p: &Pal, content: El, width: f32) -> El {
    let editor = state(s);
    if !editor.has_story() || !super::visible() {
        return content;
    }
    let editing = editor.editing();
    let preview = model::surface(
        s,
        model::STAGE,
        el().key("playground-editable-stage").w_full().h_full().child(content),
    );
    let mut canvas = el()
        .key(CANVAS)
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .h_full()
        .clip_soft(0.0)
        .child(if editing { preview.inert() } else { preview });
    if editing {
        canvas = canvas.child(
            el().key("playground-canvas-input")
                .pin(PIN, PIN, PIN, PIN)
                .raise()
                .focusable(true)
                .tab_index(0)
                .label("Preview. Click to inspect.")
                .on_drag(|s: &mut App, d, tx| drag(s, d, tx))
                .on_key(canvas_key),
        );
        canvas = canvas.children(selection(editor, p));
    }
    let panel = editing.then(|| inspector(editor, p, width));
    let work = if width >= 570.0 {
        row().grow(1.0).min_h(0.0).w_full().child(canvas).children(panel)
    } else {
        col().grow(1.0).min_h(0.0).w_full().child(canvas).children(panel)
    };
    col()
        .key("playground-editor")
        .w_full()
        .h_full()
        .child(toolbar(editor, p))
        .child(work)
}

fn canvas_key(s: &mut App, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let editor = state_mut(s);
    let amount = if event.mods.shift { 10.0 } else { 1.0 };
    let handled = match event.key {
        Key::Escape => editor.cancel(),
        Key::Left => editor.nudge(-amount, 0.0),
        Key::Right => editor.nudge(amount, 0.0),
        Key::Up => editor.nudge(0.0, -amount),
        Key::Down => editor.nudge(0.0, amount),
        _ if event.is_command('z') => {
            editor.history(!event.mods.shift);
            true
        }
        _ => false,
    };
    if handled {
        tx.instant();
    }
    handled
}

fn button(p: &Pal, key: impl Into<String>, label: &str) -> El {
    let key: String = key.into();
    row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .h(26.0)
        .min_h(26.0)
        .px(7.0)
        .center_y()
        .gap(5.0)
        .radius(5.0)
        .focus_ring(1.0, 1.0, p.accent)
        .hover(p.hover)
        .child(text(label).font(LABEL).color(p.text).truncate())
}

fn action(p: &Pal, key: &str, label: &str, f: fn(&mut State)) -> El {
    button(p, key, label).on_press(move |s: &mut App, tx: &mut rune::Tx| {
        f(state_mut(s));
        tx.instant();
    })
}

fn toolbar(editor: &State, p: &Pal) -> El {
    let editing = editor.editing();
    let mut toolbar = row()
        .key("playground-edit-toolbar")
        .w_full()
        .h(34.0)
        .min_h(34.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .fill(p.bg_deep)
        .child(
            button(p, "playground-edit-toggle", if editing { "Interact" } else { "Edit" }).on_press(
                move |s: &mut App, tx: &mut rune::Tx| {
                    state_mut(s).toggle();
                    if !editing {
                        inspect(tx, None);
                    }
                    tx.instant();
                },
            ),
        );
    if editing {
        toolbar = toolbar
            .child(action(p, "playground-undo", "Undo", |e| e.history(true)))
            .child(action(p, "playground-redo", "Redo", |e| e.history(false)))
            .child(action(p, "playground-reset-draft", "Reset draft", |e| {
                e.reset(Reset::Variant)
            }))
            .children(editor.has_live_changes().then(|| {
                action(p, "playground-apply-review", "Apply to Qcode", State::begin_review).fill(p.layer2)
            }));
    }
    toolbar
}

fn field(p: &Pal, key: &'static str, edit: &TextEdit, hint: &str, access: fn(&mut App) -> &mut TextEdit) -> El {
    text_input(edit, BODY)
        .key(key)
        .label(hint.to_owned())
        .placeholder(hint, p.muted)
        .color(p.text)
        .caret(p.text, p.pressed)
        .single_line()
        .max_len(96)
        .w_full()
        .min_w(0.0)
        .h(28.0)
        .px(7.0)
        .center_y()
        .border(1.0, p.ring)
        .fill(p.bg_base)
        .radius(5.0)
        .on_edit(access)
}

fn section(p: &Pal, name: &str) -> El {
    text(name).font(LABEL).color(p.text)
}

fn hint(p: &Pal, message: &str) -> El {
    text(message).font(BODY).color(p.muted).wrap()
}

fn inspector(editor: &State, p: &Pal, width: f32) -> El {
    let mut panel = col()
        .key("playground-editor-inspector")
        .px(10.0)
        .py(8.0)
        .gap(7.0)
        .min_h(0.0)
        .fill(p.layer1);
    if width >= 570.0 {
        panel = panel.w(244.0).min_w(244.0).h_full();
    } else {
        panel = panel.w_full().h(240.0).max_h(240.0);
    }
    let contents = if editor.review() {
        review(editor, p)
    } else {
        inspection(editor, p)
    };
    panel.child(contents)
}

fn inspection(editor: &State, p: &Pal) -> El {
    let query = editor.query.text.trim().to_lowercase();
    let matching = editor
        .nodes
        .iter()
        .filter(|node| editor.elements == Elements::All || node.target.is_some())
        .filter(|n| {
            query.is_empty()
                || n.name.to_lowercase().contains(&query)
                || n.path.to_lowercase().contains(&query)
                || n.target
                    .as_deref()
                    .and_then(model::target)
                    .is_some_and(|target| target.label.to_lowercase().contains(&query))
        });
    let nodes = matching.map(|node| tree_row(editor, p, node));
    let tree = col()
        .key("playground-node-tree")
        .w_full()
        .min_h(52.0)
        .grow(1.0)
        .gap(1.0)
        .scroll(rune::ScrollSpec::default())
        .children(nodes);
    let mut fields = col()
        .key("playground-properties")
        .w_full()
        .min_h(0.0)
        .gap(6.0)
        .scroll(rune::ScrollSpec::default());
    if let Some(node) = editor.node() {
        let [w, h] = node.local_size;
        let title = editor.target().map_or(node.name.as_str(), |(target, _)| target.label);
        let parent = node
            .parent
            .as_ref()
            .and_then(|path| editor.nodes.iter().find(|node| &node.path == path));
        fields = fields.child(section(p, title)).child(hint(
            p,
            &format!("{} · {w:.0} × {h:.0} pt", parent.map_or("Preview", |n| n.name.as_str())),
        ));
        fields = fields.child(match editor.target() {
            Some((target, id)) => properties(editor, p, target, id),
            None => hint(p, "This element is available for inspection."),
        });
    } else {
        fields = fields.child(hint(p, "Select an element in the preview or the list."));
    }
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .gap(6.0)
        .child(
            row()
                .gap(3.0)
                .child(elements_filter(p, editor, "Editable", Elements::Editable))
                .child(elements_filter(p, editor, "All elements", Elements::All)),
        )
        .child(field(
            p,
            "playground-node-filter",
            &editor.query,
            "Find an element",
            |s| &mut state_mut(s).query,
        ))
        .child(tree)
        .child(fields.max_h(360.0))
        .children(editor.message.map(|message| hint(p, message)))
}

fn elements_filter(p: &Pal, editor: &State, label: &str, scope: Elements) -> El {
    button(p, format!("playground-elements-{label}"), label)
        .fill(if editor.elements == scope {
            p.pressed
        } else {
            Color::TRANSPARENT
        })
        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
            state_mut(s).elements = scope;
            tx.instant();
        })
}

fn tree_row(editor: &State, p: &Pal, node: &Node) -> El {
    let path = node.path.clone();
    let selected = editor.selection.as_ref() == Some(&path);
    let target = node.target.as_deref().and_then(model::target);
    let ink = if target.is_some() || selected { p.text } else { p.muted };
    let name = target.map_or(node.name.as_str(), |target| {
        if target.id == "timeline.row" {
            &node.name
        } else {
            target.label
        }
    });
    row()
        .key(format!("playground-element/{path}"))
        .role("button")
        .label(name.to_owned())
        .w_full()
        .min_h(23.0)
        .pl(if editor.elements == Elements::All {
            5.0 + 8.0 * node.depth.min(10) as f32
        } else {
            5.0
        })
        .pr(4.0)
        .center_y()
        .radius(4.0)
        .hover(p.hover)
        .fill(if selected { p.pressed } else { Color::TRANSPARENT })
        .child(text(name).font(BODY).color(ink).truncate())
        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
            state_mut(s).select(path.clone());
            tx.focus("playground-canvas-input", true);
            tx.instant();
        })
}

fn properties(editor: &State, p: &Pal, target: model::Target, id: &str) -> El {
    let patch = editor.patch(target, id);
    let free = patch.free == Some(true);
    let mut list = col()
        .w_full()
        .gap(4.0)
        .children(target.can_float.then(|| {
            button(
                p,
                "playground-placement",
                if free { "Use parent layout" } else { "Free placement" },
            )
            .on_press(|s: &mut App, tx: &mut rune::Tx| {
                state_mut(s).placement();
                tx.focus("playground-canvas-input", true);
                tx.instant();
            })
        }))
        .child(action(p, "playground-reset-element", "Reset element", |e| {
            e.reset(Reset::Element)
        }));
    if let Some(field) = editor.property {
        list = list.child(value_editor(editor, p, field));
    }
    let fields: Vec<_> = Field::ALL
        .into_iter()
        .filter(|field| field.allows(target, free))
        .collect();
    for pair in fields.chunks(2) {
        list = list.child(
            row()
                .key(format!("playground-properties-{:?}", pair[0]))
                .w_full()
                .gap(3.0)
                .children(pair.iter().map(|&field| {
                    let label = match patch.get(field) {
                        Some(value) => format!("{}  {value}", field.label()),
                        None => field.label().into(),
                    };
                    button(p, format!("playground-field-{field:?}"), &label)
                        .w(112.0)
                        .min_w(0.0)
                        .shrink()
                        .fill(if editor.property == Some(field) {
                            p.pressed
                        } else {
                            Color::TRANSPARENT
                        })
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                            state_mut(s).select_field(field);
                            tx.focus("playground-value", true);
                            tx.instant();
                        })
                })),
        );
    }
    list
}

fn value_editor(editor: &State, p: &Pal, property: Field) -> El {
    let prompt = match property {
        Field::Glyph => "Search bundled icons",
        Field::Family => "Font family",
        Field::Alignment => "Start, Center, End, or Stretch",
        Field::Effect => "Off, Aura, Glow, Neon, Pulse, or Electric",
        Field::EffectIntensity => "0–3",
        Field::EffectRadius => "1–64",
        _ if property.is_color() => "#RRGGBB or #RRGGBBAA",
        Field::Weight => "100–900",
        _ => "Points",
    };
    let input = field(p, "playground-value", &editor.value, prompt, |s| {
        &mut state_mut(s).value
    })
    .on_input_change(move |s: &mut App, tx: &mut rune::Tx| {
        if property != Field::Glyph {
            state_mut(s).input();
        }
        tx.instant();
    })
    .on_focus_change(|s: &mut App, focused, _| {
        if !focused {
            state_mut(s).finish_input();
        }
    })
    .on_submit(|s: &mut App, tx: &mut rune::Tx| {
        state_mut(s).finish_input();
        tx.focus("playground-canvas-input", true);
    })
    .on_key_preview(|s: &mut App, ev, tx| {
        if ev.key == Key::Escape && state_mut(s).cancel() {
            tx.instant();
            return true;
        }
        false
    });
    let mut options = col().key("playground-property-editor").w_full().gap(2.0).child(input);
    if property.is_color() {
        let mut swatches = row().gap(4.0).h(23.0).center_y();
        for value in ["#FFFFFF", "#161719", "#FF9D54", "#77AADD", "#82BA83", "#00000000"] {
            let color = model::color(value).unwrap_or(Color::TRANSPARENT);
            swatches = swatches.child(
                el().key(format!("playground-swatch-{value}"))
                    .role("button")
                    .label(value)
                    .help(value)
                    .size(22.0, 20.0)
                    .radius(4.0)
                    .fill(color)
                    .border(1.0, p.ring)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                        state_mut(s).choice(value);
                        tx.instant();
                    }),
            );
        }
        options = options.child(swatches);
    }
    if matches!(property, Field::Family | Field::Alignment | Field::Effect) {
        let choices: Vec<_> = match property {
            Field::Family => model::fonts().collect(),
            Field::Effect => model::AURA_STYLES.into(),
            _ => model::alignments().into(),
        };
        options = options.children(choices.chunks(3).map(|names| {
            row().gap(3.0).children(names.iter().map(|&name| {
                button(p, format!("playground-choice-{name}"), name).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    state_mut(s).choice(name);
                    tx.instant();
                })
            }))
        }));
    }
    if property == Field::Glyph {
        let query = editor.value.text.trim().to_lowercase();
        let icons = model::glyphs()
            .filter(|(name, _)| name.to_lowercase().contains(&query))
            .map(|(name, glyph)| {
                row()
                    .key(format!("playground-icon-{name}"))
                    .role("button")
                    .label(name)
                    .h(24.0)
                    .px(5.0)
                    .gap(5.0)
                    .center_y()
                    .hover(p.hover)
                    .child(icon(glyph, 14.0).color(p.text))
                    .child(text(name).font(BODY).color(p.text))
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                        state_mut(s).choice(name);
                        tx.instant();
                    })
            });
        options = options.child(
            col()
                .key("playground-icon-results")
                .w_full()
                .max_h(132.0)
                .scroll(rune::ScrollSpec::default())
                .children(icons),
        );
    }
    options.child(action(p, "playground-reset-property", "Reset property", |e| {
        e.reset(Reset::Property)
    }))
}

fn review(editor: &State, p: &Pal) -> El {
    col()
        .key("playground-review")
        .w_full()
        .h_full()
        .gap(8.0)
        .scroll(rune::ScrollSpec::default())
        .child(section(p, "Apply to your Qcode profile"))
        .child(hint(p, "These changes will update all your Qcode windows."))
        .children(
            editor
                .review_rows()
                .iter()
                .map(|change| text(change).font(BODY).color(p.text).wrap()),
        )
        .child(
            row()
                .gap(4.0)
                .child(action(p, "playground-confirm", "Apply", State::apply).fill(p.layer2))
                .child(action(p, "playground-cancel", "Cancel", |e| {
                    e.cancel();
                })),
        )
}

fn selection(editor: &State, p: &Pal) -> Vec<El> {
    let Some(node) = editor.node() else { return Vec::new() };
    let scale = editor.canvas_scale.max(0.1);
    let rect = node.visible;
    if rect[2] <= 0.0 || rect[3] <= 0.0 {
        return Vec::new();
    }
    let x = (rect[0] - editor.canvas[0]) / scale;
    let y = (rect[1] - editor.canvas[1]) / scale;
    let w = rect[2] / scale;
    let h = rect[3] / scale;
    let accent = p.accent;
    let outline = el()
        .key("playground-outline")
        .absolute(x, y)
        .unmirrored()
        .size(w, h)
        .raise()
        .border(1.0, accent)
        .inert();
    let mut layers = vec![outline];
    if let Some((target, id)) = editor.target() {
        if editor.patch(target, id).free == Some(true) {
            layers.push(handle("playground-move", x, y, accent));
        }
        layers.push(handle(
            "playground-resize",
            x + w - HANDLE_SIZE,
            y + h - HANDLE_SIZE,
            accent,
        ));
    }
    layers
}

fn handle(key: &str, x: f32, y: f32, accent: Color) -> El {
    el().key(key)
        .absolute(x, y)
        .unmirrored()
        .size(HANDLE_SIZE, HANDLE_SIZE)
        .radius(2.0)
        .fill(accent)
        .raise()
        .inert()
}

pub(crate) fn settings(s: &App, p: &Pal) -> Option<El> {
    let profile = &state(s).profile;
    if profile.active.is_empty() && profile.previous.is_empty() {
        return None;
    }
    Some(
        col()
            .key("playground-profile-settings")
            .w_full()
            .gap(6.0)
            .pt(10.0)
            .child(section(p, "Playground overrides"))
            .child(
                row()
                    .gap(4.0)
                    .child(
                        button(
                            p,
                            "playground-profile-toggle",
                            if profile.disabled {
                                "Enable overrides"
                            } else {
                                "Disable overrides"
                            },
                        )
                        .on_press(|s: &mut App, _: &mut rune::Tx| state_mut(s).update_profile(Profile::toggle)),
                    )
                    .child(
                        button(p, "playground-profile-restore", "Restore previous revision")
                            .on_press(|s: &mut App, _: &mut rune::Tx| state_mut(s).update_profile(Profile::restore)),
                    ),
            )
            .children(state(s).message.map(|message| hint(p, message))),
    )
}
