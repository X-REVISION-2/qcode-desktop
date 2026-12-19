use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use opencode_kernel::{Feature, KernelBuilder, OverlayRegistration, Slot};
use opencode_kit::client::{
    PathAttachment, Server,
    knowledge::{self, Document, Graph, Snapshot},
};
use opencode_kit::servers::ServerKey;
use rune::{DragPayload, El, Key, TextEdit, Tx};
use serde_json::json;

use crate::{App, Route, Source};

pub(crate) mod view;

static KNOWLEDGE: Slot<State> = Slot::new();

#[derive(Default)]
enum Screen {
    #[default]
    Closed,
    Loading,
    Graph,
    Preview(Document),
    Edit(Form),
    Discard(Form, Option<Route>),
    Saving(Form),
    Delete(Document),
    Failed(String),
}

struct Form {
    id: Option<String>,
    revision: Option<String>,
    error: Option<String>,
    session: Option<String>,
    title: TextEdit,
    markdown: TextEdit,
    instructions: bool,
    original_title: String,
    original_markdown: String,
}

impl Form {
    fn modified(&self) -> bool {
        self.title.text != self.original_title || self.markdown.text != self.original_markdown
    }
}

enum ResultData {
    Graph(Graph),
    Preview(Document),
    Saved,
    Attachment(Snapshot),
}

enum Target {
    Page(u64),
    Draft { key: String, server: ServerKey },
}

struct Completion {
    target: Target,
    result: Result<ResultData, String>,
}

#[derive(Default)]
struct State {
    screen: Screen,
    graph: Option<Graph>,
    scope: Option<Route>,
    return_tab: Option<String>,
    return_session: Option<String>,
    query: TextEdit,
    filter: Option<knowledge::Kind>,
    selected: Option<String>,
    pan: [f32; 2],
    pan_start: Option<[f32; 2]>,
    zoom: f32,
    drag_over: bool,
    request: u64,
    attachments: HashMap<(ServerKey, String), usize>,
    unused_edit: TextEdit,
    results: Arc<Mutex<Vec<Completion>>>,
}

struct SessionDrag {
    server: ServerKey,
    id: String,
}

fn state(s: &App) -> &State {
    s.kernel.slots.get(&KNOWLEDGE)
}

fn state_mut(s: &mut App) -> &mut State {
    s.kernel.slots.get_mut(&KNOWLEDGE)
}

fn worker(
    s: &mut App,
    target: Target,
    run: impl FnOnce(Server, String) -> Result<ResultData, String> + Send + 'static,
) {
    let result = Arc::clone(&state(s).results);
    let queue = Arc::clone(&result);
    let waker = (*s.waker).clone();
    let Source::Live { server, .. } = &*s.source else {
        if let Ok(mut results) = result.lock() {
            results.push(Completion {
                target,
                result: Err("Connect to a qcode server to use project knowledge.".into()),
            });
        }
        return;
    };
    let server = server.clone();
    let directory = match &*s.route {
        Route::Knowledge { directory, .. } => directory.clone(),
        _ => s.composer_directory(),
    };
    let target = Arc::new(Mutex::new(Some(target)));
    let pending = Arc::clone(&target);
    if rune::task::spawn("project-knowledge", move || {
        let response = run(server, directory);
        if let (Ok(mut queue), Ok(mut pending)) = (queue.lock(), pending.lock())
            && let Some(target) = pending.take()
        {
            queue.push(Completion {
                target,
                result: response,
            });
        }
        if let Some(waker) = waker {
            waker();
        }
    })
    .is_err()
        && let (Ok(mut queue), Ok(mut pending)) = (result.lock(), target.lock())
        && let Some(target) = pending.take()
    {
        queue.push(Completion {
            target,
            result: Err("Could not start the knowledge request.".into()),
        });
    }
}

fn request(
    s: &mut App,
    tx: &mut Tx,
    run: impl FnOnce(Server, String) -> Result<ResultData, String> + Send + 'static,
) {
    request_with(s, tx, Screen::Loading, run);
}

fn request_with(
    s: &mut App,
    tx: &mut Tx,
    screen: Screen,
    run: impl FnOnce(Server, String) -> Result<ResultData, String> + Send + 'static,
) {
    let knowledge = state_mut(s);
    knowledge.request += 1;
    knowledge.screen = screen;
    let request = knowledge.request;
    worker(s, Target::Page(request), run);
    tx.instant();
}

pub fn active(s: &App) -> bool {
    matches!(&*s.route, Route::Knowledge { .. }) && !s.settings_open()
}

