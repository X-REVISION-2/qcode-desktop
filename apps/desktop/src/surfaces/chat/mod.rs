//! Desktop-only direct conversations. The project composer in packages/app/src/new-session/composer-adapter.ts
//! is separate from direct model generation.
//! Chat never starts a session, selects an agent, expands mentions or executes commands.
mod history;
mod view;
pub(crate) use view::{page, switch};

use std::collections::HashMap;
use std::time::Duration;

use opencode_kernel::{Feature, KernelBuilder, Slot};
use opencode_kit::{client::message_id, model::ModelRef, servers::ServerKey};
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::ComboboxState;
use serde_json::Value;

use crate::model_playground::{Kind, configured::Model};
use crate::{App, Source, storage};
use history::{Conversation, Turn};

const FIELD: &str = "chat-input";
static CHAT: Slot<State> = Slot::new();

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Agents,
    Chat,
}

#[derive(Default)]
struct State {
    mode: Mode,
    books: HashMap<ServerKey, Book>,
    picker: ComboboxState,
    models: HashMap<ServerKey, Vec<Model>>,
}

#[derive(Default)]
enum Book {
    #[default]
    Loading,
    Ready(Library),
}

struct Library {
    // Keep the open chat first. Unsent drafts and in-flight replies stay with their chat.
    chats: Vec<Chat>,
    panel: Panel,
    search: TextEdit,
}

#[derive(PartialEq)]
enum Panel {
    Conversation,
    Collapsed,
    History,
    Delete(String),
}

struct Chat {
    record: Conversation,
    model: Option<ModelRef>,
    draft: TextEdit,
    reply: Reply,
}

impl Chat {
    fn open(record: Conversation) -> Self {
        let model = record.turns.last().and_then(|t| t.model.clone());
        Self {
            record,
            model,
            draft: TextEdit::default(),
            reply: Reply::Idle,
        }
    }

    fn empty(&self) -> bool {
        self.record.turns.is_empty()
            && self.draft.text.is_empty()
            && matches!(self.reply, Reply::Idle)
    }
}

enum Reply {
    Idle,
    Waiting {
        input: String,
        model: Option<ModelRef>,
    },
    Failed(String),
}

enum Event {
    Show(Panel),
    Open(String),
    New,
    Remove(String),
    Send,
    Complete(String, Result<String, String>),
}

enum Effect {
    Focus,
    Delete(String),
    Generate(String, Value),
    Save(usize, Turn),
    None,
}

impl Library {
    fn new(records: Vec<Conversation>) -> Self {
        let mut chats: Vec<_> = records.into_iter().map(Chat::open).collect();
        if chats.is_empty() {
            chats.push(Chat::open(Conversation::new()));
        }
        Self {
            chats,
            panel: Panel::Conversation,
            search: TextEdit::default(),
        }
    }

    fn step(&mut self, event: Event, now: i64) -> Effect {
        match event {
            Event::Show(panel) => {
                self.panel = panel;
                if self.panel != Panel::Conversation {
                    return Effect::None;
                }
            }
            Event::Open(id) => {
                let Some(i) = self.chats.iter().position(|c| c.record.id == id) else {
                    return Effect::None;
                };
                self.chats[..=i].rotate_right(1);
                self.panel = Panel::Conversation;
            }
            Event::New => {
                let model = self.chats[0].model.clone();
                self.chats.retain(|chat| !chat.empty());
                let mut chat = Chat::open(Conversation::new());
                chat.model = model;
                self.chats.insert(0, chat);
                self.search = TextEdit::default();
                if self.panel != Panel::Collapsed {
                    self.panel = Panel::Conversation;
                }
            }
            Event::Remove(id) => {
                if self.panel != Panel::Delete(id.clone()) {
                    return Effect::None;
                }
                self.chats.retain(|c| c.record.id != id);
                if self.chats.is_empty() {
                    self.chats.push(Chat::open(Conversation::new()));
                }
                self.panel = Panel::History;
                return Effect::Delete(id);
            }
            Event::Send => {
                let chat = &mut self.chats[0];
                if chat.draft.text.trim().is_empty()
                    || matches!(chat.reply, Reply::Waiting { .. })
                    || chat.draft.is_composing()
                {
                    return Effect::None;
                }
                if self.panel != Panel::Collapsed {
                    self.panel = Panel::Conversation;
                }
                let input = chat.draft.text.to_string();
                let body = chat.record.request(&input, chat.model.as_ref());
                chat.draft = TextEdit::default();
                chat.reply = Reply::Waiting {
                    input,
                    model: chat.model.clone(),
                };
                return Effect::Generate(chat.record.id.clone(), body);
            }
            Event::Complete(id, result) => {
                let Some(i) = self.chats.iter().position(|c| c.record.id == id) else {
                    return Effect::None;
                };
                let chat = &mut self.chats[i];
                let Reply::Waiting { input, model } =
                    std::mem::replace(&mut chat.reply, Reply::Idle)
                else {
                    return Effect::None;
                };
                match result {
                    Ok(assistant) => {
                        return Effect::Save(
                            i,
                            Turn {
                                id: message_id(),
                                at: now,
                                model,
                                user: input,
                                assistant,
                            },
                        );
                    }
                    Err(error) => {
                        chat.draft = TextEdit::new(&input);
                        chat.reply = Reply::Failed(error);
                    }
                }
                return Effect::None;
            }
        }
        Effect::Focus
    }
}

