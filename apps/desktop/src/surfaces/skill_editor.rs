//! qcode's editor for project and personal SKILL.md files.

use std::time::Duration;

use opencode_kernel::{
    AppOverlays, Feature, KernelBuilder, OverlayRegistration, Slot,
};
use opencode_kit::{client::Server, servers::ServerKey};
use opencode_search::query::percent_encode;
use rune::{Cx, El, Key, TextEdit, Tx, col, row, text, text_input};
use rune_kit::ButtonVariant;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::jobs::Apply;
use crate::palette::{Elevate as _, Pal, kit};
use crate::pickers::PickerHost as _;
use crate::widgets::{BODY, BODY_MED, DialogSize, Fit, button, dialog_window, sized_modal};
use crate::{App, Source};

const OVERLAY: &str = "skill-editor";
const API: &str = "/api/experimental/skill";
static EDITOR: Slot<Editor> = Slot::new();

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Project,
    User,
}

impl Scope {
    fn key(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::User => "user",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::User => "Personal",
        }
    }
}

#[derive(Clone, Deserialize)]
struct Skill {
    id: String,
    name: String,
    description: Option<String>,
    scope: Scope,
}

#[derive(Deserialize)]
struct Document {
    content: String,
    revision: String,
}

#[derive(Clone)]
struct Connection {
    server: Server,
    key: ServerKey,
    directory: String,
}

enum Target {
    Existing {
        skill: Skill,
        original: Document,
    },
    New {
        scope: Scope,
        name: TextEdit,
        description: TextEdit,
    },
}

struct Form {
    target: Target,
    markdown: TextEdit,
    error: Option<String>,
}

impl Form {
    fn new(scope: Scope) -> Self {
        Self {
            target: Target::New {
                scope,
                name: TextEdit::new(""),
                description: TextEdit::new(""),
            },
            markdown: TextEdit::new(""),
            error: None,
        }
    }

    fn existing(skill: Skill, original: Document) -> Self {
        Self {
            markdown: TextEdit::new(&original.content),
            target: Target::Existing { skill, original },
            error: None,
        }
    }

    fn modified(&self) -> bool {
        match &self.target {
            Target::Existing { original, .. } => self.markdown.text != original.content,
            Target::New {
                name, description, ..
            } => {
                !name.text.is_empty()
                    || !description.text.is_empty()
                    || !self.markdown.text.is_empty()
            }
        }
    }

    fn request(&self) -> Result<Request, &'static str> {
        let content = &self.markdown.text;
        match &self.target {
            Target::Existing { skill, original } => Ok(Request::Write {
                id: skill.id.clone(),
                body: json!({ "content": content, "revision": original.revision }),
            }),
            Target::New {
                scope,
                name,
                description,
            } => {
                let name = name.text.trim();
                let description = description.text.trim();
                if name.is_empty() || description.is_empty() || content.trim().is_empty() {
                    return Err("Enter a name, description, and instructions.");
                }
                let content = format!(
                    "---\nname: {}\ndescription: {}\n---\n\n{content}",
                    json!(name),
                    json!(description)
                );
                Ok(Request::Create(
                    json!({ "scope": scope.key(), "name": name, "content": content }),
                ))
            }
        }
    }
}

enum Request {
    List,
    Read(Skill),
    Write { id: String, body: Value },
    Create(Value),
}

enum Reply {
    List(Vec<Skill>),
    Document(Skill, Document),
    Saved,
}

impl Request {
    fn run(self, connection: &Connection) -> Result<Reply, String> {
        let query = if connection.directory.is_empty() {
            String::new()
        } else {
            format!(
                "?location%5Bdirectory%5D={}",
                percent_encode(&connection.directory)
            )
        };
        let editor = format!("{API}/editor{query}");
        let path = |id: &str| format!("{API}/{}/editor{query}", percent_encode(id));
        let decode = |value: Value| value.get("data").cloned().unwrap_or(value);
        let server = &connection.server;
        match self {
            Self::List => {
                let list = server.get(&editor).map_err(|e| e.to_string())?;
                serde_json::from_value(decode(list))
                    .map(Reply::List)
                    .map_err(|e| e.to_string())
            }
            Self::Read(skill) => {
                let raw = server.get(&path(&skill.id)).map_err(|e| e.to_string())?;
                let document = serde_json::from_value(decode(raw)).map_err(|e| e.to_string())?;
                Ok(Reply::Document(skill, document))
            }
            Self::Write { id, body } => server
                .write_within("PUT", &path(&id), Some(body), Duration::from_secs(15))
                .map(|_| Reply::Saved)
                .map_err(|e| e.to_string()),
            Self::Create(body) => server
                .write_within("POST", &editor, Some(body), Duration::from_secs(15))
                .map(|_| Reply::Saved)
                .map_err(|e| e.to_string()),
        }
    }
}

