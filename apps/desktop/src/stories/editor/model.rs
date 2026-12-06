use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use rune::{Color, El, Icon, Tx, el, icon};
use serde::{Deserialize, Serialize};

use super::{State, state};
use crate::App;

#[cfg(not(target_arch = "wasm32"))]
const PROFILE_FILE: &str = "playground-profile-v1.json";
const DRAFT_PREFIX: &str = "playground.draft.v1/";
pub(super) const TAG: &str = "playground-target/";
static REVISION: AtomicU64 = AtomicU64::new(0);

pub(crate) const STAGE: Target = Target::surface("story.stage", "Story content", false);
pub(crate) const COMPOSER: Target = Target::surface("composer", "Composer", true);
pub(crate) const TIMELINE: Target = Target::surface("timeline", "Timeline", true);
pub(crate) const TIMELINE_ROW: Target = Target {
    id: "timeline.row",
    label: "Timeline row",
    kind: Kind::Surface,
    live: false,
    can_float: false,
};
pub(crate) const POPUP: Target = Target {
    id: "popup",
    label: "Popup",
    kind: Kind::Surface,
    live: true,
    can_float: false,
};
pub(crate) const SIDEBAR: Target = Target::surface("sidebar", "Sidebar", true);
pub(crate) const TITLE: Target = Target {
    id: "session.title",
    label: "Session title",
    kind: Kind::Text,
    live: true,
    can_float: true,
};
pub(crate) const HOME: Target = Target {
    id: "navigation.home",
    label: "Home icon",
    kind: Kind::Icon,
    live: true,
    can_float: true,
};
pub(crate) const SEARCH: Target = Target {
    id: "navigation.search",
    label: "Search icon",
    kind: Kind::Icon,
    live: true,
    can_float: true,
};

pub(crate) const COMPOSER_AURA: Target = Target {
    id: "composer.aura",
    label: "Prompt aura",
    kind: Kind::Surface,
    live: true,
    can_float: false,
};

const PARTS: &[Target] = &[
    COMPOSER_AURA,
    Target::surface("shell.titlebar", "Titlebar", true),
    Target::surface("shell.tab_strip", "Tab strip", true),
    Target::surface("shell.navigation", "Titlebar navigation", true),
    Target::surface("home.page", "Home page", true),
    Target::surface("home.grid", "Home grid", true),
    Target::surface("home.projects", "Home projects", true),
    Target::surface("home.sessions", "Home sessions", true),
    Target::surface("home.search", "Home search", true),
    Target::surface("home.header", "Home sessions header", true),
    Target::surface("home.list", "Home sessions list", true),
    Target::surface("home.session_row", "Home session row", true),
    Target::surface("home.new_session", "Home new session button", true),
    Target::surface("session.page", "Session page", true),
    Target::surface("session.header", "Session header", true),
    Target::surface("session.composer_dock", "Session composer dock", true),
    Target::surface("composer.editor", "Prompt editor", true),
    Target { id: "composer.prompt", label: "Prompt text", kind: Kind::Text, live: true, can_float: true },
    Target::surface("composer.toolbar", "Composer toolbar", true),
    Target::surface("composer.submit", "Send button", true),
    Target::surface("composer.add", "Add attachment button", true),
    Target::surface("composer.agent", "Agent selector", true),
    Target::surface("composer.model", "Model selector", true),
    Target::surface("composer.effort", "Effort selector", true),
    Target::surface("composer.speed", "Speed selector", true),
    Target::surface("composer.microphone", "Dictation button", true),
    Target::surface("sidebar.contents", "Sidebar contents", true),
    Target::surface("sidebar.actions", "Sidebar actions", true),
    Target::surface("sidebar.list", "Sidebar list", true),
    Target::surface("sidebar.home", "Sidebar home button", true),
    Target::surface("sidebar.search", "Sidebar search button", true),
    Target::surface("sidebar.new", "New session button", true),
    Target::surface("sidebar.settings", "Sidebar settings button", true),
    Target::surface("sidebar.automations", "Sidebar automations button", true),
    Target::surface("sidebar.project_header", "Project tree header", true),
    Target::surface("sidebar.project_list", "Project tree list", true),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Surface,
    Text,
    Icon,
}

