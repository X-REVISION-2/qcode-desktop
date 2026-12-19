//! Model Playground: a developer workspace for sending raw JSON to OpenAI-compatible chat and
//! image endpoints and to System One decision endpoints, with a top-level JSON builder.
//!
//! The host persists the base URL, API key, and per-kind model ids in local app state.

#![forbid(unsafe_code)]

pub mod builder;
pub mod configured;
mod decision;
pub mod http;
pub mod view;

use std::sync::Arc;

use rune::{Image, ImageCache, TextEdit, Tx};
use serde_json::{Value, json};

pub use builder::{Builder, ValueKind};
use configured::Configured;
pub use http::{Reply, Request};

/// Local state namespace and key for the pasted connection details.
pub const STORAGE_NAMESPACE: &str = "opencode.global.dat";
pub const STORAGE_KEY: &str = "rune.modelPlayground";

/// What the request body is being sent to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Chat,
    Image,
    Decision,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Chat, Kind::Image, Kind::Decision];

    pub const fn index(self) -> usize {
        match self {
            Self::Chat => 0,
            Self::Image => 1,
            Self::Decision => 2,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Image => "image",
            Self::Decision => "decision",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Image => "Image",
            Self::Decision => "Decision",
        }
    }

    pub const fn default_model(self) -> &'static str {
        match self {
            Self::Chat => "gpt-4o-mini",
            Self::Image => "gpt-image-1",
            Self::Decision => "jev-1.14",
        }
    }

    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Chat => "chat/completions",
            Self::Image => "images/generations",
            Self::Decision => "systemone",
        }
    }

    /// The endpoint for a base: a base URL gets this kind's path appended; a URL already naming
    /// the endpoint is kept as typed.
    pub fn endpoint(self, base: &str) -> String {
        let base = base.trim().trim_end_matches('/');
        if base.is_empty() {
            return String::new();
        }
        let named = match self {
            Self::Chat => base.ends_with("/chat/completions") || base.ends_with("/responses"),
            Self::Image => base.ends_with("/images/generations") || base.ends_with("/images"),
            Self::Decision => base.ends_with("/systemone") || base.ends_with("/decisions"),
        };
        if named {
            base.to_owned()
        } else {
            format!("{base}/{}", self.suffix())
        }
    }

    pub const fn configured_path(self) -> &'static str {
        match self {
            Self::Chat => "/api/experimental/generate/text",
            Self::Image => "/api/experimental/generate/image",
            Self::Decision => "/api/experimental/generate/decisions",
        }
    }

    fn configured_template(self) -> String {
        // packages/schema/src/generate.ts and packages/protocol/src/groups/generate.ts
        let body = match self {
            Self::Chat => json!({ "prompt": "Say hello in one sentence." }),
            Self::Image => json!({ "prompt": "A watercolor lighthouse at dawn.", "n": 1 }),
            Self::Decision => json!({
                "input": [{ "type": "text", "text": "I was charged twice for my order." }],
                "questions": [{
                    "type": "predicate",
                    "name": "refund",
                    "instructions": "Is this a refund request?"
                }]
            }),
        };
        serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{}".into())
    }

    /// A starting body for this kind. An empty model takes Kind::default_model.
    pub fn template(self, model: &str) -> String {
        let model = if model.is_empty() {
            self.default_model()
        } else {
            model
        };
        let body = match self {
            Self::Chat => json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": "You are a helpful assistant." },
                    { "role": "user", "content": "Say hello in one sentence." }
                ],
                "temperature": 0.7
            }),
            Self::Image => json!({
                "model": model,
                "prompt": "A watercolor lighthouse at dawn.",
                "size": "1024x1024",
                "n": 1
            }),
            Self::Decision => json!({
                "model": model,
                "state": "I was charged twice for my order.",
                "questions": {
                    "refund": { "type": "noul", "instructions": "Is this a refund request?" },
                    "department": {
                        "type": "choice",
                        "instructions": "Which team should handle this request?",
                        "criteria": {
                            "returns": "Refunds, exchanges, or damaged items",
                            "shipping": "Delivery delays or lost packages",
                            "billing": "Charges, invoices, or payment problems"
                        }
                    }
                }
            }),
        };
        serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{}".into())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Custom,
    Configured,
}

