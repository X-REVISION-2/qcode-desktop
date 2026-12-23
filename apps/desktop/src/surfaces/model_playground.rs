//! Desktop host adapter for opencode-feature-model-playground (features/model-playground).

pub use opencode_feature_model_playground::*;

use std::{sync::Arc, time::Duration};

pub(super) mod catalog;

use opencode_kernel::{Feature, KernelBuilder, Slot};
use rune::{Cx, El, Key, KeyEvent, Tx, col, el, icon, row, text};

use crate::keymap::Bind;
use crate::palette::Pal;
use crate::widgets::{BODY_MED, DIALOG_CLOSE};

use crate::jobs::Apply;
use crate::{App, Source};

#[derive(Clone, Copy, Default)]
enum Surface {
    #[default]
    App,
    Story,
    OpenModels,
    Models {
        story: Option<(&'static str, &'static str)>,
    },
}

#[derive(Default)]
struct State {
    surface: Surface,
    models: Option<Playground>,
    catalog_owner: Option<catalog::Owner>,
    next_catalog: u64,
}

static MODEL_PLAYGROUND: Slot<State> = Slot::new();

fn state(s: &App) -> &State {
    s.kernel.slots.get(&MODEL_PLAYGROUND)
}

fn state_mut(s: &mut App) -> &mut State {
    s.kernel.slots.get_mut(&MODEL_PLAYGROUND)
}

impl ModelPlaygroundHost for App {
    fn playground(&self) -> &Playground {
        state(self)
            .models
            .as_ref()
            .expect("Models workspace is initialized")
    }

    fn playground_mut(&mut self) -> &mut Playground {
        state_mut(self)
            .models
            .as_mut()
            .expect("Models workspace is initialized")
    }

    fn save_connection(&self, connection: StoredConnection) {
        crate::storage::set_json(STORAGE_NAMESPACE, STORAGE_KEY, &connection.to_json());
    }

    fn refresh_configured_models(&mut self, tx: &mut Tx) {
        catalog::refresh(self, tx);
    }

    fn spawn_job(&mut self, job: PlaygroundJob, tx: &mut Tx) {
        match job {
            PlaygroundJob::Http { id, request } => {
                spawn(self, id, tx, move || {
                    opencode_feature_model_playground::http::execute(request)
                });
            }
            PlaygroundJob::Configured { id, kind, body } => {
                if state(self).catalog_owner != catalog::owner(self) {
                    apply_reply(
                        self,
                        id,
                        failure(0, 0, "The qcode server changed. Refresh the model list."),
                        tx,
                    );
                    return;
                }
                let Source::Live {
                    server,
                    allow_send: true,
                    ..
                } = &*self.source
                else {
                    apply_reply(
                        self,
                        id,
                        failure(
                            0,
                            0,
                            "Generation requires a writable qcode server connection.",
                        ),
                        tx,
                    );
                    return;
                };
                let server = server.clone();
                spawn(self, id, tx, move || {
                    let started = rune::time::Instant::now();
                    let result = server.write_within(
                        "POST",
                        kind.configured_path(),
                        Some(body),
                        Duration::from_secs(120),
                    );
                    let elapsed = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                    match result {
                        Ok(value) => opencode_feature_model_playground::http::configured_reply(
                            kind, value, elapsed,
                        ),
                        Err(error) => {
                            failure(error.status().unwrap_or(0), elapsed, error.to_string())
                        }
                    }
                });
            }
        }
    }
}

fn spawn(s: &mut App, id: u64, tx: &mut Tx, run: impl FnOnce() -> Reply + Send + 'static) {
    let deliver = s.deliverer();
    let started = rune::task::spawn("model-playground-http", move || {
        let reply = run();
        deliver(Box::new(move |s: &mut App, tx: &mut Tx| apply_reply(s, id, reply, tx)) as Apply);
    });
    if let Err(error) = started {
        apply_reply(s, id, failure(0, 0, error.to_string()), tx);
    }
}

fn failure(status: u16, duration_ms: u64, message: impl Into<String>) -> Reply {
    Reply {
        status,
        duration_ms,
        content_type: String::new(),
        body: String::new(),
        image: None,
        error: Some(message.into()),
    }
}

pub(crate) fn prepare_story(stage: &mut App) {
    state_mut(stage).surface = Surface::Story;
}

/// Rune keeps the stage before closing it. Transfer the tab selection to the live window there.
pub(crate) fn keep(stage: &App, real: &mut App, story: Option<(&'static str, &'static str)>) {
    if !matches!(state(stage).surface, Surface::OpenModels) {
        return;
    }
    if state(real).models.is_none() {
        let connection = crate::storage::json(STORAGE_NAMESPACE, STORAGE_KEY)
            .map(|value| StoredConnection::from_json(&value))
            .unwrap_or_default();
        let waker = (*real.waker).clone().unwrap_or_else(|| Arc::new(|| {}));
        state_mut(real).models = Some(Playground::new(connection, waker));
    }
    state_mut(real).surface = Surface::Models { story };
    if real.playground().target() == Target::Configured
        && state(real).catalog_owner != catalog::owner(real)
    {
        catalog::refresh(real, &mut Tx::default());
    }
}