fn enter(s: &mut App) {
    s.close_settings();
    if matches!(&*s.route, Route::Knowledge { .. }) {
        return;
    }
    let directory = if s.route == Route::Home {
        s.home_selected().map_or_else(
            || s.composer_directory(),
            |project| project.directory.clone(),
        )
    } else {
        s.composer_directory()
    };
    let server = crate::servers::runtime::desired(s);
    let route = Route::Knowledge {
        server: server.clone(),
        directory: directory.clone(),
    };
    let return_tab = s.current_tab();
    let return_session = match &*s.route {
        Route::Session { server: on, id }
            if on == &server
                && s.session(id)
                    .is_some_and(|item| item.directory == directory) =>
        {
            Some(id.clone())
        }
        _ => None,
    };
    state_mut(s).return_tab = return_tab;
    state_mut(s).return_session = return_session;
    *s.route = route;
    crate::servers::runtime::switch(s, &server);
}

fn select_scope(s: &mut App) -> bool {
    if !matches!(&*s.route, Route::Knowledge { .. }) || state(s).scope.as_ref() == Some(&s.route) {
        return false;
    }
    let scope = (*s.route).clone();
    let knowledge = state_mut(s);
    knowledge.scope = Some(scope);
    knowledge.graph = None;
    knowledge.query = TextEdit::new("");
    knowledge.filter = None;
    knowledge.selected = None;
    knowledge.pan = [0.0, 0.0];
    knowledge.pan_start = None;
    knowledge.zoom = 1.0;
    true
}

pub fn open(s: &mut App, tx: &mut Tx) {
    enter(s);
    if select_scope(s) || matches!(state(s).screen, Screen::Closed | Screen::Failed(_)) {
        refresh(s, tx);
    }
    tx.instant();
}

fn refresh(s: &mut App, tx: &mut Tx) {
    request(s, tx, |server, directory| {
        server.knowledge_graph(&directory).map(ResultData::Graph)
    });
}

fn attach_from_graph(s: &mut App, id: String, tx: &mut Tx) {
    let Route::Knowledge { directory, server } = &*s.route else {
        return;
    };
    let directory = directory.clone();
    let tab = state(s).return_tab.as_ref().and_then(|uid| {
        s.tab(uid)
            .filter(|tab| &tab.server == server && tab.directory == directory && s.tab_visible(tab))
            .map(|_| uid.clone())
    });
    if let Some(tab) = tab {
        s.select_tab(&tab, tx);
    } else {
        s.new_session(tx);
    }
    let source_directory = id.starts_with("memory~").then_some(directory);
    attach(s, id, source_directory, tx);
}

fn read(s: &mut App, id: String, tx: &mut Tx) {
    state_mut(s).selected = Some(id.clone());
    request(s, tx, move |server, directory| {
        server
            .knowledge_document(&directory, &id)
            .map(ResultData::Preview)
    });
}

fn edit_linked(s: &mut App, tx: &mut Tx) {
    let session = state(s).return_session.clone();
    let valid = match (&*s.route, session.as_deref()) {
        (Route::Knowledge { server, directory }, Some(id)) => {
            *server == crate::servers::runtime::current()
                && s.session(id)
                    .is_some_and(|item| &item.directory == directory)
        }
        _ => false,
    };
    if !valid {
        crate::status_toast::say(
            s,
            "Session unavailable",
            "Open the session again to link a memory.",
        );
        return;
    }
    edit(s, None, false, tx);
    if let Screen::Edit(form) = &mut state_mut(s).screen {
        form.session = session;
    }
}

fn cycle_filter(s: &mut App, tx: &mut Tx) {
    let knowledge = state_mut(s);
    knowledge.filter = match knowledge.filter {
        None => Some(knowledge::Kind::Session),
        Some(knowledge::Kind::Session) => Some(knowledge::Kind::Memory),
        Some(knowledge::Kind::Memory) => Some(knowledge::Kind::Instructions),
        Some(knowledge::Kind::Instructions) => None,
    };
    tx.instant();
}

fn edit(s: &mut App, document: Option<Document>, instructions: bool, tx: &mut Tx) {
    let (id, revision, title, markdown) = document.map_or_else(
        || (None, None, String::new(), String::new()),
        |document| {
            let body = if instructions {
                document.markdown
            } else {
                document
                    .markdown
                    .split_once('\n')
                    .map_or("", |(_, body)| body.trim_start())
                    .to_owned()
            };
            (
                Some(document.node.id),
                document.revision,
                document.node.title,
                body,
            )
        },
    );
    state_mut(s).screen = Screen::Edit(Form {
        id,
        revision,
        error: None,
        session: None,
        title: TextEdit::new(&title),
        markdown: TextEdit::new(&markdown),
        instructions,
        original_title: title,
        original_markdown: markdown,
    });
    tx.instant();
}

