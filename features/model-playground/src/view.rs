//! Model Playground workspace, with request editing and a response preview.

use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::field;
use opencode_ui::widgets::{self, BODY, BODY_MED, LABEL, button};
use rune::{El, Image, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{ButtonVariant, TextArea, TextInput};

use crate::{Kind, Mode, ModelPlaygroundHost, RequestState, ValueKind};

const MONO: TextStyle = TextStyle::new(12.0, 430.0).mono().lh(18.0);
pub(crate) const MONO_SMALL: TextStyle = TextStyle::new(11.0, 430.0).mono().lh(16.0);
const SIDEBAR_WIDTH: f32 = 264.0;
const SETTINGS_PADDING: f32 = 16.0;
const SETTINGS_GAP: f32 = 12.0;
const SCROLL: ScrollSpec = ScrollSpec {
    stick_bottom: false,
};

pub fn workspace<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal, width: f32, height: f32) -> El {
    let sidebar = width >= 1000.0;
    let stacked = width < 720.0;
    let compact = stacked || height < 460.0;
    let mut popovers = Vec::new();
    let settings_width = if sidebar { SIDEBAR_WIDTH } else { width };
    let config = settings(
        s,
        p,
        settings_width,
        sidebar || width < 540.0,
        &mut popovers,
    );
    let panes = content(s, p, stacked);
    let body = if sidebar {
        row()
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .child(
                col()
                    .w(SIDEBAR_WIDTH)
                    .h_full()
                    .fill(p.bg_deep)
                    .scroll(SCROLL)
                    .child(config),
            )
            .child(el().w(1.0).h_full().fill(p.border_muted))
            .child(panes.w(0.0).h_full().grow(1.0))
    } else if compact {
        col()
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(SCROLL)
            .child(
                col()
                    .w_full()
                    .child(config)
                    .child(panes.h(if stacked { 640.0 } else { 320.0 })),
            )
    } else {
        col()
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .child(config)
            .child(panes.grow(1.0))
    };
    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(body)
        .child(el().w_full().h(1.0).fill(p.border_muted))
        .child(footer(s, p))
        .children(popovers)
}

fn settings<H: ModelPlaygroundHost + 'static>(
    s: &H,
    p: &Pal,
    width: f32,
    stacked: bool,
    popovers: &mut Vec<El>,
) -> El {
    use crate::Target;

    let target = s.playground().target();
    let mut sources = row().gap(4.0);
    for (source, label) in [
        (Target::Custom, "Custom endpoint"),
        (Target::Configured, "qcode"),
    ] {
        let variant = if target == source {
            ButtonVariant::Neutral
        } else {
            ButtonVariant::Ghost
        };
        sources = sources.child(
            button(label, variant)
                .on_press_tx(move |s: &mut H, tx: &mut Tx| crate::set_target(s, source, tx))
                .build(kit(p))
                .key(source.id())
                .focus_selected(target == source),
        );
    }
    let inner_width = width - 2.0 * SETTINGS_PADDING;
    let picker_width = if stacked {
        inner_width
    } else {
        (inner_width - SETTINGS_GAP) / 2.0
    };
    let (left, right) = match target {
        Target::Custom => (
            connection(s, p).key("custom-connection"),
            controls(s, p).key("custom-model"),
        ),
        Target::Configured => (
            kinds::<H>(s, p).key("configured-kind"),
            crate::configured::picker(s, p, picker_width, popovers).key("configured-model"),
        ),
    };
    let fields = if stacked {
        col().w_full().gap(SETTINGS_GAP).child(left).child(right)
    } else {
        row()
            .w_full()
            .gap(SETTINGS_GAP)
            .child(left.w(0.0).grow(1.0))
            .child(right.w(0.0).grow(1.0))
    };
    col()
        .key("model-playground-settings")
        .w_full()
        .padding(SETTINGS_PADDING)
        .gap(SETTINGS_GAP)
        .child(text("Model settings").font(BODY_MED).color(p.text))
        .child(labeled(p, "Connection", sources))
        .child(fields)
}