enum Screen {
    Loading(u64),
    List(Vec<Skill>),
    Preview(Skill, Document),
    Editing(Form),
    Saving(u64, Form),
    Discard(Form, Destination),
    Error(String),
}

#[derive(Clone, Copy)]
enum Destination {
    List,
    Close,
}

struct Open {
    connection: Connection,
    screen: Screen,
    query: TextEdit,
    filter: Option<Scope>,
}

#[derive(Default)]
struct Editor {
    open: Option<Open>,
    next_request: u64,
}

enum Event {
    Open(Connection),
    Reload,
    Select(Skill),
    Edit,
    New(Scope),
    Save,
    Leave(Destination),
    ConfirmDiscard,
    ContinueEditing,
    Reply(u64, Result<Reply, String>),
}

enum Effect {
    Request(u64, Connection, Request),
    Closed,
    Saved,
}

impl Editor {
    fn request(&mut self, request: Request, form: Option<Form>) -> Effect {
        self.next_request += 1;
        let id = self.next_request;
        let open = self.open.as_mut().expect("request requires an open editor");
        open.screen = match form {
            Some(form) => Screen::Saving(id, form),
            None => Screen::Loading(id),
        };
        Effect::Request(id, open.connection.clone(), request)
    }

    fn leave(&mut self, target: Destination) -> Effect {
        match target {
            Destination::List => self.request(Request::List, None),
            Destination::Close => {
                self.open = None;
                Effect::Closed
            }
        }
    }

    fn step(&mut self, event: Event) -> Vec<Effect> {
        if let Event::Open(connection) = event {
            self.open = Some(Open {
                connection,
                screen: Screen::Loading(0),
                query: TextEdit::new(""),
                filter: None,
            });
            return vec![self.request(Request::List, None)];
        }
        let Some(open) = self.open.as_mut() else {
            return vec![];
        };
        match event {
            Event::Open(_) => unreachable!(),
            Event::Reload if matches!(open.screen, Screen::List(_) | Screen::Error(_)) => vec![self.request(Request::List, None)],
            Event::Reload => vec![],
            Event::Select(skill) => vec![self.request(Request::Read(skill), None)],
            Event::Edit => {
                if matches!(open.screen, Screen::Preview(_, _)) {
                    let Screen::Preview(skill, document) = std::mem::replace(&mut open.screen, Screen::Loading(0)) else { unreachable!() };
                    open.screen = Screen::Editing(Form::existing(skill, document));
                }
                vec![]
            }
            Event::New(scope) => {
                open.screen = Screen::Editing(Form::new(scope));
                vec![]
            }
            Event::Save => {
                let Screen::Editing(form) = &mut open.screen else {
                    return vec![];
                };
                let request = match form.request() {
                    Ok(request) => request,
                    Err(message) => {
                        form.error = Some(message.to_owned());
                        return vec![];
                    }
                };
                let Screen::Editing(form) = std::mem::replace(&mut open.screen, Screen::Loading(0))
                else {
                    unreachable!()
                };
                vec![self.request(request, Some(form))]
            }
            Event::Leave(destination) => match &open.screen {
                Screen::Saving(_, _) => vec![],
                Screen::Discard(_, _) => self.step(Event::ContinueEditing),
                Screen::Editing(form) if form.modified() => {
                    let Screen::Editing(form) =
                        std::mem::replace(&mut open.screen, Screen::Loading(0))
                    else {
                        unreachable!()
                    };
                    open.screen = Screen::Discard(form, destination);
                    vec![]
                }
                _ => vec![self.leave(destination)],
            },
            Event::ConfirmDiscard => match &open.screen {
                Screen::Discard(_, destination) => {
                    let destination = *destination;
                    vec![self.leave(destination)]
                }
                _ => vec![],
            },
            Event::ContinueEditing => {
                if matches!(open.screen, Screen::Discard(_, _)) {
                    let Screen::Discard(form, _) =
                        std::mem::replace(&mut open.screen, Screen::Loading(0))
                    else {
                        unreachable!()
                    };
                    open.screen = Screen::Editing(form);
                }
                vec![]
            }
            Event::Reply(id, reply) => {
                if !matches!(open.screen, Screen::Loading(current) | Screen::Saving(current, _) if current == id)
                {
                    return vec![];
                }
                open.screen = match reply {
                    Ok(Reply::List(skills)) => Screen::List(skills),
                    Ok(Reply::Document(skill, document)) => {
                        Screen::Preview(skill, document)
                    }
                    Ok(Reply::Saved) => {
                        return vec![Effect::Saved, self.request(Request::List, None)];
                    }
                    Err(message) => match std::mem::replace(&mut open.screen, Screen::Loading(0)) {
                        Screen::Saving(_, mut form) => {
                            form.error = Some(message);
                            Screen::Editing(form)
                        }
                        _ => Screen::Error(message),
                    },
                };
                vec![]
            }
        }
    }
}