fn state(s: &App) -> &State {
    s.kernel.slots.get(&CHAT)
}
fn state_mut(s: &mut App) -> &mut State {
    s.kernel.slots.get_mut(&CHAT)
}

pub(crate) fn active(s: &App) -> bool {
    state(s).mode == Mode::Chat && !s.window.is_settings() && s.fixture_run.stage.is_none()
}

pub(crate) fn restore(s: &mut App) {
    state_mut(s).mode = history::last_mode();
}

fn select(s: &mut App, mode: Mode, tx: &mut Tx) {
    if state(s).mode == mode {
        return;
    }
    state_mut(s).mode = mode;
    state_mut(s).picker.close();
    if s.persists() {
        history::remember(mode);
    }
    if mode == Mode::Chat {
        if !ensure_book(s, tx) {
            refresh_models(s);
        }
        tx.focus(FIELD, false);
    } else {
        tx.blur();
    }
    tx.instant();
}

fn namespace(server: &ServerKey) -> String {
    format!("qcode.chat.v1.{}", server.as_str())
}

// Use the server's base catalog like Models. The project composer can contain project-only
// models and runs agent picker hooks, neither of which belongs to a direct conversation.
fn refresh_models(s: &App) {
    let key = crate::servers::runtime::active(s).clone();
    s.job(move |server| {
        let read = || {
            let mut models = crate::model_playground::catalog::read(server).unwrap_or_default();
            models.retain(|model| model.kind == Kind::Chat);
            models
        };
        // /api/model can answer before the providers finish registering on a cold start.
        let mut models = read();
        if models.is_empty() {
            std::thread::sleep(Duration::from_millis(650));
            models = read();
        }
        Box::new(move |s, tx| {
            state_mut(s).models.insert(key, models);
            tx.instant();
        })
    });
}

fn ensure_book(s: &mut App, tx: &mut Tx) -> bool {
    if !active(s) {
        return false;
    }
    let key = crate::servers::runtime::active(s);
    if state(s).books.contains_key(key) {
        return false;
    }
    let key = key.clone();
    refresh_models(s);
    let name = namespace(&key);
    if !s.persists() || storage::is_loaded(&name) {
        let records = if s.persists() {
            history::load(&name)
        } else {
            vec![]
        };
        state_mut(s)
            .books
            .insert(key, Book::Ready(Library::new(records)));
        tx.focus(FIELD, false);
    } else {
        state_mut(s).books.insert(key.clone(), Book::Loading);
        let deliver = s.deliverer();
        storage::load_state(
            vec![name.clone()],
            Box::new(move || {
                deliver(Box::new(move |s, tx| {
                    let book = Library::new(history::load(&name));
                    state_mut(s).books.insert(key.clone(), Book::Ready(book));
                    if active(s) && crate::servers::runtime::active(s) == &key {
                        tx.focus(FIELD, false);
                        tx.instant();
                    }
                }));
            }),
        );
    }
    true
}

fn editing(s: &mut App) -> &mut Library {
    let key = crate::servers::runtime::active(s).clone();
    let Some(Book::Ready(book)) = state_mut(s).books.get_mut(&key) else {
        unreachable!("chat fields are mounted only after history loads")
    };
    book
}

fn library(s: &App) -> Option<&Library> {
    match state(s).books.get(crate::servers::runtime::active(s))? {
        Book::Ready(book) => Some(book),
        Book::Loading => None,
    }
}

fn dispatch(s: &mut App, event: Event, tx: &mut Tx) {
    if !active(s) || (matches!(event, Event::Send) && !s.can_write()) {
        return;
    }
    apply(s, crate::servers::runtime::active(s).clone(), event, tx);
}