fn connection<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.playground();
    let base = TextInput::new(&state.base_url)
        .width(None)
        .placeholder("https://api.openai.com/v1")
        .label("Base URL")
        .spellcheck(false)
        .on_edit(|s: &mut H| &mut s.playground_mut().base_url)
        .on_change(|s: &mut H, tx: &mut Tx| {
            s.playground_mut().problem = None;
            tx.instant();
        })
        .on_key(|s: &mut H, ev, tx| crate::key(s, ev, tx))
        .build(kit(p))
        .key("model-playground-base");
    let reveal = state.reveal_key;
    let key = TextInput::new(&state.api_key)
        .secure()
        .revealed(reveal)
        .width(None)
        .placeholder("sk-...")
        .label("API key")
        .spellcheck(false)
        .on_edit(|s: &mut H| &mut s.playground_mut().api_key)
        .on_change(|s: &mut H, tx: &mut Tx| {
            s.playground_mut().problem = None;
            tx.instant();
        })
        .on_key(|s: &mut H, ev, tx| crate::key(s, ev, tx))
        .build(kit(p))
        .key("model-playground-api-key");
    let reveal_button = button(if reveal { "Hide" } else { "Show" }, ButtonVariant::Ghost)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| crate::set_reveal(s, !reveal, tx))
        .build(kit(p))
        .key("model-playground-reveal");
    col()
        .w_full()
        .gap(12.0)
        .child(labeled(p, "Base URL", base))
        .child(labeled(
            p,
            "API key (stored locally)",
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(key.w(0.0).grow(1.0).min_w(0.0))
                .child(reveal_button),
        ))
}

pub(crate) fn labeled(p: &Pal, label: &str, control: El) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(text(label.to_owned()).font(LABEL).color(p.muted))
        .child(control)
}

fn kinds<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let mut kinds = row().gap(4.0);
    for kind in Kind::ALL {
        kinds = kinds.child(kind_button::<H>(
            p,
            kind,
            s.playground().kind == kind,
            s.playground().target() == crate::Target::Configured,
        ));
    }
    labeled(p, "Endpoint type", kinds)
}

fn controls<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.playground();
    let model = TextInput::new(&state.model)
        .width(None)
        .placeholder("Model id")
        .label("Model")
        .spellcheck(false)
        .on_edit(|s: &mut H| &mut s.playground_mut().model)
        .on_change(|s: &mut H, tx: &mut Tx| {
            s.playground_mut().model_changed();
            tx.instant();
        })
        .on_key(|s: &mut H, ev, tx| crate::key(s, ev, tx))
        .build(kit(p))
        .key("model-playground-model");
    col()
        .w_full()
        .gap(12.0)
        .child(kinds(s, p))
        .child(labeled(p, "Model", model))
}

fn kind_button<H: ModelPlaygroundHost + 'static>(
    p: &Pal,
    kind: Kind,
    selected: bool,
    configured: bool,
) -> El {
    let variant = if selected {
        ButtonVariant::Neutral
    } else {
        ButtonVariant::Ghost
    };
    button(
        if kind == Kind::Chat && configured {
            "Text"
        } else {
            kind.label()
        },
        variant,
    )
    .on_press_tx(move |s: &mut H, tx: &mut Tx| crate::set_kind(s, kind, tx))
    .build(kit(p))
    .key(format!("model-playground-kind-{}", kind.id()))
}

fn content<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal, stacked: bool) -> El {
    let request = request(s, p);
    let response = response(s, p);
    let panes = if stacked {
        col()
            .child(request.h(0.0).grow(1.0))
            .child(el().w_full().h(1.0).fill(p.border_muted))
            .child(response.h(0.0).grow(1.0))
    } else {
        row()
            .child(request.w(0.0).grow(1.0))
            .child(el().w(1.0).h_full().fill(p.border_muted))
            .child(response.w(0.0).grow(1.0))
    };
    panes.w_full().shrink().min_h(0.0).min_w(0.0)
}

fn request<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let mode = s.playground().mode;
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text("Request")
                .font(BODY_MED)
                .color(p.text)
                .grow(1.0)
                .shrink(),
        )
        .child(mode_button::<H>(p, "JSON", Mode::Raw, mode == Mode::Raw))
        .child(mode_button::<H>(
            p,
            "Builder",
            Mode::Builder,
            mode == Mode::Builder,
        ));
    let body = match mode {
        Mode::Raw => raw_editor::<H>(s, p),
        Mode::Builder => builder_editor::<H>(s, p),
    };
    col()
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(8.0)
        .child(head.h(28.0))
        .child(body)
}

fn mode_button<H: ModelPlaygroundHost + 'static>(
    p: &Pal,
    label: &str,
    mode: Mode,
    selected: bool,
) -> El {
    let variant = if selected {
        ButtonVariant::Neutral
    } else {
        ButtonVariant::Ghost
    };
    button(label, variant)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| crate::set_mode(s, mode, tx))
        .build(kit(p))
        .key(format!(
            "model-playground-mode-{}",
            if mode == Mode::Raw { "raw" } else { "builder" }
        ))
}