#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) kind: Kind,
    pub(super) live: bool,
    pub(super) can_float: bool,
}

impl Target {
    const fn surface(id: &'static str, label: &'static str, live: bool) -> Self {
        Self {
            id,
            label,
            kind: Kind::Surface,
            live,
            can_float: true,
        }
    }
}

pub(super) fn target(id: &str) -> Option<Target> {
    if id.starts_with("home.session_row/") {
        return PARTS.iter().copied().find(|target| target.id == "home.session_row");
    }
    if id.starts_with("timeline.row/") {
        return Some(TIMELINE_ROW);
    }
    [STAGE, COMPOSER, TIMELINE, SIDEBAR, TITLE, HOME, SEARCH, POPUP]
        .into_iter()
        .chain(PARTS.iter().copied())
        .find(|target| target.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Field {
    Width,
    Height,
    X,
    Y,
    MarginLeft,
    MarginTop,
    Alignment,
    Fill,
    Border,
    Ink,
    Family,
    Size,
    Weight,
    LineHeight,
    Glyph,
    Effect,
    EffectColor,
    EffectIntensity,
    EffectRadius,
}

impl Field {
    pub(super) const ALL: [Self; 19] = [
        Self::Width,
        Self::Height,
        Self::X,
        Self::Y,
        Self::MarginLeft,
        Self::MarginTop,
        Self::Alignment,
        Self::Fill,
        Self::Border,
        Self::Ink,
        Self::Family,
        Self::Size,
        Self::Weight,
        Self::LineHeight,
        Self::Glyph,
        Self::Effect,
        Self::EffectColor,
        Self::EffectIntensity,
        Self::EffectRadius,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Width => "Width",
            Self::Height => "Height",
            Self::X => "X",
            Self::Y => "Y",
            Self::MarginLeft => "Left margin",
            Self::MarginTop => "Top margin",
            Self::Alignment => "Alignment",
            Self::Fill => "Fill",
            Self::Border => "Border",
            Self::Ink => "Foreground",
            Self::Family => "Font family",
            Self::Size => "Font size",
            Self::Weight => "Font weight",
            Self::LineHeight => "Line height",
            Self::Glyph => "Icon",
            Self::Effect => "Effect",
            Self::EffectColor => "Effect color",
            Self::EffectIntensity => "Effect intensity",
            Self::EffectRadius => "Effect radius",
        }
    }

    pub(super) fn allows(self, target: Target, free: bool) -> bool {
        match self {
            Self::X | Self::Y => free,
            Self::MarginLeft | Self::MarginTop | Self::Alignment => !free,
            Self::Ink => matches!(target.kind, Kind::Text | Kind::Icon),
            Self::Family | Self::Size | Self::Weight | Self::LineHeight => target.kind == Kind::Text,
            Self::Glyph => target.kind == Kind::Icon,
            Self::Effect | Self::EffectColor | Self::EffectIntensity | Self::EffectRadius => target.id == COMPOSER.id,
            _ => true,
        }
    }

    pub(super) fn valid(self, value: &str) -> bool {
        match self {
            Self::Fill | Self::Border | Self::Ink => color(value).is_some(),
            Self::EffectColor => hex_bits(value).is_some(),
            Self::Effect => AURA_STYLES.contains(&value),
            Self::EffectIntensity => number(value, 0.0, 3.0).is_some(),
            Self::EffectRadius => number(value, 1.0, 64.0).is_some(),
            Self::Family => family(value).is_some(),
            Self::Alignment => alignments().contains(&value),
            Self::Glyph => glyph(value).is_some(),
            Self::X | Self::Y | Self::MarginLeft | Self::MarginTop => number(value, -4096.0, 4096.0).is_some(),
            Self::Weight => number(value, 100.0, 900.0).is_some(),
            Self::Size | Self::LineHeight => number(value, 1.0, 256.0).is_some(),
            Self::Width | Self::Height => number(value, 1.0, 4096.0).is_some(),
        }
    }

    pub(super) fn is_effect(self) -> bool {
        matches!(self, Self::Effect | Self::EffectColor | Self::EffectIntensity | Self::EffectRadius)
    }

    pub(super) fn is_color(self) -> bool {
        matches!(self, Self::Fill | Self::Border | Self::Ink | Self::EffectColor)
    }
}

fn number(value: &str, min: f32, max: f32) -> Option<f32> {
    value.parse::<f32>().ok().filter(|value| (min..=max).contains(value))
}

pub(super) const AURA_STYLES: [&str; 6] = ["Off", "Aura", "Glow", "Neon", "Pulse", "Electric"];

fn hex_bits(value: &str) -> Option<u32> {
    u32::from_str_radix(value.strip_prefix('#')?.get(..6)?, 16).ok()
}

pub(super) fn color(value: &str) -> Option<Color> {
    rune::color::hex(value)
}

pub(super) fn glyphs() -> impl Iterator<Item = (&'static str, &'static Icon)> {
    rune_theme_opencode::icons::ALL.iter().map(|&icon| (icon.name, icon))
}

fn glyph(name: &str) -> Option<&'static Icon> {
    glyphs().find(|(label, _)| *label == name).map(|(_, glyph)| glyph)
}