impl Target {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Custom => "model-playground-custom",
            Self::Configured => "model-playground-configured",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Custom => 0,
            Self::Configured => 1,
        }
    }
}

/// Whether the request pane is showing the raw JSON or the structured top-level builder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Raw,
    Builder,
}

/// The request lifecycle. A reply carries the id it was asked with, so a late answer for a
/// previous request is ignored.
#[derive(Clone, Debug, Default)]
pub enum RequestState {
    #[default]
    Idle,
    Sending {
        id: u64,
    },
    Done {
        id: u64,
        reply: Reply,
    },
}

impl RequestState {
    pub fn is_sending(&self) -> bool {
        matches!(self, Self::Sending { .. })
    }
}

/// The pasted connection details, persisted by the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredConnection {
    pub base_url: String,
    pub api_key: String,
    pub models: [String; 3],
}

impl Default for StoredConnection {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            api_key: String::new(),
            models: Kind::ALL.map(|k| k.default_model().to_owned()),
        }
    }
}

impl StoredConnection {
    pub fn from_json(value: &Value) -> Self {
        let default = Self::default();
        let models = value["models"].as_object();
        Self {
            base_url: value["baseUrl"].as_str().unwrap_or_default().to_owned(),
            api_key: value["apiKey"].as_str().unwrap_or_default().to_owned(),
            models: std::array::from_fn(|i| {
                models
                    .and_then(|m| m.get(Kind::ALL[i].id()))
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty())
                    .map_or_else(|| default.models[i].clone(), str::to_owned)
            }),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "baseUrl": self.base_url,
            "apiKey": self.api_key,
            "models": {
                Kind::Chat.id(): self.models[Kind::Chat.index()],
                Kind::Image.id(): self.models[Kind::Image.index()],
                Kind::Decision.id(): self.models[Kind::Decision.index()],
            }
        })
    }
}

/// Per-window playground state.
pub struct Playground {
    pub base_url: TextEdit,
    pub api_key: TextEdit,
    pub reveal_key: bool,
    pub kind: Kind,
    target: Target,
    pub configured: Configured,
    pub mode: Mode,
    pub model: TextEdit,
    pub body: TextEdit,
    pub builder: Builder,
    pub request: RequestState,
    /// The formatted reply body shown in the response field.
    pub response_text: TextEdit,
    pub image: Option<Image>,
    pub problem: Option<String>,
    bodies: [[String; 3]; 2],
    models: [String; 3],
    images: ImageCache,
    next_request: u64,
}

impl Playground {
    pub fn new(connection: StoredConnection, waker: Arc<dyn Fn() + Send + Sync>) -> Self {
        let StoredConnection {
            base_url,
            api_key,
            models,
        } = connection;
        let custom = Kind::ALL.map(|k| k.template(&models[k.index()]));
        let builder = Builder::from_text(&custom[0]).unwrap_or_default();
        Self {
            base_url: TextEdit::new(&base_url),
            api_key: TextEdit::new(&api_key),
            reveal_key: false,
            kind: Kind::default(),
            target: Target::default(),
            configured: Configured::default(),
            mode: Mode::default(),
            model: TextEdit::new(&models[0]),
            body: TextEdit::new(&custom[0]),
            builder,
            request: RequestState::default(),
            response_text: TextEdit::new(""),
            image: None,
            problem: None,
            bodies: [custom, Kind::ALL.map(Kind::configured_template)],
            models,
            images: ImageCache::new(waker),
            next_request: 0,
        }
    }

    pub fn connection(&self) -> StoredConnection {
        StoredConnection {
            base_url: self.base_url.text.clone(),
            api_key: self.api_key.text.clone(),
            models: self.models.clone(),
        }
    }

    /// The URL the footer names and a send posts to.
    pub fn endpoint(&self) -> String {
        self.kind.endpoint(&self.base_url.text)
    }

    pub fn target(&self) -> Target {
        self.target
    }

    fn selected_model(&self) -> Option<Value> {
        match self.target {
            Target::Custom => {
                let id = self.model.text.trim();
                (!id.is_empty()).then(|| Value::String(id.to_owned()))
            }
            Target::Configured => self.configured.selections[self.kind.index()]
                .model
                .as_ref()
                .map(configured::Model::reference),
        }
    }