fn raw_editor<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let input = field(&s.playground().body, MONO)
        .key("model-playground-body")
        .label_static("Request JSON")
        .spellcheck(false)
        .placeholder("{ }", p.faint)
        .selection_style(p.field_selection)
        .color(p.text)
        .line_home_end(true)
        .nowrap()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .on_edit(|s: &mut H| &mut s.playground_mut().body)
        .on_input_change(|s: &mut H, tx: &mut Tx| {
            s.playground_mut().problem = None;
            tx.instant();
        })
        .on_input_key(|s: &mut H, ev, tx| crate::key(s, ev, tx));
    col()
        .key("model-playground-request-editor")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.standard.surface)
        .border(1.0, p.border)
        .scroll_xy()
        .child(input)
}

fn builder_editor<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let builder = &s.playground().builder;
    let body = col()
        .w_full()
        .gap(12.0)
        .children(builder.error.as_ref().map(|error| {
            text(error.clone())
                .role("alert")
                .font(BODY)
                .color(p.danger)
                .wrap()
        }))
        .children(
            builder
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| builder_row::<H>(p, field, index)),
        )
        .child(add_row(s, p));
    col()
        .key("model-playground-builder")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(SCROLL)
        .child(body)
}

fn builder_row<H: ModelPlaygroundHost + 'static>(
    p: &Pal,
    entry: &crate::builder::Field,
    index: usize,
) -> El {
    let name = &entry.key;
    let label = format!("Value for {name}");
    let changed = |s: &mut H, tx: &mut Tx| crate::builder_changed(s, tx);
    let value = if uses_multiline(entry.kind, &entry.value) {
        multiline_value(&entry.value, &label, "Value")
            .on_edit(move |s: &mut H| s.playground_mut().builder.field_mut(index))
            .on_change(changed)
            .build(kit(p))
    } else {
        scalar_value(&entry.value, &label, "Value")
            .on_edit(move |s: &mut H| s.playground_mut().builder.field_mut(index))
            .on_change(changed)
            .build(kit(p))
    };
    let remove = el()
        .key("remove")
        .role("button")
        .label(format!("Remove {name}"))
        .size(28.0, 28.0)
        .center()
        .radius(5.0)
        .hover(p.hover)
        .press(p.pressed)
        .child(icon(&widgets::DIALOG_CLOSE, 16.0).color(p.icon_muted))
        .on_press_tx(move |s: &mut H, tx: &mut Tx| crate::remove_field(s, index, tx));
    let tools = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(name.clone())
                .font(MONO_SMALL)
                .color(p.text)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .child(type_button::<H>(p, entry.kind, move |s, tx| {
            crate::cycle_field_kind(s, index, tx)
        }))
        .child(remove);
    col()
        .key(format!("model-playground-field-{name}"))
        .w_full()
        .gap(4.0)
        .child(tools)
        .child(value.key("value"))
}

fn type_button<H: ModelPlaygroundHost + 'static>(
    p: &Pal,
    kind: ValueKind,
    cycle: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    button(kind.label(), ButtonVariant::Ghost)
        .on_press_tx(cycle)
        .build(kit(p))
        .key("type")
        .w(72.0)
        .label(format!("Field type: {}. Change type", kind.label()))
}

fn uses_multiline(kind: ValueKind, edit: &TextEdit) -> bool {
    kind == ValueKind::Json || (kind == ValueKind::String && edit.text.contains('\n'))
}

fn multiline_value(edit: &TextEdit, label: &str, placeholder: &str) -> TextArea {
    TextArea::new(edit)
        .width(None)
        .auto_grow(3, 8)
        .scroll_bar(true)
        .reveal_caret_on_focus(true)
        .label(label)
        .placeholder(placeholder)
        .spellcheck(false)
}

fn scalar_value(edit: &TextEdit, label: &str, placeholder: &str) -> TextInput {
    TextInput::new(edit)
        .width(None)
        .text_style(MONO)
        .height(32.0)
        .label(label)
        .placeholder(placeholder)
        .spellcheck(false)
}

fn add_row<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let builder = &s.playground().builder;
    let name = scalar_value(&builder.new_key, "New field name", "Field name")
        .on_edit(|s: &mut H| &mut s.playground_mut().builder.new_key)
        .build(kit(p))
        .key("new-key")
        .w(0.0)
        .grow(1.0)
        .min_w(0.0);
    let value = if uses_multiline(builder.new_kind, &builder.new_value) {
        multiline_value(&builder.new_value, "New field value", "Value")
            .on_edit(|s: &mut H| &mut s.playground_mut().builder.new_value)
            .build(kit(p))
    } else {
        scalar_value(&builder.new_value, "New field value", "Value")
            .on_edit(|s: &mut H| &mut s.playground_mut().builder.new_value)
            .on_submit(|s: &mut H, tx: &mut Tx| crate::add_field(s, tx))
            .build(kit(p))
    };
    let kind = type_button::<H>(p, builder.new_kind, |s, tx| crate::cycle_new_kind(s, tx));
    let add = button("Add field", ButtonVariant::Neutral)
        .on_press_tx(|s: &mut H, tx: &mut Tx| crate::add_field(s, tx))
        .build(kit(p))
        .key("add");
    col()
        .key("model-playground-new-field")
        .w_full()
        .gap(6.0)
        .pt(8.0)
        .child(el().w_full().h(1.0).fill(p.border_muted))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(name)
                .child(kind)
                .child(add),
        )
        .child(value.key("new-value"))
}

