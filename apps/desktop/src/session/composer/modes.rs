//! qcode's per-composer modes. The server's goal plugin owns continuation, review,
//! and stop conditions (packages/core/src/plugin/goal.ts). The existing goal pill
//! (packages/gui-plugins/src/goal/renderer.tsx) remains the detailed progress UI.
use std::collections::HashMap;

use opencode_kernel::{KernelBuilder, Slot};
use opencode_kit::client::{Prompt, Write};
use opencode_kit::model::ModelRef;
use rune::Tx;

use crate::pickers::{Effort, PickerHost};
use crate::{App, Route};

static MODES: Slot<HashMap<Route, State>> = Slot::new();
static RETURN: Slot<Return> = Slot::new();
pub(crate) const RETURN_SECS: f64 = 1.05;

// Only the currently visible surface needs to survive a mode switch. The GPU
// runs the transition, then the original interactive wordmark takes its place.
#[derive(Default)]
enum Return {
    #[default]
    Idle,
    Gathering {
        route: Route,
        until: f64,
    },
}

enum Transition<'a> {
    Leave(&'a Route, f64),
    Finish,
}

impl Return {
    fn step(&mut self, event: Transition<'_>) {
        *self = match event {
            Transition::Leave(route, now) => Self::Gathering { route: route.clone(), until: now + RETURN_SECS },
            Transition::Finish => Self::Idle,
        };
    }
}

pub(crate) fn register(builder: &mut KernelBuilder<App>) {
    builder.register_slot(&MODES);
    builder.register_slot(&RETURN);
    builder.schedule(crate::tick::stage::REACT_SHELL, "composer.modes", |s, _, tx| {
        let Return::Gathering { route, until } = s.kernel.slots.untracked(&RETURN) else { return false };
        let now = *s.clock;
        let reduced = *s.appearance_state.reduced_motion;
        if !reduced && *s.route == *route && now < *until {
            tx.wake_after(std::time::Duration::from_secs_f64(*until - now));
            return false;
        }
        s.kernel.slots.get_mut(&RETURN).step(Transition::Finish);
        tx.instant();
        true
    });
}

pub(crate) fn returning(s: &App) -> bool {
    matches!(s.kernel.slots.get(&RETURN), Return::Gathering { route, .. } if *route == *s.route)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Standard,
    Ultra,
    Infinity,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Goal {
    #[default]
    Ready,
    Starting(String),
    Following,
    Paused,
}

// The server goal can also change from /goal or the pill, even in Standard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub mode: Mode,
    goal: Goal,
    reasoning: Reasoning,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Reasoning {
    #[default]
    Automatic,
    Manual(String),
}

enum Event<'a> {
    Choose(Mode),
    PickEffort(String),
    Sent(String),
    Answered(&'a str, bool),
    Status(&'a str),
}

enum Effect {
    Pause,
    ReleaseWordmark,
}

fn step(state: &mut State, event: Event<'_>) -> Option<Effect> {
    use Goal::*;
    match event {
        Event::Choose(next) => {
            let effect = match (state.mode, next) {
                (Mode::Infinity, Mode::Infinity) => None,
                (Mode::Infinity, _) if state.following() => Some(Effect::Pause),
                (_, Mode::Infinity) => Some(Effect::ReleaseWordmark),
                _ => None,
            };
            state.mode = next;
            state.reasoning = Reasoning::Automatic;
            return effect;
        }
        Event::PickEffort(key) => state.reasoning = Reasoning::Manual(key),
        Event::Sent(id) => state.goal = Starting(id),
        Event::Answered(id, ok) => {
            if matches!(&state.goal, Starting(request) if request == id) {
                state.goal = if ok { Following } else { Ready };
            }
        }
        Event::Status(status) => {
            state.goal = match status {
                "active" => Following,
                "paused" => Paused,
                _ => Ready,
            };
        }
    }
    None
}

impl State {
    pub fn infinity(&self) -> bool {
        self.mode == Mode::Infinity
    }

    pub fn following(&self) -> bool {
        matches!(self.goal, Goal::Following | Goal::Starting(_))
    }

    pub fn paused(&self) -> bool {
        self.goal == Goal::Paused
    }

    pub fn ready(&self) -> bool {
        self.infinity() && !self.following()
    }
}

impl Mode {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Ultra => "Ultra",
            Self::Infinity => "Infinity",
        }
    }
}