    fn prepare_request(&self, id: u64) -> Result<PlaygroundJob, String> {
        let parsed = match self.mode {
            Mode::Builder => self.builder.value()?,
            Mode::Raw => serde_json::from_str::<Value>(&self.body.text)
                .map_err(|e| format!("Invalid JSON: {e}"))?,
        };
        let Value::Object(mut map) = parsed else {
            return Err("The request body must be a JSON object.".into());
        };
        let model = self.selected_model();
        let selected = model.is_some();
        if let Some(model) = model {
            map.insert("model".to_owned(), model);
        }
        let body = Value::Object(map);
        match self.target {
            Target::Custom => {
                let url = self.endpoint();
                if url.is_empty() {
                    return Err("Paste a base URL first.".into());
                }
                Ok(PlaygroundJob::Http {
                    id,
                    request: Request {
                        kind: self.kind,
                        url,
                        api_key: self.api_key.text.clone(),
                        body: body.to_string(),
                    },
                })
            }
            Target::Configured => {
                if !matches!(self.configured.catalog, configured::Catalog::Ready(_)) {
                    return Err("Load the qcode model list first.".into());
                }
                if !selected {
                    return Err("Choose a qcode provider and model first.".into());
                }
                Ok(PlaygroundJob::Configured {
                    id,
                    kind: self.kind,
                    body,
                })
            }
        }
    }

    /// Keep the visible body in sync when the model control changes.
    pub fn model_changed(&mut self) {
        let model = self.selected_model();
        if self.target == Target::Custom {
            let Some(Value::String(id)) = &model else {
                return;
            };
            self.models[self.kind.index()] = id.clone();
        }
        if self.mode == Mode::Builder {
            self.builder.replace("model", model);
            self.builder.apply(&mut self.body.text);
        } else if let Ok(Value::Object(mut map)) = serde_json::from_str(&self.body.text) {
            match model {
                Some(model) => {
                    map.insert("model".to_owned(), model);
                }
                None => {
                    map.remove("model");
                }
            }
            self.body.text = serde_json::to_string_pretty(&Value::Object(map)).unwrap_or_default();
        }
        self.problem = None;
    }

    pub fn clear_configured_selection(&mut self) {
        self.configured.selections = Default::default();
        if self.target == Target::Configured {
            self.model_changed();
        }
    }

    pub fn set_catalog(&mut self, result: Result<Vec<configured::Model>, String>) {
        self.configured.catalog = match result {
            Ok(models) => {
                for kind in Kind::ALL {
                    let selection = &mut self.configured.selections[kind.index()];
                    if let Some(model) = &selection.model {
                        selection.model = models
                            .iter()
                            .find(|next| {
                                next.kind == kind
                                    && next.provider == model.provider
                                    && next.id == model.id
                            })
                            .cloned();
                    }
                    if !models.iter().any(|model| {
                        model.kind == kind && selection.provider.as_deref() == Some(&model.provider)
                    }) {
                        selection.provider = None;
                    }
                }
                configured::Catalog::Ready(models)
            }
            Err(error) => configured::Catalog::Failed(error),
        };
        self.configured.close_pickers();
        if self.target == Target::Configured {
            self.model_changed();
        }
    }

    fn switch(&mut self, target: Target, kind: Kind) {
        self.bodies[self.target.index()][self.kind.index()] = self.body.text.clone();
        self.target = target;
        self.kind = kind;
        let body = &self.bodies[target.index()][kind.index()];
        self.body = TextEdit::new(body);
        self.model = TextEdit::new(&self.models[kind.index()]);
        self.builder = Builder::from_text(body).unwrap_or_default();
        self.configured.close_pickers();
        self.request = RequestState::Idle;
        self.response_text = TextEdit::new("");
        self.image = None;
        self.problem = None;
        if target == Target::Configured {
            self.model_changed();
        }
    }
}

/// A background job the host runs off the UI thread.
#[derive(Clone, Debug)]
pub enum PlaygroundJob {
    Http { id: u64, request: Request },
    Configured { id: u64, kind: Kind, body: Value },
}

