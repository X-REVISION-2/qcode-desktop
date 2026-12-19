//! The first native window's brief wordmark reveal, over the live workspace.

use std::time::Duration;

use opencode_kernel::{KernelBuilder, Slot};
use opencode_ui::{palette::Pal, qcode_wordmark};
use rune::{Color, Cx, El, Shape, Tx, canvas_with};

use crate::App;

const RISE: f64 = 0.80;
const BURST_AT: f64 = 1.02;
const DURATION: f64 = 1.52;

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
    b.add_visibility("opening.visibility", |s, shown, _| {
        if !shown {
            dismiss(s);
        }
    });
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
    let phase = if elapsed < RISE {
        Phase::Rise((elapsed / RISE) as f32)
    } else if elapsed < BURST_AT {
        Phase::Hold
    } else {
        Phase::Burst(((elapsed - BURST_AT) / (DURATION - BURST_AT)) as f32)
    };
    let background = p.bg_base;
    let colors = crate::egg::view::letter_colors(p);

    let edge = Some(0.0);
    Some(
        canvas_with(move |size, _| paint(size, phase, background, colors))
            .key("opening-wordmark")
            .pin(edge, edge, edge, edge)
            .instant_changes()
            .a11y_hidden(),
    )
}

#[derive(Clone, Copy)]
enum Phase {
    Rise(f32),
    Hold,
    Burst(f32),
}

fn paint(
    [width, height]: [f32; 2],
    phase: Phase,
    bg: Color,
    (stem, weak): (Color, Color),
) -> Shape {
    use qcode_wordmark::{COLUMNS, HEIGHT, PITCH, WIDTH, pins};

    let reveal = match phase {
        Phase::Burst(t) => smoothstep(((t - 0.08) / 0.84).clamp(0.0, 1.0)),
        _ => 0.0,
    };
    let mut shape = Shape::new().rect([0.0, 0.0, width, height], bg.alpha(bg.a * (1.0 - reveal)));
    let scale = (width * 0.66).min(height * 1.3).min(360.0) / WIDTH as f32;
    let pitch = PITCH as f32 * scale;
    let pin_size = qcode_wordmark::PIN_SIZE as f32 * scale;
    let left = (width - WIDTH as f32 * scale) * 0.5;
    let top = (height - HEIGHT as f32 * scale) * 0.5;

    for (column, row, pin) in pins() {
        let target_x = left + (column as f32 + 0.5) * pitch;
        let target_y = top + (row as f32 + 0.5) * pitch;
        let seed = (row * COLUMNS + column) as u32 * 4;
        let (x, y, stretch, opacity) = match phase {
            Phase::Rise(t) => {
                let delay = noise(seed) * 0.24;
                let flight = ((t - delay) / (1.0 - delay)).clamp(0.0, 1.0);
                let travel = 1.0 - (1.0 - flight).powi(3);
                let start_x = width * (0.12 + noise(seed + 1) * 0.76);
                let start_y = height + pin_size * 2.0;
                let arc = (noise(seed + 2) - 0.5) * width * 0.30;
                (
                    start_x + (target_x - start_x) * travel + arc * 4.0 * travel * (1.0 - travel),
                    start_y + (target_y - start_y) * travel,
                    1.0 + 1.7 * (1.0 - flight).powi(2),
                    smoothstep((flight * 5.0).min(1.0)),
                )
            }
            Phase::Hold => (target_x, target_y, 1.0, 1.0),
            Phase::Burst(t) => {
                let (dy, dx) = (noise(seed + 2) * std::f32::consts::TAU).sin_cos();
                let speed = pitch * (10.0 + noise(seed + 3) * 30.0);
                let travel = t * (1.65 - 0.65 * t);
                (
                    target_x + (dx * speed + (target_x - width * 0.5) * 0.55) * travel,
                    target_y + dy * speed * travel + pitch * 8.0 * t * t,
                    1.0,
                    1.0 - smoothstep(((t - 0.12) / 0.88).clamp(0.0, 1.0)),
                )
            }
        };
        if opacity > 0.0 {
            let color = if pin == 1 { weak } else { stem };
            let h = pin_size * stretch;
            shape = shape.rect(
                [x - pin_size * 0.5, y - h * 0.5, pin_size, h],
                color.alpha(color.a * opacity),
            );
        }
    }
    shape
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Stable variation per pin, so a particle keeps its trajectory across frames and resizes.
fn noise(seed: u32) -> f32 {
    let mut x = seed.wrapping_add(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    ((x ^ (x >> 16)) >> 8) as f32 / 16_777_216.0
}
