//! Live Playground overrides for Qcode surfaces with stable customization IDs.

mod model;
mod view;

use opencode_kernel::Slot;
use rune::{Drag, ElementInfo, Phase, TextEdit, Tx};

use crate::App;
use model::{Field, Patch, Patches, Profile, Target};

pub(crate) use model::{
    COMPOSER, HOME, POPUP, SEARCH, SIDEBAR, TIMELINE, TITLE, home_session_row, part, prompt_aura, prompt_style, surface, symbol, timeline_row, typography,
};
pub(crate) use view::{settings, stage};

pub(crate) static EDITOR: Slot<State> = Slot::new();
const CANVAS: &str = "playground-editor-canvas";
const HANDLE_SIZE: f32 = 12.0;

#[derive(Default)]
pub(crate) struct State {
    story: Option<(&'static str, &'static str)>,
    profile: Profile,
    revision: Option<u64>,
    draft: Patches,
    undo: Vec<Patches>,
    redo: Vec<Patches>,
    mode: Mode,
    selection: Option<String>,
    nodes: Vec<Node>,
    canvas: [f32; 4],
    canvas_scale: f32,
    query: TextEdit,
    elements: Elements,
    property: Option<Field>,
    value: TextEdit,
    message: Option<&'static str>,
    next_inspection: f64,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Elements {
    #[default]
    Editable,
    All,
}

#[derive(Default)]
enum Mode {
    #[default]
    Interact,
    Edit,
    Drag(DragEdit),
    Input(Patches),
    Review {
        profile: Profile,
        draft: Patches,
    },
}

struct DragEdit {
    before: Patches,
    id: String,
    kind: Handle,
    start: [f32; 2],
    scale: f32,
}

#[derive(Clone, Copy)]
enum Handle {
    Move,
    Resize,
}

#[derive(Clone, PartialEq)]
struct Node {
    path: String,
    name: String,
    parent: Option<String>,
    depth: usize,
    visible: [f32; 4],
    parent_position: [f32; 2],
    local_size: [f32; 2],
    scale: f32,
    parent_scale: f32,
    target: Option<String>,
}

fn visible() -> bool {
    !crate::headless() || crate::app::flag("--playground-editor")
}

fn state(s: &App) -> &State {
    s.kernel.slots.get(&EDITOR)
}
fn state_mut(s: &mut App) -> &mut State {
    s.kernel.slots.get_mut(&EDITOR)
}

pub(super) fn story(s: &mut App, story: &'static str, variant: &'static str) {
    let editor = state_mut(s);
    editor.story = Some((story, variant));
    editor.draft = model::load_draft(story, variant);
    editor.profile = Profile::load();
    editor.revision = Some(model::revision());
}

pub(super) fn current_story(s: &App) -> Option<(&'static str, &'static str)> {
    state(s).story
}

pub(super) fn keep(stage: &App) {
    let editor = state(stage);
    if matches!(editor.mode, Mode::Input(_)) {
        model::save_draft(editor);
    }
}

pub(crate) fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let changed = model::poll(s, tx);
    let editor = state(s);
    if editor.story.is_some() && editor.editing() {
        // Read the presented stage after scrolling, motion and virtual mounts have settled.
        if now >= editor.next_inspection {
            state_mut(s).next_inspection = now + 0.10;
            inspect(tx, None);
        }
        tx.wake_at(state(s).next_inspection);
    }
    changed
}