pub(super) fn fonts() -> impl Iterator<Item = &'static str> {
    ["UI", "Code"]
        .into_iter()
        .chain(crate::appearance::UI_FONTS.iter().map(|font| font.name))
        .chain(["SF Mono"])
}

fn family(name: &str) -> Option<rune::tok::Family> {
    use rune::tok::Family;
    match name {
        "UI" => Some(Family::Sans),
        "Code" => Some(Family::Mono),
        "SF Mono" => Some(Family::SystemMono),
        _ => crate::appearance::UI_FONTS
            .iter()
            .find(|font| font.name == name)
            .map(|font| Family::Named(font.family)),
    }
}

pub(super) fn alignments() -> [&'static str; 4] {
    ["Start", "Center", "End", "Stretch"]
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Patch {
    pub(super) values: BTreeMap<Field, String>,
    pub(super) free: Option<bool>,
}

impl Patch {
    pub(super) fn empty(&self) -> bool {
        self.values.is_empty() && self.free.is_none()
    }
    pub(super) fn get(&self, field: Field) -> Option<&str> {
        self.values.get(&field).map(String::as_str)
    }
    pub(super) fn value(&self, field: Field) -> Option<f32> {
        self.get(field).filter(|value| field.valid(value))?.parse().ok()
    }
    pub(super) fn set_num(&mut self, field: Field, value: f32) {
        self.values.insert(field, format!("{value:.1}"));
    }
    fn overlay(&mut self, patch: &Self) {
        self.free = patch.free.or(self.free);
        self.values
            .extend(patch.values.iter().map(|(&field, value)| (field, value.clone())));
    }
}

pub(super) type Patches = BTreeMap<String, Patch>;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Profile {
    pub(super) active: Patches,
    pub(super) previous: Patches,
    pub(super) disabled: bool,
}

#[derive(Clone, Copy)]
pub(super) enum SaveError {
    Changed,
    Unavailable,
}

impl SaveError {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Changed => "The active profile changed. Review the draft again.",
            Self::Unavailable => "Could not save the Qcode profile. Try again.",
        }
    }
}