/// Object-safe host boundary implemented by the desktop adapter.
pub trait ModelPlaygroundHost {
    fn playground(&self) -> &Playground;
    fn playground_mut(&mut self) -> &mut Playground;
    fn save_connection(&self, connection: StoredConnection);
    fn spawn_job(&mut self, job: PlaygroundJob, tx: &mut Tx);
    fn refresh_configured_models(&mut self, tx: &mut Tx);
}

pub fn set_reveal(host: &mut dyn ModelPlaygroundHost, reveal: bool, tx: &mut Tx) {
    host.playground_mut().reveal_key = reveal;
    tx.instant();
}

pub fn set_target(host: &mut dyn ModelPlaygroundHost, target: Target, tx: &mut Tx) {
    let state = host.playground_mut();
    if state.target != target {
        state.switch(target, state.kind);
        tx.instant();
        if target == Target::Configured {
            host.refresh_configured_models(tx);
        }
    }
}

pub fn set_kind(host: &mut dyn ModelPlaygroundHost, kind: Kind, tx: &mut Tx) {
    let state = host.playground_mut();
    if state.kind != kind {
        state.switch(state.target, kind);
        tx.instant();
    }
}

pub fn set_mode(host: &mut dyn ModelPlaygroundHost, mode: Mode, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    if state.mode == mode {
        return;
    }
    match mode {
        Mode::Builder => match Builder::from_text(&state.body.text) {
            Ok(builder) => {
                state.builder = builder;
                state.mode = Mode::Builder;
                state.problem = None;
            }
            Err(error) => state.problem = Some(error),
        },
        Mode::Raw => {
            state.builder.apply(&mut state.body.text);
            if let Some(error) = state.builder.error.clone() {
                state.problem = Some(error);
                return;
            }
            state.mode = Mode::Raw;
            state.body.focused = true;
            state.problem = None;
        }
    }
}

pub fn builder_changed(host: &mut dyn ModelPlaygroundHost, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    state.builder.apply(&mut state.body.text);
}

pub fn add_field(host: &mut dyn ModelPlaygroundHost, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    if state.builder.add() {
        state.builder.apply(&mut state.body.text);
    }
}

pub fn remove_field(host: &mut dyn ModelPlaygroundHost, index: usize, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    state.builder.remove(index);
    state.builder.apply(&mut state.body.text);
}

pub fn cycle_field_kind(host: &mut dyn ModelPlaygroundHost, index: usize, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    state.builder.cycle_field_kind(index);
    state.builder.apply(&mut state.body.text);
}

pub fn cycle_new_kind(host: &mut dyn ModelPlaygroundHost, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    state.builder.cycle_new_kind();
}

pub fn send(host: &mut dyn ModelPlaygroundHost, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    if state.request.is_sending() {
        return;
    }
    let id = state.next_request + 1;
    let job = match state.prepare_request(id) {
        Ok(job) => job,
        Err(error) => {
            state.problem = Some(error);
            return;
        }
    };
    state.next_request = id;
    state.request = RequestState::Sending { id };
    state.response_text = TextEdit::new("");
    state.image = None;
    state.problem = None;
    if state.target == Target::Custom {
        let connection = state.connection();
        host.save_connection(connection);
    }
    host.spawn_job(job, tx);
}

/// Applies a finished HTTP job on the UI thread.
pub fn apply_reply(host: &mut dyn ModelPlaygroundHost, id: u64, reply: Reply, tx: &mut Tx) {
    tx.instant();
    let state = host.playground_mut();
    if !matches!(state.request, RequestState::Sending { id: current } if current == id) {
        return;
    }
    state.response_text = TextEdit::new(&reply.body);
    state.image = reply
        .image
        .as_ref()
        .map(|bytes| state.images.load(bytes.clone()));
    state.problem = reply.error.clone();
    state.request = RequestState::Done { id, reply };
}

/// Cmd/Ctrl+Enter sends the current request.
pub fn key(host: &mut dyn ModelPlaygroundHost, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == rune::Key::Enter && (ev.mods.cmd || ev.mods.ctrl) {
        send(host, tx);
        return true;
    }
    false
}