pub(crate) fn current(s: &App) -> &State {
    const DEFAULT: State = State { mode: Mode::Standard, goal: Goal::Ready, reasoning: Reasoning::Automatic };
    s.kernel.slots.get(&MODES).get(&*s.route).unwrap_or(&DEFAULT)
}

fn save(s: &mut App, route: Route, next: State) {
    if next == State::default() {
        forget(s, &route);
    } else {
        s.kernel.slots.get_mut(&MODES).insert(route, next);
    }
}

pub(crate) fn transfer(s: &mut App, from: Route, to: Route) {
    if let (Route::Draft(_), Route::Session { id, .. }) = (&from, &to) {
        hold_effort(s, id);
    }
    if s.kernel.slots.untracked(&MODES).contains_key(&from) {
        let modes = s.kernel.slots.get_mut(&MODES);
        if let Some(mode) = modes.remove(&from) {
            modes.insert(to, mode);
        }
    }
}

// packages/core/src/variant.ts publishes effort, budget and thinking variants.
// Only select levels the current provider actually offers. Unknown custom
// presets may change more than reasoning and must never be chosen implicitly.
pub(crate) fn strongest<'a>(s: &'a App, model: &ModelRef) -> Option<&'a str> {
    let options = &s.pickers().catalog.models.iter().find(|m| m.id() == model.id && m.provider() == model.provider)?.variants;
    ["max", "xhigh", "high", "thinking", "medium"]
        .into_iter()
        .find_map(|level| options.iter().find(|v| v.eq_ignore_ascii_case(level)).map(String::as_str))
}

pub(crate) fn adjust_effort(s: &App, model: &mut ModelRef) {
    let state = current(s);
    if state.mode != Mode::Ultra || matches!(&state.reasoning, Reasoning::Manual(key) if *key == model.key()) {
        return;
    }
    if let Some(level) = strongest(s, model) {
        model.variant = level.to_owned();
    }
}

pub(crate) fn picked_effort(s: &mut App) {
    if current(s).mode != Mode::Ultra {
        return;
    }
    let model = s.base_selection().model;
    if let Some(state) = s.kernel.slots.get_mut(&MODES).get_mut(&*s.route) {
        step(state, Event::PickEffort(model.key()));
    }
}

// packages/app/src/composer/submit.ts applies model switches to the session.
// Keep the ordinary choice as a pending local pick when Ultra goes on the wire.
// It survives the switch echo without changing the provider's saved preference.
pub(crate) fn hold_effort(s: &mut App, session: &str) {
    if current(s).mode != Mode::Ultra {
        return;
    }
    let mut pick = s.base_selection();
    if s.selection().model.variant == pick.model.variant {
        return;
    }
    pick.effort = Effort::Chosen;
    s.composer_ext.pickers.selections.insert(session.to_owned(), pick);
    crate::pickers::saved::save(s, session);
}

pub(crate) fn forget(s: &mut App, route: &Route) {
    s.kernel.slots.get_mut(&MODES).remove(route);
}

