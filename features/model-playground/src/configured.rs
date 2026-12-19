//! Provider and model selection for the qcode server's stateless generation API.

use opencode_ui::palette::{Pal, kit};
use opencode_ui::widgets::{self, BODY, button};
use rune::{El, Tx, col, text};
use rune_kit::{ButtonVariant, Combobox, ComboboxOption, ComboboxState};
use serde_json::{Value, json};

use crate::{Kind, ModelPlaygroundHost};

#[derive(Clone, Debug)]
pub struct Model {
    pub kind: Kind,
    pub provider: String,
    pub provider_name: String,
    pub id: String,
    pub name: String,
}

impl Model {
    pub(crate) fn reference(&self) -> Value {
        json!({ "id": self.id, "providerID": self.provider })
    }
}

#[derive(Default)]
pub enum Catalog {
    #[default]
    Idle,
    Loading(u64),
    Ready(Vec<Model>),
    Failed(String),
}

#[derive(Default)]
pub(crate) struct Selection {
    pub provider: Option<String>,
    pub model: Option<Model>,
}

#[derive(Default)]
pub struct Configured {
    pub catalog: Catalog,
    pub(crate) provider_picker: ComboboxState,
    pub(crate) model_picker: ComboboxState,
    pub(crate) selections: [Selection; 3],
}

impl Configured {
    pub fn picker_open(&self) -> bool {
        self.provider_picker.is_open() || self.model_picker.is_open()
    }

    pub fn close_pickers(&mut self) {
        self.provider_picker.close();
        self.model_picker.close();
    }
}

pub(crate) fn picker<H: ModelPlaygroundHost + 'static>(
    s: &H,
    p: &Pal,
    width: f32,
    overlays: &mut Vec<El>,
) -> El {
    let state = s.playground();
    let configured = &state.configured;
    let selection = &configured.selections[state.kind.index()];
    let refresh = button(
        if matches!(configured.catalog, Catalog::Failed(_)) {
            "Retry"
        } else {
            "Refresh models"
        },
        ButtonVariant::Ghost,
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| s.refresh_configured_models(tx))
    .build(kit(p))
    .self_start()
    .key("playground-refresh-models");
    let models = match &configured.catalog {
        Catalog::Loading(_) => {
            return widgets::status_row(
                p,
                "playground-models-loading",
                "Loading configured models…",
            );
        }
        Catalog::Failed(error) => {
            return col()
                .w_full()
                .gap(6.0)
                .child(
                    text(error.clone())
                        .role("alert")
                        .font(BODY)
                        .color(p.danger)
                        .wrap(),
                )
                .child(refresh);
        }
        Catalog::Idle => return refresh,
        Catalog::Ready(models) => models,
    };
    let kind = state.kind;
    let mut providers = Vec::new();
    for model in models.iter().filter(|model| model.kind == kind) {
        if providers
            .iter()
            .any(|option: &ComboboxOption| option.id == model.provider)
        {
            continue;
        }
        let mut option = ComboboxOption::new(&model.provider, &model.provider_name);
        if model.provider_name != model.provider {
            option.detail = model.provider.clone();
        }
        providers.push(option);
    }
    if providers.is_empty() {
        return col()
            .w_full()
            .gap(6.0)
            .child(
                text(format!(
                    "No {} models are configured.",
                    kind.label().to_lowercase()
                ))
                .font(BODY)
                .color(p.muted)
                .wrap(),
            )
            .child(refresh);
    }
    let provider = Combobox::new(
        "playground-provider",
        &configured.provider_picker,
        &providers,
        |s: &mut H| &mut s.playground_mut().configured.provider_picker,
    )
    .width(width.max(0.0))
    .label("Provider")
    .placeholder("Choose provider")
    .current(selection.provider.as_deref())
    .on_choose(move |s, provider, tx| {
        let state = s.playground_mut();
        if state.kind == kind {
            let selection = &mut state.configured.selections[kind.index()];
            if selection.provider.as_deref() != Some(provider) {
                selection.provider = Some(provider.to_owned());
                selection.model = None;
                state.model_changed();
            }
            tx.instant();
        }
    })
    .build(kit(p), overlays);
    let options: Vec<_> = models
        .iter()
        .filter(|model| {
            model.kind == kind && selection.provider.as_deref() == Some(&model.provider)
        })
        .map(|model| {
            let mut option = ComboboxOption::new(&model.id, &model.name);
            if model.name != model.id {
                option.detail = model.id.clone();
            }
            option
        })
        .collect();
    let model = Combobox::new(
        "playground-configured-model",
        &configured.model_picker,
        &options,
        |s: &mut H| &mut s.playground_mut().configured.model_picker,
    )
    .width(width.max(0.0))
    .label("Model")
    .placeholder("Choose model")
    .current(selection.model.as_ref().map(|model| model.id.as_str()))
    .disabled(options.is_empty())
    .on_choose(move |s, id, tx| {
        let state = s.playground_mut();
        if state.kind != kind {
            return;
        }
        let Catalog::Ready(models) = &state.configured.catalog else {
            return;
        };
        let selection = &mut state.configured.selections[kind.index()];
        selection.model = models
            .iter()
            .find(|model| {
                model.kind == kind
                    && selection.provider.as_deref() == Some(&model.provider)
                    && model.id == id
            })
            .cloned();
        state.model_changed();
        tx.instant();
    })
    .build(kit(p), overlays);
    col()
        .w_full()
        .gap(12.0)
        .child(super::view::labeled(p, "Provider", provider))
        .child(super::view::labeled(p, "Model", model))
        .child(refresh)
}