pub fn save_selection(s: &mut App, tx: &mut Tx) {
    let selected = s
        .kernel
        .slots
        .get(&crate::quote::QUOTE)
        .selected_text()
        .map(|(session, text)| (session.to_owned(), text.to_owned()));
    let Some((session, markdown)) = selected.filter(|(_, text)| !text.trim().is_empty()) else {
        crate::status_toast::say(s, "Save memory", "Select text in a session first.");
        return;
    };
    enter(s);
    select_scope(s);
    state_mut(s).request += 1;
    state_mut(s).screen = Screen::Edit(Form {
        id: None,
        revision: None,
        error: None,
        session: Some(session),
        title: TextEdit::new(""),
        markdown: TextEdit::new(&markdown),
        instructions: false,
        original_title: String::new(),
        original_markdown: String::new(),
    });
    tx.instant();
}

fn cancel_edit(s: &mut App, destination: Option<Route>, tx: &mut Tx) {
    let screen = std::mem::take(&mut state_mut(s).screen);
    state_mut(s).screen = match screen {
        Screen::Edit(form) if form.modified() => Screen::Discard(form, destination),
        Screen::Edit(_) => Screen::Graph,
        other => other,
    };
    tx.instant();
}

fn keep_editing(s: &mut App, tx: &mut Tx) {
    let screen = std::mem::take(&mut state_mut(s).screen);
    state_mut(s).screen = match screen {
        Screen::Discard(form, _) => Screen::Edit(form),
        other => other,
    };
    tx.instant();
}

fn discard_edit(s: &mut App, tx: &mut Tx) {
    let screen = std::mem::take(&mut state_mut(s).screen);
    if let Screen::Discard(_, destination) = screen {
        state_mut(s).screen = Screen::Graph;
        if let Some(route) = destination {
            if let Some(server) = route.server().cloned() {
                crate::servers::runtime::switch(s, &server);
            }
            *s.route = route;
        }
    } else {
        state_mut(s).screen = screen;
    }
    tx.instant();
}

fn save(s: &mut App, tx: &mut Tx) {
    let Screen::Edit(form) = &state(s).screen else {
        return;
    };
    let instructions = form.instructions;
    let body = if instructions {
        let mut body = json!({ "markdown": form.markdown.text });
        if let Some(revision) = &form.revision {
            body["revision"] = revision.as_str().into();
        }
        body
    } else {
        if form.title.text.trim().is_empty() {
            crate::status_toast::say(
                s,
                "Enter a memory title",
                "Give the memory a name before saving it.",
            );
            return;
        }
        knowledge::memory_payload(
            form.id.as_deref(),
            form.revision.as_deref(),
            &form.title.text,
            &form.markdown.text,
            form.session.as_deref(),
        )
    };
    let Screen::Edit(form) = std::mem::take(&mut state_mut(s).screen) else {
        return;
    };
    request_with(s, tx, Screen::Saving(form), move |server, directory| {
        server
            .save_knowledge(&directory, body, instructions)
            .map(|_| ResultData::Saved)
    });
}

fn remove(s: &mut App, tx: &mut Tx) {
    let Screen::Delete(document) = &state(s).screen else {
        return;
    };
    let id = document.node.id.clone();
    request(s, tx, move |server, directory| {
        server
            .remove_knowledge(&directory, &id)
            .map(|()| ResultData::Saved)
    });
}

fn attach(s: &mut App, id: String, source_directory: Option<String>, tx: &mut Tx) {
    if matches!(&*s.route, Route::Home) {
        s.new_session(tx);
    }
    let Some(key) = crate::restore::draft_key(&s.route) else {
        crate::status_toast::say(s, "Attach Markdown", "Open a session draft first.");
        return;
    };
    let server = crate::servers::runtime::active(s).clone();
    *state_mut(s)
        .attachments
        .entry((server.clone(), key.clone()))
        .or_default() += 1;
    worker(
        s,
        Target::Draft { key, server },
        move |server, directory| {
            server
                .knowledge_snapshot(source_directory.as_deref().unwrap_or(&directory), &id)
                .map(ResultData::Attachment)
        },
    );
    tx.instant();
}

pub fn attach_session(s: &mut App, source: &ServerKey, id: &str, new: bool, tx: &mut Tx) {
    if crate::servers::runtime::active(s) != source {
        crate::status_toast::say(
            s,
            "Attach session",
            "Choose a session on the same server as the draft.",
        );
        return;
    }
    if new && !matches!(&*s.route, Route::Draft(_)) {
        s.new_session(tx);
    }
    if s.has_composer() {
        attach(s, format!("session~{id}"), None, tx);
    }
}