fn dispatch(s: &mut App, event: Event, tx: &mut Tx) {
    let effects = s.kernel.slots.get_mut(&EDITOR).step(event);
    for effect in effects {
        match effect {
            Effect::Request(id, connection, request) => {
                let valid = crate::servers::runtime::active(s) == &connection.key
                    && matches!(&*s.source, Source::Live { server, allow_send: true, .. }
                        if server.base == connection.server.base && server.auth_header() == connection.server.auth_header());
                if !valid {
                    dispatch(
                        s,
                        Event::Reply(
                            id,
                            Err(
                                "The server connection changed. Reopen Skill editor to continue."
                                    .into(),
                            ),
                        ),
                        tx,
                    );
                    continue;
                }
                let deliver = s.deliverer();
                if let Err(error) = rune::task::spawn("skill-editor", move || {
                    let reply = request.run(&connection);
                    deliver(Box::new(move |s: &mut App, tx: &mut Tx| {
                        dispatch(s, Event::Reply(id, reply), tx)
                    }) as Apply);
                }) {
                    dispatch(s, Event::Reply(id, Err(error.to_string())), tx);
                }
            }
            Effect::Closed => {
                s.on_overlay_closed(OVERLAY);
                if crate::auto_focus_composer(tx) {
                    s.composer.focused = s.has_composer() && !s.settings_open();
                }
            }
            Effect::Saved => crate::status_toast::say(
                s,
                "Skill saved",
                "The server will refresh its available skills.",
            ),
        }
    }
    tx.instant();
}

pub(crate) fn available(s: &App) -> bool {
    matches!(&*s.source, Source::Live { allow_send: true, .. })
}

pub(crate) fn open(s: &mut App, tx: &mut Tx) {
    if s.kernel.slots.get(&EDITOR).open.is_some() {
        return;
    }
    let Source::Live {
        server,
        allow_send: true,
        ..
    } = &*s.source
    else {
        return;
    };
    let connection = Connection {
        server: server.clone(),
        key: crate::servers::runtime::active(s).clone(),
        directory: s.composer_directory(),
    };
    s.close_picker(false);
    s.composer.focused = false;
    s.on_overlay_opened(OVERLAY, None);
    dispatch(s, Event::Open(connection), tx);
}

fn close(s: &mut App, tx: &mut Tx) {
    dispatch(s, Event::Leave(Destination::Close), tx);
}

fn form_mut(s: &mut App) -> &mut Form {
    match s
        .kernel
        .slots
        .get_mut(&EDITOR)
        .open
        .as_mut()
        .map(|open| &mut open.screen)
    {
        Some(Screen::Editing(form)) => form,
        _ => unreachable!("skill fields mount only while editing"),
    }
}

mod view;

pub struct SkillEditorFeature;
impl Feature<App> for SkillEditorFeature {
    fn id(&self) -> &'static str {
        "feature.skill-editor"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&EDITOR);
        builder.register_overlay(
            OverlayRegistration::<App>::new(OVERLAY)
                .with_render(crate::overlays::layer::DIALOG, |s, cx| {
                    view::view(s, &crate::palette::pal(s.dark(cx)), cx)
                })
                .with_key(|s, ev, tx| {
                    if ev.key != Key::Escape || s.kernel.slots.get(&EDITOR).open.is_none() {
                        return false;
                    }
                    close(s, tx);
                    true
                })
                .with_dismiss(close),
        );
    }
}
