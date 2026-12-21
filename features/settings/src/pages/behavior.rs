//! Server preference shared with packages/app/src/settings/models/agent-behavior.tsx.
use std::collections::HashMap;

use opencode_i18n::t;
use opencode_kit::client::Server;
use opencode_kit::servers::ServerKey;
use opencode_ui::focus::FocusExt;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rune::{El, Tx, text};
use serde_json::json;

use crate::host::SettingsHost;
use crate::jobs::{SettingsJob, SettingsRequest};

#[derive(Default)]
pub struct State(HashMap<ServerKey, Phase>);

#[derive(Default)]
enum Phase {
    #[default]
    Unloaded,
    Loading,
    Ready(String),
    Saving,
    Failed,
}

enum Event {
    Load,
    Pick(String),
    Settled(Result<String, String>),
}

enum Effect {
    Read,
    Save(String),
    Report(String),
}

fn step(phase: &mut Phase, event: Event) -> Option<Effect> {
    let (next, effect) = match (&*phase, event) {
        (Phase::Unloaded | Phase::Ready(_) | Phase::Failed, Event::Load) => (Phase::Loading, Some(Effect::Read)),
        (Phase::Ready(current), Event::Pick(value)) if *current != value => (Phase::Saving, Some(Effect::Save(value))),
        (Phase::Loading | Phase::Saving, Event::Settled(Ok(value))) => (Phase::Ready(value), None),
        (Phase::Loading, Event::Settled(Err(_))) => (Phase::Failed, None),
        (Phase::Saving, Event::Settled(Err(message))) => (Phase::Failed, Some(Effect::Report(message))),
        _ => return None,
    };
    *phase = next;
    effect
}

fn dispatch(host: &mut dyn SettingsHost, key: ServerKey, event: Event) {
    let phase = host.settings_pages_mut().behavior.0.entry(key.clone()).or_default();
    let change = match step(phase, event) {
        Some(Effect::Read) => None,
        Some(Effect::Save(value)) => Some(value),
        Some(Effect::Report(message)) => {
            return host.toast_fail(t!("rune.settings.behavior.title").into(), message);
        }
        None => return,
    };
    if !host.is_live() {
        // Fixture windows have no server jobs. Keep the picker interactive in the Models scene.
        return settle(host, key, Ok(change.unwrap_or_else(|| "qcode".into())));
    }
    host.spawn_job(SettingsJob::ForServer {
        server: key.clone(),
        request: SettingsRequest::AgentBehavior { key, change },
    });
}

pub fn on_config_updated(host: &mut dyn SettingsHost, server: &ServerKey) {
    if host.settings_open() && host.settings_pages().page == super::Page::Models && host.settings_pages().server.key == *server {
        load(host);
    }
}

pub(crate) fn load(host: &mut dyn SettingsHost) {
    let key = host.settings_pages().server.key.clone();
    dispatch(host, key, Event::Load);
}

fn pick(host: &mut dyn SettingsHost, id: &str, _tx: &mut Tx) {
    let key = host.settings_pages().server.key.clone();
    dispatch(host, key, Event::Pick(id.to_owned()));
}

pub(crate) fn settle(host: &mut dyn SettingsHost, key: ServerKey, result: Result<String, String>) {
    dispatch(host, key, Event::Settled(result));
}

pub(crate) fn sync(server: &Server, change: Option<&str>) -> Result<String, String> {
    if let Some(value) = change {
        server
            .write("PATCH", "/api/experimental/config", Some(json!({ "agent_behavior": value })))
            .map_err(|e| e.to_string())?;
    }
    // Older servers may accept a patch while ignoring the new field.
    let config = server.get("/api/config").map_err(|e| e.to_string())?;
    let entries = config.as_array().ok_or_else(|| t!("rune.settings.behavior.error").to_owned())?;
    let value = entries.iter().rev().find_map(|e| e["info"]["agent_behavior"].as_str()).unwrap_or("qcode");
    if change.is_some_and(|requested| requested != value) || !matches!(value, "qcode" | "claude" | "codex" | "gemini") {
        return Err(t!("rune.settings.behavior.error").to_owned());
    }
    Ok(value.to_owned())
}

pub(super) fn section<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal) -> El {
    let pages = s.settings_pages();
    let title = t!("rune.settings.behavior.title");
    let phase = pages.behavior.0.get(&pages.server.key).unwrap_or(&Phase::Unloaded);
    let description = if matches!(phase, Phase::Failed) {
        t!("rune.settings.behavior.error")
    } else {
        t!("rune.settings.behavior.description")
    };
    let control = match phase {
        Phase::Ready(value) => super::select(
            s,
            p,
            "settings-agent-behavior-select",
            title,
            vec![
                ("qcode".into(), t!("rune.settings.behavior.qcode").into()),
                ("claude".into(), t!("rune.settings.behavior.claude").into()),
                ("codex".into(), t!("rune.settings.behavior.codex").into()),
                ("gemini".into(), t!("rune.settings.behavior.gemini").into()),
            ],
            value,
            pick,
        ),
        Phase::Failed => text(t!("common.retry"))
            .font(super::NAME)
            .color(p.text)
            .role("button")
            .key("settings-behavior-retry")
            .focus_default(p)
            .on_press(|s: &mut H| load(s)),
        Phase::Saving => text(t!("rune.settings.behavior.saving")).font(super::BODY).color(p.muted),
        _ => text(t!("common.loading")).font(super::BODY).color(p.muted),
    };
    let row = crate::setting(p, "settings-agent-behavior", title, description, control);
    crate::list(p, "settings-behavior-list", vec![row])
}