fn apply(s: &mut App, server: ServerKey, event: Event, tx: &mut Tx) {
    let now = *s.now_ms;
    let persist = s.persists();
    let Some(Book::Ready(book)) = state_mut(s).books.get_mut(&server) else {
        return;
    };
    let effect = book.step(event, now);
    match effect {
        Effect::Save(index, turn) => {
            let chat = &mut book.chats[index];
            if persist {
                if !history::append(&namespace(&server), &mut chat.record, turn) {
                    chat.record = Conversation::new();
                    chat.reply = Reply::Failed("This chat was deleted in another window.".into());
                }
            } else {
                chat.record.turns.push(turn);
            }
        }
        Effect::Generate(id, body) => {
            tx.focus(FIELD, false);
            tx.scroll_to_bottom("chat-scroll");
            generate(s, server, id, body, tx);
        }
        Effect::Focus => {
            state_mut(s).picker.close();
            tx.focus(FIELD, false);
            tx.scroll_to_bottom_instant("chat-scroll");
        }
        Effect::Delete(id) if persist => history::delete(&namespace(&server), &id, now),
        _ => {}
    }
    tx.instant();
}

fn generate(s: &mut App, key: ServerKey, id: String, body: Value, tx: &mut Tx) {
    let Source::Live {
        server,
        allow_send: true,
        ..
    } = &*s.source
    else {
        return;
    };
    let server = server.clone();
    let deliver = s.deliverer();
    let target = (key.clone(), id.clone());
    let started = rune::task::spawn("qcode-chat", move || {
        // Only stateless generation. An unsupported endpoint must never fall back to a session.
        let send = |payload| {
            server.write_within(
                "POST",
                Kind::Chat.configured_path(),
                Some(payload),
                Duration::from_secs(180),
            )
        };
        // A cold server can finish loading its base catalog just after rejecting the
        // first lookup. Only retry a lookup failure, never an ambiguous delivery.
        let result = send(body.clone())
            .or_else(|error| {
                let missing = match (error.status(), error.message()) {
                    (Some(404), Some(message)) => message.starts_with("Model not found: "),
                    (Some(503), Some("No model specified and no supported model is available")) => {
                        true
                    }
                    _ => false,
                };
                if missing {
                    std::thread::sleep(Duration::from_millis(650));
                    send(body)
                } else {
                    Err(error)
                }
            })
            .map_err(|error| match (error.status(), error.message()) {
                (Some(404), Some(message)) if message.starts_with("Model not found: ") => {
                    "This model is unavailable. Choose another model and send again.".to_owned()
                }
                (Some(404 | 405), _) => {
                    "This server does not support Chat. Update the qcode server and try again."
                        .into()
                }
                (_, Some(message)) => message.chars().take(320).collect(),
                _ => "Could not reach the model. Check your connection and try again.".into(),
            })
            .and_then(|response| {
                response["data"]["text"]
                    .as_str()
                    .filter(|v| !v.trim().is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| "No text returned. Try a different model.".to_owned())
            });
        deliver(Box::new(move |s, tx| {
            apply(s, target.0, Event::Complete(target.1, result), tx)
        }));
    });
    if let Err(error) = started {
        apply(s, key, Event::Complete(id, Err(error.to_string())), tx);
    }
}

pub(crate) fn sidebar_open(s: &App) -> bool {
    library(s).is_some_and(|book| {
        if s.narrow() {
            matches!(book.panel, Panel::History | Panel::Delete(_))
        } else {
            book.panel != Panel::Collapsed
        }
    })
}

pub(crate) fn toggle_sidebar(s: &mut App, tx: &mut Tx) {
    let panel = match (s.narrow(), sidebar_open(s)) {
        (true, false) => Panel::History,
        (false, true) => Panel::Collapsed,
        _ => Panel::Conversation,
    };
    dispatch(s, Event::Show(panel), tx);
}

pub(crate) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use crate::keymap::Bind;
    if Bind::Sidebar.matches_tx(ev, tx) {
        toggle_sidebar(s, tx);
        return true;
    }
    if Bind::SessionSearch.matches_tx(ev, tx) {
        dispatch(s, Event::Show(Panel::History), tx);
        tx.focus("chat-filter", false);
        return true;
    }
    if Bind::TabNew.matches_tx(ev, tx) || (ev.is_command('n') && !ev.mods.alt && !ev.mods.shift) {
        dispatch(s, Event::New, tx);
        return true;
    }
    if ev.key == Key::Escape
        && library(s).is_some_and(|book| matches!(book.panel, Panel::History | Panel::Delete(_)))
    {
        dispatch(s, Event::Show(Panel::Conversation), tx);
        return true;
    }
    false
}

pub struct ChatFeature;

impl Feature<App> for ChatFeature {
    fn id(&self) -> &'static str {
        "feature.chat"
    }
    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&CHAT);
        builder.schedule(crate::tick::stage::REACT_SHELL, "chat.load", |s, _, tx| {
            ensure_book(s, tx)
        });
    }
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("chat", |s| { select(s, Mode::Chat, &mut Tx::default()); }),
]);