pub fn attachment_pending(s: &App) -> bool {
    crate::restore::draft_key(&s.route).is_some_and(|key| {
        state(s)
            .attachments
            .contains_key(&(crate::servers::runtime::active(s).clone(), key))
    })
}

pub fn can_attach_session(s: &App, server: &ServerKey) -> bool {
    !cfg!(target_arch = "wasm32")
        && s.has_composer()
        && crate::servers::runtime::active(s) == server
}

pub fn over_drop(s: &App) -> bool {
    state(s).drag_over
}

pub fn session_drag_source(el: El, server: ServerKey, id: String) -> El {
    if cfg!(target_arch = "wasm32") {
        return el;
    }
    el.on_drag_payload(move |s: &App| {
        can_attach_session(s, &server).then(|| {
            DragPayload::new(SessionDrag {
                server: server.clone(),
                id: id.clone(),
            })
        })
    })
    .drag_preview_label("Session Markdown")
}

pub fn drag_handle(p: &crate::palette::Pal, server: ServerKey, id: String) -> El {
    let press_server = server.clone();
    let press_id = id.clone();
    let handle = rune::row()
        .key("knowledge-drag-handle")
        .role("button")
        .label("Attach session Markdown")
        .help("Drag to attach session Markdown")
        .focusable(true)
        .size(21.0, 21.0)
        .center()
        .radius(4.0)
        .fill(p.bg_deep)
        .hover(p.hover)
        .child(rune::icon(&rune_theme_opencode::icons::LINK, 13.0).color(p.icon_muted))
        .on_press_tx(move |s: &mut App, tx| attach_session(s, &press_server, &press_id, false, tx));
    session_drag_source(handle, server, id)
}

pub fn session_drop_target(el: El) -> El {
    if cfg!(target_arch = "wasm32") {
        return el;
    }
    el.accepts_payload(|s: &App, payload| {
        payload
            .downcast_ref::<SessionDrag>()
            .is_some_and(|drag| can_attach_session(s, &drag.server))
    })
    .on_payload_hover(|s: &mut App, hover, tx| {
        let over = hover.over();
        if over != over_drop(s) {
            state_mut(s).drag_over = over;
            tx.instant();
        } else {
            tx.live_only();
        }
    })
    .on_payload_drop_as(|s: &mut App, drag: &SessionDrag, _, tx| {
        attach_session(s, &drag.server, &drag.id, false, tx);
    })
}

fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let scope = state(s).scope.clone();
    if let Some(scope) = scope.clone().filter(|scope| scope != &*s.route)
        && matches!(state(s).screen, Screen::Discard(_, _))
    {
        if let Route::Knowledge { server, .. } = &scope {
            crate::servers::runtime::switch(s, server);
        }
        *s.route = scope;
        tx.instant();
        return true;
    }
    if let Some(scope) = scope.filter(|scope| scope != &*s.route)
        && matches!(&state(s).screen, Screen::Edit(form) if form.modified())
    {
        let destination = (*s.route).clone();
        if let Route::Knowledge { server, .. } = &scope {
            crate::servers::runtime::switch(s, server);
        }
        *s.route = scope;
        cancel_edit(s, Some(destination), tx);
        return true;
    }
    let entered = select_scope(s) || (active(s) && matches!(state(s).screen, Screen::Closed));
    if entered {
        refresh(s, tx);
    }
    let results = state(s)
        .results
        .lock()
        .map(|mut results| std::mem::take(&mut *results))
        .unwrap_or_default();
    let changed = entered || !results.is_empty();
    for Completion { target, result } in results {
        match target {
            Target::Page(request) if request == state(s).request => {
                match result {
                    Ok(ResultData::Graph(graph)) => {
                        let knowledge = state_mut(s);
                        if knowledge
                            .selected
                            .as_ref()
                            .is_some_and(|id| !graph.nodes.iter().any(|node| &node.id == id))
                        {
                            knowledge.selected = None;
                        }
                        knowledge.graph = Some(graph);
                        knowledge.screen = Screen::Graph;
                    }
                    Ok(ResultData::Preview(document)) => {
                        state_mut(s).screen = Screen::Preview(document)
                    }
                    Ok(ResultData::Saved) => {
                        if state(s).scope.as_ref() == Some(&s.route) {
                            refresh(s, tx);
                        } else {
                            state_mut(s).screen = Screen::Closed;
                        }
                    }
                    Err(error) => {
                        let knowledge = state_mut(s);
                        knowledge.screen = match std::mem::take(&mut knowledge.screen) {
                            Screen::Saving(mut form) => {
                                form.error = Some(error);
                                Screen::Edit(form)
                            }
                            _ => Screen::Failed(error),
                        };
                    }
                    _ => {}
                }
                tx.instant();
            }
            Target::Draft { key, server } => {
                let pending = (server.clone(), key.clone());
                let attachments = &mut state_mut(s).attachments;
                if let Some(count) = attachments.get_mut(&pending) {
                    *count -= 1;
                    if *count == 0 {
                        attachments.remove(&pending);
                    }
                }
                if &server != crate::servers::runtime::active(s) || s.tab(&key).is_none() {
                    continue;
                }
                match result {
                    Ok(ResultData::Attachment(snapshot)) => {
                        s.land_upload(
                            Some(&key),
                            PathAttachment {
                                name: snapshot.name,
                                mime: "text/plain".into(),
                                path: snapshot.uri,
                            },
                        );
                        if crate::restore::draft_key(&s.route).as_deref() == Some(&key) {
                            s.composer.focused = true;
                            tx.focus("prompt", false);
                        }
                    }
                    Err(error) => crate::status_toast::say(s, "Could not attach Markdown", &error),
                    _ => {}
                }
                tx.instant();
            }
            _ => {}
        }
    }
    changed
}