pub(crate) fn choose(s: &mut App, mode: Mode, tx: &mut Tx) {
    let mut next = current(s).clone();
    let leaving = next.infinity() && mode != Mode::Infinity;
    match step(&mut next, Event::Choose(mode)) {
        Some(Effect::Pause) => {
            if let Route::Session { id, .. } = &*s.route {
                let prompt = Prompt { command: Some("goal".into()), text: "pause".into(), ..Default::default() };
                if !s.write(Write::Send { session: id.clone(), prompt }) {
                    return;
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Some(Effect::ReleaseWordmark) if matches!(*s.route, Route::Draft(_)) => {
            // The alternate logo has no pin board, lodger, or invisible drag targets.
            s.kernel.slots.get_mut(&crate::egg::EGG).live = None;
            crate::egg::gpu::set_animating(false);
        }
        _ => {}
    }
    if mode == Mode::Infinity || *s.appearance_state.reduced_motion {
        s.kernel.slots.get_mut(&RETURN).step(Transition::Finish);
    } else if leaving {
        s.kernel.slots.get_mut(&RETURN).step(Transition::Leave(&s.route, *s.clock));
        tx.wake_after(std::time::Duration::from_secs_f64(RETURN_SECS));
    }
    save(s, (*s.route).clone(), next);
    tx.instant();
    s.focus_composer(tx);
}

pub(crate) fn goal_changed(s: &mut App, data: &serde_json::Value) -> bool {
    let data = if data.get("sessionID").is_some() { data } else { &data["data"] };
    let Some(id) = data["sessionID"].as_str() else { return false };
    let route = Route::here(id.into());
    let existing = s.kernel.slots.untracked(&MODES).get(&route);
    let mut next = existing.cloned().unwrap_or_default();
    step(&mut next, Event::Status(data["goal"]["status"].as_str().unwrap_or("cleared")));
    if existing == Some(&next) {
        return false;
    }
    save(s, route, next);
    true
}

pub(crate) fn answered(s: &mut App, session: &str, id: &str, ok: bool) {
    let route = Route::here(session.to_owned());
    if matches!(s.kernel.slots.untracked(&MODES).get(&route).map(|m| &m.goal), Some(Goal::Starting(request)) if request == id)
        && let Some(mode) = s.kernel.slots.get_mut(&MODES).get_mut(&route)
    {
        step(mode, Event::Answered(id, ok));
    }
}

/// Validate before taking files, context or quotes out of the editor. The server
/// strips one pair of quotes and treats three bare words as control commands.
pub(crate) fn validate(s: &mut App, objective: &str) -> bool {
    let text = objective.trim();
    let bare = text.trim_matches(['"', '\'', '“', '”', '‘', '’']).trim();
    let why = if bare.is_empty() || ["pause", "resume", "clear"].iter().any(|w| bare.eq_ignore_ascii_case(w)) {
        "Describe the task you want qcode to finish."
    } else if text.encode_utf16().count() > 4_000 {
        "Shorten the goal to 4,000 characters or use Standard mode."
    } else if s.slash_command("/goal").is_none() {
        "Infinity requires a server with /goal. Wait for commands to load or switch to Standard."
    } else {
        return true;
    };
    crate::status_toast::say(s, "Goal not sent", why);
    false
}

/// Use a command once per objective. Its synthetic kickoff has no user message
/// ID to reconcile, so it must not be replayed by the ordinary prompt outbox.
pub(crate) fn start(s: &mut App, mut prompt: Prompt, tx: &mut Tx) {
    let starting = matches!(*s.route, Route::Draft(_));
    let id = match &*s.route {
        Route::Draft(_) => opencode_kit::client::session_id(),
        Route::Session { id, .. } => id.clone(),
        _ => return,
    };
    prompt.command = Some("goal".into());
    let Some(request) = prompt.id.clone() else { return };
    let sent = crate::send_failed::Sent::new(
        &id,
        &request,
        crate::prompt_history::Entry::of(&s.composer),
        s.composer_ext.attach.files.clone(),
        prompt.attachments.clone(),
        false,
    )
    .with_prompt(&prompt);
    let staged = s.session(&id).and_then(|i| i.revert()).is_some();
    let model = prompt.model.clone();
    let write = if starting {
        s.start_write(id.clone(), prompt)
    } else if staged {
        Write::SendFromRevert { session: id.clone(), prompt }
    } else {
        Write::Send { session: id.clone(), prompt }
    };
    if !s.write(write) {
        return;
    }
    if !starting && let Some(model) = model {
        s.composer_ext.pickers.note_switched(&id, model);
    }
    s.unsent.note(sent);
    step(s.kernel.slots.get_mut(&MODES).entry((*s.route).clone()).or_default(), Event::Sent(request));
    s.composer.clear();
    s.composer_ext.attach.files.clear();
    s.composer_ext.attach.paths.clear();
    s.composer_ext.attach.context.clear();
    s.kernel.slots.get_mut(&crate::quote::QUOTE).take();
    s.clear_line_comments(&id);
    s.stops.forget(&id);
    if staged {
        s.commit_staged_revert(&id);
    }
    if starting {
        s.start(&id, tx);
    }
    crate::plugin_host::services::composer_state::on_composer_edit(s);
    tx.instant();
}