pub(crate) fn shows_models(s: &App) -> bool {
    matches!(state(s).surface, Surface::Models { .. })
}

fn hide_models(s: &mut App, tx: &mut Tx) {
    s.save_connection(s.playground().connection());
    let models = s.playground_mut();
    models.reveal_key = false;
    models.configured.close_pickers();
    state_mut(s).surface = Surface::App;
    tx.blur();
    tx.instant();
}

pub(crate) fn toggle(s: &mut App, tx: &mut Tx) {
    if shows_models(s) {
        hide_models(s, tx);
    } else {
        tx.toggle_playground();
    }
}

pub(crate) fn models_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !shows_models(s) {
        return false;
    }
    let toggle = Bind::Playground.matches_tx(ev, tx);
    if toggle || (ev.key == Key::Escape && !s.playground().configured.picker_open()) {
        if !tx.key_repeat() {
            hide_models(s, tx);
        }
        return true;
    }
    !s.playground().configured.picker_open() && key(s, ev, tx)
}

pub(crate) fn models_view(s: &App, p: &Pal, cx: &Cx<App>) -> El {
    let zoom = *s.zoom;
    let (width, height) = cx.window_size();
    let insets = cx.chrome_insets();
    col()
        .key("models-playground")
        .w_full()
        .h_full()
        .fill(p.bg_base)
        .child(
            tab_bar(p, true)
                .pl((insets.leading / zoom + 12.0).max(12.0))
                .pr((insets.trailing / zoom + 12.0).max(12.0)),
        )
        .child(view::workspace(s, p, width / zoom, height / zoom))
}

pub(crate) fn story_view(s: &App, p: &Pal, content: El) -> El {
    if !matches!(state(s).surface, Surface::Story)
        || (crate::headless() && !crate::app::flag("--playground-editor"))
    {
        return content;
    }
    col()
        .key("ui-playground")
        .w_full()
        .h_full()
        .child(tab_bar(p, false))
        .child(el().w_full().grow(1.0).shrink().min_h(0.0).child(content))
}

fn tab_bar(p: &Pal, models: bool) -> El {
    let tabs = row()
        .role("tablist")
        .label_static("Playground")
        .gap(4.0)
        .child(
            tab(p, "UI", !models).on_press_tx(|s: &mut App, tx: &mut Tx| {
                let Surface::Models { story } = state(s).surface else {
                    return;
                };
                hide_models(s, tx);
                if let Some((path, variant)) = story {
                    tx.open_playground_at(path, Some(variant));
                } else {
                    tx.open_playground();
                }
            }),
        )
        .child(
            tab(p, "Models", models).on_press_tx(|s: &mut App, tx: &mut Tx| {
                if matches!(state(s).surface, Surface::Story) {
                    state_mut(s).surface = Surface::OpenModels;
                    tx.close_playground();
                    tx.instant();
                }
            }),
        );
    let close = el()
        .key("playground-close")
        .role("button")
        .label_static("Close Playground")
        .size(26.0, 26.0)
        .center()
        .radius(5.0)
        .hover(p.hover)
        .press(p.pressed)
        .child(icon(&DIALOG_CLOSE, 16.0).color(p.icon_muted))
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            if shows_models(s) {
                hide_models(s, tx)
            } else {
                tx.close_playground()
            }
        });
    col()
        .key("playground-tabs")
        .w_full()
        .px(12.0)
        .fill(p.bg_deep)
        .child(
            row()
                .w_full()
                .h(38.0)
                .center_y()
                .gap(8.0)
                .child(tabs)
                .child(el().grow(1.0).window_drag())
                .child(close),
        )
        .child(el().w_full().h(1.0).fill(p.border_muted))
}

fn tab(p: &Pal, label: &'static str, selected: bool) -> El {
    row()
        .key(label)
        .role("tab")
        .label_static(label)
        .focus_selected(selected)
        .h(26.0)
        .px(12.0)
        .center()
        .radius(5.0)
        .fill(if selected {
            p.pressed
        } else {
            rune::Color::TRANSPARENT
        })
        .hover(p.hover)
        .press(p.pressed)
        .child(
            text(label)
                .font(BODY_MED)
                .color(if selected { p.text } else { p.muted }),
        )
}

/// Registers the per-window Models workspace.
pub struct ModelPlaygroundFeature;

impl Feature<App> for ModelPlaygroundFeature {
    fn id(&self) -> &'static str {
        "feature.model-playground"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&MODEL_PLAYGROUND);
    }
}