pub struct KnowledgeFeature;

impl Feature<App> for KnowledgeFeature {
    fn id(&self) -> &'static str {
        "feature.knowledge"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&KNOWLEDGE);
        if cfg!(target_arch = "wasm32") {
            return;
        }
        builder.register_overlay(
            OverlayRegistration::<App>::new("knowledge-keys").with_key_in(
                crate::overlays::key_band::LOW,
                |s, ev, tx| {
                    if !active(s) {
                        return false;
                    }
                    if ev.key == Key::Escape && matches!(state(s).screen, Screen::Edit(_)) {
                        cancel_edit(s, None, tx);
                        return true;
                    }
                    if ev.key == Key::Escape && matches!(state(s).screen, Screen::Discard(_, _)) {
                        keep_editing(s, tx);
                        return true;
                    }
                    if ev.key == Key::Escape && matches!(state(s).screen, Screen::Preview(_)) {
                        state_mut(s).screen = Screen::Graph;
                        tx.instant();
                        return true;
                    }
                    false
                },
            ),
        );
        builder.schedule(
            crate::tick::stage::REACT_SHELL,
            "knowledge.poll",
            |s, _, tx| poll(s, tx),
        );
    }
}

fn graph_scene(s: &mut App) {
    use knowledge::{Edge, Kind, Node};
    let entries = [
        (
            "session~ses_review",
            Kind::Session,
            "Review release checklist",
            "qcode",
        ),
        (
            "session~ses_models",
            Kind::Session,
            "Configure local models",
            "qcode",
        ),
        (
            "session~ses_docs",
            Kind::Session,
            "Write workspace documentation",
            "qcode",
        ),
        (
            "memory~decisions",
            Kind::Memory,
            "Release decisions",
            "qcode",
        ),
        ("memory~models", Kind::Memory, "Local model setup", "qcode"),
        ("instructions", Kind::Instructions, "AGENTS.md", "qcode"),
        (
            "session~ses_launch",
            Kind::Session,
            "Plan launch notes",
            "Docs",
        ),
    ];
    let nodes = entries
        .into_iter()
        .map(|(id, kind, title, project)| Node {
            id: id.into(),
            kind,
            title: title.into(),
            project: project.into(),
            external: project != "qcode",
            session_id: id.strip_prefix("session~").map(str::to_owned),
        })
        .collect();
    let edges = [(0, 3), (1, 4), (0, 6), (2, 0), (2, 5), (2, 3)]
        .into_iter()
        .map(|(from, to)| Edge {
            from: entries[from].0.into(),
            to: entries[to].0.into(),
        })
        .collect();
    enter(s);
    select_scope(s);
    let knowledge = state_mut(s);
    knowledge.graph = Some(Graph { nodes, edges });
    knowledge.selected = Some(entries[0].0.into());
    knowledge.zoom = 1.0;
    knowledge.screen = Screen::Graph;
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("knowledge-graph", graph_scene),
    ("knowledge-graph-light", |s| {
        s.settings.scheme = crate::settings::Scheme::Light;
        graph_scene(s);
    }),
    ("knowledge-draft", |s| {
        crate::scenes::side_tabs(s);
        s.settings.sidebar_organize = crate::settings::Organize::Recent;
        *s.sidebar_open = true;
        s.open_draft_tab();
    }),
]);