impl Profile {
    pub(super) fn load() -> Self {
        if !crate::app::attended() {
            return Self::default();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(dir) = crate::dirs::data() {
                return Self::read(&dir.join(PROFILE_FILE)).unwrap_or_default();
            }
        }
        Self::default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read(path: &std::path::Path) -> std::io::Result<Self> {
        use std::io::ErrorKind;

        match std::fs::File::open(path) {
            Ok(file) => Ok(serde_json::from_reader(file)?),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn update(expected: Option<&Self>, f: impl FnOnce(&mut Self)) -> Result<Self, SaveError> {
        use std::fs::{self, File, OpenOptions};
        use std::io::Write;

        let dir = crate::dirs::data().ok_or(SaveError::Unavailable)?;
        fs::create_dir_all(&dir).map_err(|_| SaveError::Unavailable)?;
        let path = dir.join(PROFILE_FILE);
        // Serialize read, compare, and replace across Qcode processes using the same profile.
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("playground-profile.lock"))
            .map_err(|_| SaveError::Unavailable)?;
        lock.try_lock().map_err(|_| SaveError::Unavailable)?;
        let mut profile = Self::read(&path).map_err(|_| SaveError::Unavailable)?;
        if expected.is_some_and(|expected| *expected != profile) {
            return Err(SaveError::Changed);
        }
        f(&mut profile);
        let encoded = serde_json::to_vec(&profile).map_err(|_| SaveError::Unavailable)?;
        let pending = dir.join("playground-profile-v1.pending");
        let mut file = File::create(&pending).map_err(|_| SaveError::Unavailable)?;
        file.write_all(&encoded)
            .and_then(|_| file.sync_all())
            .map_err(|_| SaveError::Unavailable)?;
        drop(file);
        fs::rename(pending, path).map_err(|_| SaveError::Unavailable)?;
        REVISION.fetch_add(1, Ordering::Relaxed);
        crate::windows::wake_all_windows();
        Ok(profile)
    }

    #[cfg(target_arch = "wasm32")]
    fn update(_: Option<&Self>, _: impl FnOnce(&mut Self)) -> Result<Self, SaveError> {
        Err(SaveError::Unavailable)
    }

    pub(super) fn apply(expected: &Self, draft: &Patches) -> Result<Self, SaveError> {
        Self::update(Some(expected), |profile| {
            let mut next = profile.active.clone();
            for (id, patch) in draft {
                next.entry(id.clone()).or_default().overlay(patch);
            }
            if next != profile.active {
                profile.previous = std::mem::replace(&mut profile.active, next);
            }
            profile.disabled = false;
        })
    }

    pub(super) fn toggle() -> Result<Self, SaveError> {
        Self::update(None, |profile| profile.disabled = !profile.disabled)
    }

    pub(super) fn restore() -> Result<Self, SaveError> {
        Self::update(None, |profile| {
            std::mem::swap(&mut profile.active, &mut profile.previous)
        })
    }
}

fn skip_profile() -> bool {
    static SKIP: OnceLock<bool> = OnceLock::new();
    *SKIP.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::env::args_os().any(|arg| arg == "--no-playground-overrides")
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    })
}

pub(super) fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

pub(super) fn load_draft(story: &str, variant: &str) -> Patches {
    if !crate::app::attended() {
        return Patches::new();
    }
    crate::storage::json(crate::storage::DEV, &format!("{DRAFT_PREFIX}{story}/{variant}"))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

pub(super) fn save_draft(editor: &State) {
    let Some((story, variant)) = editor.story else { return };
    if !crate::app::attended() {
        return;
    }
    if let Ok(value) = serde_json::to_value(&editor.draft) {
        crate::storage::set_json(crate::storage::DEV, &format!("{DRAFT_PREFIX}{story}/{variant}"), &value);
    }
}

pub(super) fn effective(editor: &State, target: Target, id: &str, profile: &Profile) -> Patch {
    let mut merged = if target.live && !profile.disabled && !skip_profile() {
        profile.active.get(id).cloned().unwrap_or_default()
    } else {
        Patch::default()
    };
    if let Some(patch) = editor.draft.get(id) {
        merged.overlay(patch);
    }
    merged
}

pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let revision = revision();
    if state(s).revision == Some(revision) {
        return false;
    }
    let editor = super::state_mut(s);
    editor.revision = Some(revision);
    editor.profile = Profile::load();
    tx.instant();
    true
}

fn decorate(s: &App, target: Target, id: &str, mut node: El, patch: &Patch) -> El {
    if let Some(width) = patch.value(Field::Width) {
        node = node.w(width).min_w(width).max_w(width);
    }
    if let Some(height) = patch.value(Field::Height) {
        node = node.h(height).min_h(height).max_h(height);
    }
    if target.can_float && patch.free == Some(true) {
        node = node
            .absolute(
                patch.value(Field::X).unwrap_or_default(),
                patch.value(Field::Y).unwrap_or_default(),
            )
            .unmirrored();
    } else {
        if let Some(left) = patch.value(Field::MarginLeft) {
            node = node.ml(left);
        }
        if let Some(top) = patch.value(Field::MarginTop) {
            node = node.mt(top);
        }
        node = match patch.get(Field::Alignment) {
            Some("Start") => node.self_start(),
            Some("Center") => node.self_center(),
            Some("End") => node.self_end(),
            Some("Stretch") => node.self_stretch(),
            _ => node,
        };
    }
    if let Some(value) = patch.get(Field::Fill).and_then(color) {
        node = node.fill(value);
    }
    if let Some(value) = patch.get(Field::Border).and_then(color) {
        node = node.border(1.0, value);
    }
    if let Some(value) = patch.get(Field::Ink).and_then(color) {
        node = node.color(value);
    }
    if state(s).story.is_some() && super::visible() {
        node = node.test_id(format!("{TAG}{id}"));
    }
    node
}

