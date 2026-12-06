//! The first native window's brief wordmark reveal, over the live workspace.

use std::time::Duration;

use opencode_kernel::{KernelBuilder, Slot};
use opencode_ui::{palette::Pal, qcode_wordmark};
use rune::{Cx, El, Tx, el};

use crate::App;

const REVEAL: f64 = 0.32;
const FADE_AT: f64 = 0.46;
const DURATION: f64 = 0.66;

#[derive(Clone, Copy, Default)]
enum State {
    #[default]
    Done,
    Armed,
    Playing {
        since: f64,
    },
}

enum Event {
    Arm,
    Tick(f64),
    Dismiss,
}

static OPENING: Slot<State> = Slot::new();

fn step(s: &mut App, event: Event) -> bool {
    let current = *s.kernel.slots.untracked(&OPENING);
    let next = match (current, event) {
        (_, Event::Arm) => State::Armed,
        (State::Armed, Event::Tick(now)) => State::Playing { since: now },
        (State::Playing { since }, Event::Tick(now)) if now - since >= DURATION => State::Done,
        (State::Armed | State::Playing { .. }, Event::Dismiss) => State::Done,
        _ => return false,
    };
    *s.kernel.slots.get_mut(&OPENING) = next;
    true
}

pub(crate) fn arm(s: &mut App) {
    step(s, Event::Arm);
}

pub(super) fn dismiss(s: &mut App) -> bool {
    step(s, Event::Dismiss)
}

pub(crate) fn register(b: &mut KernelBuilder<App>) {
    b.register_slot(&OPENING);
    b.schedule(
        crate::tick::stage::REACT_SHELL,
        "opening.poll",
        |s, _, tx| poll(s, tx),
    );
}

fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let event = if *s.appearance_state.reduced_motion {
        Event::Dismiss
    } else {
        Event::Tick(*s.clock)
    };
    let changed = step(s, event);
    if matches!(*s.kernel.slots.untracked(&OPENING), State::Playing { .. }) {
        tx.wake_after(Duration::from_millis(16));
        return true;
    }
    changed
}

pub(super) fn layer(s: &App, p: &Pal, cx: &Cx<App>) -> Option<El> {
    use crate::settings::ReduceMotion;
    if *s.appearance_state.reduced_motion
        || (s.settings.reduce_motion == ReduceMotion::System && cx.system_reduced_motion())
    {
        return None;
    }

    let elapsed = match *s.kernel.slots.get(&OPENING) {
        State::Done => return None,
        State::Armed => 0.0,
        State::Playing { since } => (*s.clock - since).clamp(0.0, DURATION),
    };
    let opacity = (1.0 - (elapsed - FADE_AT) / (DURATION - FADE_AT)).clamp(0.0, 1.0) as f32;
    let sweep = elapsed / REVEAL * (qcode_wordmark::COLUMNS as f64 + 8.0);
    let (stem, weak) = crate::egg::view::letter_colors(p);
    let width = cx
        .layout_size("zoom")
        .map_or(224.0, |[w, _]| (w * 0.6).min(224.0));
    let logo = qcode_wordmark::view(width / qcode_wordmark::WIDTH as f32, stem, weak, |column| {
        let reveal = ((sweep - column as f64) / 8.0).clamp(0.0, 1.0);
        (0.16 + 0.84 * (1.0 - (1.0 - reveal).powi(3))) as f32
    });

    // Like the Electron startup splash, the brand draws once and gives way to the workspace.
    // This layer has no pointer handlers and never takes focus.
    let edge = Some(0.0);
    Some(
        el().key("opening-wordmark")
            .pin(edge, edge, edge, edge)
            .instant_changes()
            .center()
            .fill(p.bg_base)
            .layer_opacity(opacity)
            .a11y_hidden()
            .child(logo),
    )
}