impl State {
    fn has_story(&self) -> bool {
        self.story.is_some()
    }
    fn editing(&self) -> bool {
        !matches!(self.mode, Mode::Interact)
    }
    fn review(&self) -> bool {
        matches!(self.mode, Mode::Review { .. })
    }
    fn node(&self) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|node| Some(&node.path) == self.selection.as_ref())
    }

    fn target(&self) -> Option<(Target, &str)> {
        let id = self.node()?.target.as_deref()?;
        if self
            .nodes
            .iter()
            .filter(|node| node.target.as_deref() == Some(id))
            .count()
            != 1
        {
            return None;
        }
        Some((model::target(id)?, id))
    }

    fn handle_at(&self, [px, py]: [f32; 2]) -> Option<Handle> {
        let (target, id) = self.target()?;
        let [x, y, w, h] = self.node()?.visible;
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let size = HANDLE_SIZE * self.canvas_scale;
        let inside = |left, top| (left..=left + size).contains(&px) && (top..=top + size).contains(&py);
        if inside(x + w - size, y + h - size) {
            return Some(Handle::Resize);
        }
        (self.patch(target, id).free == Some(true) && inside(x, y)).then_some(Handle::Move)
    }

    fn patch(&self, target: Target, id: &str) -> Patch {
        model::effective(self, target, id, &self.profile)
    }
    fn has_live_changes(&self) -> bool {
        self.draft
            .iter()
            .any(|(id, patch)| self.can_apply(id) && !patch.empty())
    }

    fn can_apply(&self, id: &str) -> bool {
        model::target(id).is_some_and(|target| target.live)
            && self
                .nodes
                .iter()
                .filter(|node| node.target.as_deref() == Some(id))
                .count()
                == 1
    }

    fn toggle(&mut self) {
        self.finish_input();
        self.mode = if self.editing() { Mode::Interact } else { Mode::Edit };
        self.message = None;
    }

    fn select(&mut self, path: String) {
        if self.selection.as_ref() == Some(&path) {
            return;
        }
        self.finish_input();
        self.selection = Some(path);
        self.property = None;
        self.message = None;
    }

    fn select_field(&mut self, field: Field) {
        self.finish_input();
        self.property = Some(field);
        let current = self
            .target()
            .and_then(|(target, id)| self.patch(target, id).get(field).map(str::to_owned))
            .unwrap_or_default();
        self.value.replace_text(current);
        self.message = None;
    }

    fn record(&mut self, before: Patches) {
        if self.draft == before {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > 80 {
            self.undo.remove(0);
        }
        self.redo.clear();
        model::save_draft(self);
    }

    fn edit(&mut self, f: impl FnOnce(&mut Patches)) {
        self.finish_input();
        let before = self.draft.clone();
        f(&mut self.draft);
        self.draft.retain(|_, patch| !patch.empty());
        self.record(before);
    }

    fn input(&mut self) {
        let (Some((_, id)), Some(field)) = (self.target(), self.property) else {
            return;
        };
        let id = id.to_owned();
        let value = self.value.text.trim();
        if !value.is_empty() && !field.valid(value) {
            self.message = Some("Enter a valid value to preview it.");
            return;
        }
        self.message = None;
        if !matches!(self.mode, Mode::Input(_)) {
            self.mode = Mode::Input(self.draft.clone());
        }
        let patch = self.draft.entry(id).or_default();
        if value.is_empty() {
            patch.values.remove(&field);
        } else {
            patch.values.insert(field, value.into());
        }
        self.draft.retain(|_, patch| !patch.empty());
    }

    fn finish_input(&mut self) {
        if matches!(self.mode, Mode::Input(_)) {
            let Mode::Input(before) = std::mem::replace(&mut self.mode, Mode::Edit) else {
                unreachable!()
            };
            self.record(before);
        }
    }

    fn choice(&mut self, value: &str) {
        self.value.replace_text(value.to_owned());
        self.input();
        self.finish_input();
    }

    fn placement(&mut self) {
        let Some((target, id)) = self.target() else { return };
        let Some(node) = self.node() else { return };
        if !target.can_float {
            return;
        }
        let free = self.patch(target, id).free != Some(true);
        let id = id.to_owned();
        let [x, y] = node.parent_position;
        let [width, height] = node.local_size;
        self.edit(|draft| {
            let patch = draft.entry(id).or_default();
            patch.free = Some(free);
            if free {
                patch.set_num(Field::X, x);
                patch.set_num(Field::Y, y);
                if patch.get(Field::Width).is_none() {
                    patch.set_num(Field::Width, width.max(1.0));
                }
                if patch.get(Field::Height).is_none() {
                    patch.set_num(Field::Height, height.max(1.0));
                }
            }
        });
        self.property = None;
    }

    fn reset(&mut self, scope: Reset) {
        let id = self.target().map(|(_, id)| id.to_owned());
        let property = self.property;
        self.edit(|draft| match scope {
            Reset::Variant => draft.clear(),
            Reset::Element => {
                if let Some(id) = id {
                    draft.remove(&id);
                }
            }
            Reset::Property => {
                if let (Some(id), Some(field)) = (id, property)
                    && let Some(patch) = draft.get_mut(&id)
                {
                    patch.values.remove(&field);
                }
            }
        });
        if let Some(field) = property {
            self.select_field(field);
        }
    }

    fn history(&mut self, undo: bool) {
        self.finish_input();
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.draft, next));
            model::save_draft(self);
            if let Some(field) = self.property {
                self.select_field(field);
            }
        }
    }

    fn nudge(&mut self, dx: f32, dy: f32) -> bool {
        let Some((target, id)) = self.target() else {
            return false;
        };
        let current = self.patch(target, id);
        let id = id.to_owned();
        if current.free != Some(true) {
            return false;
        }
        self.edit(|draft| {
            let patch = draft.entry(id).or_default();
            patch.set_num(
                Field::X,
                (current.value(Field::X).unwrap_or_default() + dx).clamp(-4096.0, 4096.0),
            );
            patch.set_num(
                Field::Y,
                (current.value(Field::Y).unwrap_or_default() + dy).clamp(-4096.0, 4096.0),
            );
        });
        true
    }

    fn cancel(&mut self) -> bool {
        if matches!(self.mode, Mode::Interact | Mode::Edit) {
            return false;
        }
        match std::mem::replace(&mut self.mode, Mode::Edit) {
            Mode::Input(before) | Mode::Drag(DragEdit { before, .. }) => self.draft = before,
            _ => {}
        }
        if let Some(field) = self.property {
            self.select_field(field);
        }
        true
    }

    fn begin_review(&mut self) {
        self.finish_input();
        let draft = self
            .draft
            .iter()
            .filter(|(id, _)| self.can_apply(id))
            .map(|(id, patch)| (id.clone(), patch.clone()))
            .collect();
        self.mode = Mode::Review {
            profile: Profile::load(),
            draft,
        };
        self.message = None;
    }

    fn apply(&mut self) {
        let Mode::Review { profile, draft } = std::mem::replace(&mut self.mode, Mode::Edit) else {
            return;
        };
        if draft.keys().any(|id| !self.can_apply(id)) {
            self.message = Some("A target is no longer present. Reopen it and review the draft again.");
            return;
        }
        if !crate::app::attended() {
            self.message = Some("Apply is available in the desktop window.");
            return;
        }
        match Profile::apply(&profile, &draft) {
            Ok(profile) => {
                self.profile = profile;
                self.revision = Some(model::revision());
                self.message = Some("Applied to your Qcode windows.");
            }
            Err(error) => self.message = Some(error.message()),
        }
    }

    fn update_profile(&mut self, f: fn() -> Result<Profile, model::SaveError>) {
        match f() {
            Ok(profile) => {
                self.profile = profile;
                self.revision = Some(model::revision());
                self.message = None;
            }
            Err(error) => self.message = Some(error.message()),
        }
    }

    fn review_rows(&self) -> Vec<String> {
        let Mode::Review { profile, draft } = &self.mode else {
            return Vec::new();
        };
        draft
            .iter()
            .filter_map(|(id, patch)| {
                let target = model::target(id)?;
                if !target.live {
                    return None;
                }
                let source = profile.active.get(id);
                let mut changes: Vec<_> = patch
                    .values
                    .iter()
                    .map(|(&field, value)| match source.and_then(|patch| patch.get(field)) {
                        Some(old) if old != value => format!("{}: {old} → {value}", field.label()),
                        _ => format!("{}: {value}", field.label()),
                    })
                    .collect();
                if let Some(free) = patch.free {
                    changes.push(if free { "Free placement" } else { "Parent layout" }.into());
                }
                Some(format!("{}\n{}", target.label, changes.join(" · ")))
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Reset {
    Property,
    Element,
    Variant,
}

fn drag(s: &mut App, drag: &Drag, tx: &mut Tx) {
    let editor = state_mut(s);
    match drag.phase {
        Phase::Down => {
            let point = drag.window_point();
            let Some(kind) = editor.handle_at(point) else {
                inspect(tx, Some(point));
                return;
            };
            let Some((target, id)) = editor.target() else { return };
            let Some(node) = editor.node() else { return };
            let patch = editor.patch(target, id);
            let id = id.to_owned();
            let (start, scale) = match kind {
                Handle::Move if patch.free == Some(true) => (
                    [
                        patch.value(Field::X).unwrap_or_default(),
                        patch.value(Field::Y).unwrap_or_default(),
                    ],
                    node.parent_scale,
                ),
                Handle::Move => return,
                Handle::Resize => (node.local_size, node.scale),
            };
            editor.finish_input();
            editor.mode = Mode::Drag(DragEdit {
                id,
                kind,
                start,
                scale,
                before: editor.draft.clone(),
            });
        }
        Phase::Move => {
            let Mode::Drag(edit) = &editor.mode else { return };
            tx.instant();
            let patch = editor.draft.entry(edit.id.clone()).or_default();
            let [x, y] = [
                edit.start[0] + drag.dx / edit.scale,
                edit.start[1] + drag.dy / edit.scale,
            ];
            match edit.kind {
                Handle::Move => {
                    patch.set_num(Field::X, x.clamp(-4096.0, 4096.0));
                    patch.set_num(Field::Y, y.clamp(-4096.0, 4096.0));
                }
                Handle::Resize => {
                    patch.set_num(Field::Width, x.clamp(1.0, 4096.0));
                    patch.set_num(Field::Height, y.clamp(1.0, 4096.0));
                }
            }
        }
        Phase::Up if drag.cancelled() => {
            editor.cancel();
        }
        Phase::Up => {
            if matches!(editor.mode, Mode::Drag(_))
                && let Mode::Drag(edit) = std::mem::replace(&mut editor.mode, Mode::Edit)
            {
                editor.record(edit.before);
                if let Some(field) = editor.property {
                    editor.select_field(field);
                }
            }
        }
    }
}

fn inspect(tx: &mut Tx, pick: Option<[f32; 2]>) {
    if let Some([x, y]) = pick {
        tx.elements_at::<App>(x, y, |s, hits, tx| {
            let editor = state(s);
            let mut candidates = hits
                .iter()
                .filter_map(|hit| editor.nodes.iter().find(|node| node.path == hit.path()));
            let path = if editor.elements == Elements::Editable {
                candidates.find(|node| node.target.is_some())
            } else {
                candidates.next()
            }
            .map(|node| node.path.clone());
            if let Some(path) = path {
                state_mut(s).select(path);
                tx.focus("playground-canvas-input", false);
                tx.instant();
            } else {
                tx.live_only();
            }
        });
    }
    tx.read_elements::<App>(|s, elements, tx| {
        let Some(root) = elements
            .iter()
            .position(|element| element.key.as_deref() == Some(CANVAS))
        else {
            return;
        };
        let editor = state_mut(s);
        let nodes = snapshot(elements, root);
        let canvas = &elements[root];
        if editor.nodes != nodes || editor.canvas != canvas.rect || editor.canvas_scale != canvas.scale {
            editor.canvas = canvas.rect;
            editor.canvas_scale = canvas.scale;
            editor.nodes = nodes;
            tx.instant();
        } else {
            tx.live_only();
        }
    });
}

fn snapshot(elements: &[ElementInfo], root: usize) -> Vec<Node> {
    let mut depth = vec![None; elements.len()];
    depth[root] = Some(0);
    elements
        .iter()
        .enumerate()
        .filter_map(|(i, info)| {
            let parent_index = info.parent?;
            let level = depth.get(parent_index).copied().flatten()?;
            depth[i] = Some(level + 1);
            if info.virtual_extent || info.exiting {
                return None;
            }
            let parent = &elements[parent_index];
            let name = info
                .label
                .as_deref()
                .or(info.text.as_deref())
                .filter(|label| !label.is_empty())
                .or(info.key.as_deref())
                .unwrap_or(info.role);
            let scale = info.scale.max(0.1);
            let parent_scale = parent.scale.max(0.1);
            Some(Node {
                path: info.path.clone(),
                name: name
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(72)
                    .collect(),
                parent: (parent_index != root).then(|| parent.path.clone()),
                depth: level,
                visible: info.visible,
                parent_position: [
                    (info.rect[0] - parent.rect[0] + info.scrolled[0] - parent.scrolled[0]) / parent_scale,
                    (info.rect[1] - parent.rect[1] + info.scrolled[1] - parent.scrolled[1]) / parent_scale,
                ],
                local_size: [info.rect[2] / scale, info.rect[3] / scale],
                scale,
                parent_scale,
                target: info
                    .test_id
                    .as_deref()
                    .and_then(|id| id.strip_prefix(model::TAG))
                    .map(str::to_owned),
            })
        })
        .collect()
}