pub(crate) fn surface(s: &App, target: Target, node: El) -> El {
    surface_id(s, target, target.id, node)
}

fn surface_id(s: &App, target: Target, id: &str, node: El) -> El {
    let editor = state(s);
    decorate(s, target, id, node, &effective(editor, target, id, &editor.profile))
}

pub(crate) fn home_session_row(s: &App, key: &str, node: El) -> El {
    let target = target("home.session_row").expect("home session row target");
    surface_id(s, target, &format!("{}/{key}", target.id), node)
}

pub(crate) fn timeline_row(s: &App, key: &str, node: El) -> El {
    if state(s).story.is_none() || !super::visible() {
        return node;
    }
    surface_id(s, TIMELINE_ROW, &format!("{}/{key}", TIMELINE_ROW.id), node)
}

pub(crate) fn typography(
    s: &App,
    target: Target,
    mut style: rune::TextStyle,
    ink: Color,
) -> (rune::TextStyle, Color) {
    let editor = state(s);
    let patch = effective(editor, target, target.id, &editor.profile);
    if let Some(size) = patch.value(Field::Size) {
        style.size = size;
    }
    if let Some(weight) = patch.value(Field::Weight) {
        style.weight = weight;
    }
    if let Some(height) = patch.value(Field::LineHeight) {
        style.line_height = height;
    }
    if let Some(family) = patch.get(Field::Family).and_then(family) {
        style.family = family;
    }
    (style, patch.get(Field::Ink).and_then(color).unwrap_or(ink))
}

pub(crate) fn symbol(s: &App, target: Target, original: &'static Icon, size: f32, tint: Color) -> El {
    let editor = state(s);
    let patch = effective(editor, target, target.id, &editor.profile);
    let glyph = patch.get(Field::Glyph).and_then(glyph).unwrap_or(original);
    decorate(s, target, target.id, icon(glyph, size).color(tint), &patch)
}

/// Apply an override to a named Qcode component.
pub(crate) fn part(s: &App, id: &str, node: El) -> El {
    match target(id) {
        Some(target) => surface(s, target, node),
        None => node,
    }
}

pub(crate) fn prompt_style(s: &App, font: rune::TextStyle, color: Color) -> (rune::TextStyle, Color) {
    typography(s, target("composer.prompt").expect("prompt target"), font, color)
}

/// How far the aura reaches past the prompt box's edge, in points.
const AURA_BLEED: f32 = 40.0;

/// The prompt's aura slot: shown while the prompt is selected or the playground is editing.
pub(crate) fn prompt_aura(s: &App, focused: bool) -> Option<El> {
    let editor = state(s);
    if !focused && !editor.editing() {
        return None;
    }
    let mut patch = effective(editor, COMPOSER, COMPOSER.id, &editor.profile);
    patch.values.retain(|field, _| field.is_effect());
    let style = patch
        .get(Field::Effect)
        .and_then(|name| AURA_STYLES.iter().position(|&style| style == name))
        .unwrap_or(1);
    if style == 0 {
        return None;
    }
    let color = patch.get(Field::EffectColor).and_then(hex_bits).unwrap_or(0x7c5cff);
    let intensity = patch.value(Field::EffectIntensity).unwrap_or(1.0);
    let radius = patch.value(Field::EffectRadius).unwrap_or(14.0);
    let node = el()
        .key("composer-aura")
        .inert()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(session_view::composer::RADIUS)
        .effect_bleed(AURA_BLEED)
        .effect(crate::shell::chrome::aura::MARK)
        .effect_data([style as f32, color as f32, intensity, radius]);
    Some(decorate(s, COMPOSER_AURA, COMPOSER_AURA.id, node, &patch))
}