fn response<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.playground();
    let head = row().w_full().gap(8.0).center_y().child(
        text("Response")
            .font(BODY_MED)
            .color(p.text)
            .grow(1.0)
            .shrink(),
    );
    let body = match &state.request {
        RequestState::Idle => col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .justify_center()
            .child(
                text("Send a request to see the reply.")
                    .font(BODY)
                    .color(p.faint),
            ),
        RequestState::Sending { .. } => col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .justify_center()
            .child(widgets::status_row(
                p,
                "model-playground-sending",
                "Waiting for the model...",
            )),
        RequestState::Done { reply, .. } => done::<H>(s, p, reply),
    };
    col()
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(8.0)
        .child(head.h(28.0))
        .child(body)
}

fn done<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal, reply: &crate::Reply) -> El {
    let failed = reply.error.is_some() || !reply.ok();
    let status = reply.summary();
    let mut body = col().w_full().grow(1.0).shrink().min_h(0.0).gap(8.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                text(status)
                    .font(MONO_SMALL)
                    .color(if failed { p.danger } else { p.success }),
            )
            .child(
                text(reply.content_type.clone())
                    .font(MONO_SMALL)
                    .color(p.faint)
                    .truncate()
                    .grow(1.0)
                    .shrink(),
            ),
    );
    if let Some(error) = &reply.error {
        body = body.child(
            text(error.clone())
                .role("alert")
                .font(BODY)
                .color(p.danger)
                .wrap(),
        );
    }
    if let Some(image) = &s.playground().image {
        body = body.child(image_view(p, image));
    }
    if s.playground().kind == Kind::Decision
        && let Some(cards) = crate::decision::cards(&reply.body, p)
    {
        body = body.child(cards);
    }
    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(SCROLL)
        .child(body.child(response_field::<H>(s, p).h(260.0)))
}

fn response_field<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let input = field(&s.playground().response_text, MONO)
        .key("model-playground-response")
        .label_static("Response body")
        .spellcheck(false)
        .selection_style(p.field_selection)
        .color(p.text)
        .line_home_end(true)
        .nowrap()
        .read_only(true)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .on_edit(|s: &mut H| &mut s.playground_mut().response_text);
    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.standard.surface)
        .border(1.0, p.border)
        .scroll_xy()
        .child(input)
}

fn image_view(p: &Pal, image: &Image) -> El {
    if !image.is_ready() {
        return col().w_full().child(widgets::status_row(
            p,
            "model-playground-image-loading",
            "Decoding image...",
        ));
    }
    let meta = image
        .size()
        .map(|[w, h]| format!("{w} x {h}"))
        .unwrap_or_default();
    col()
        .w_full()
        .gap(4.0)
        .child(
            el().key("model-playground-image")
                .w_full()
                .h(240.0)
                .radius(6.0)
                .clip_soft(0.0)
                .pixels_fit(image.pixels(), rune::SurfaceFit::Fit),
        )
        .child(text(meta).font(MONO_SMALL).color(p.faint))
}

fn footer<H: ModelPlaygroundHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.playground();
    let sending = state.request.is_sending();
    let hint = match state.target() {
        crate::Target::Configured => format!("POST {}", state.kind.configured_path()),
        crate::Target::Custom => {
            let endpoint = state.endpoint();
            if endpoint.is_empty() {
                "Paste a base URL to begin.".to_owned()
            } else {
                format!("POST {endpoint}")
            }
        }
    };
    let bar = row().w_full().px(16.0).py(10.0).gap(8.0).center_y().child(
        row()
            .gap(6.0)
            .center_y()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .child(text(hint).font(MONO_SMALL).color(p.faint).truncate()),
    );
    let send = button(
        if sending { "Sending..." } else { "Send" },
        ButtonVariant::Submit,
    )
    .disabled(sending)
    .on_press_tx(|s: &mut H, tx: &mut Tx| crate::send(s, tx))
    .build(kit(p))
    .key("model-playground-send");
    col()
        .w_full()
        .fill(p.bg_deep)
        .children(state.problem.as_ref().map(|problem| {
            text(problem.clone())
                .role("alert")
                .font(BODY)
                .color(p.danger)
                .wrap()
                .w_full()
                .px(16.0)
                .pt(8.0)
        }))
        .child(bar.child(send))
}
