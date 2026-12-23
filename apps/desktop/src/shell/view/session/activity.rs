use std::collections::HashSet;

use crate::pickers::PickerHost as _;
use opencode_i18n::t;
use opencode_kit::model::{Message, ModelRef, NoticeKind, Part, ToolStatus, user_files};
use rune::{El, Icon, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

use super::{App, Pal, UI, UI_MED, UI_SMALL};

const WIDTH: f32 = 224.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SourceKind {
    Shell,
    Tool,
    File,
    Website,
}

#[derive(PartialEq, Eq, Hash)]
struct Source {
    kind: SourceKind,
    label: String,
    detail: String,
}

impl Source {
    fn new(kind: SourceKind, label: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { kind, label: label.into(), detail: detail.into() }
    }
}

pub(super) fn sidebar(s: &App, p: &Pal, id: &str) -> El {
    let mut sources = Vec::new();
    let mut models = Vec::new();
    let mut seen_models = HashSet::new();
    let mut model = |value: &ModelRef| {
        if !value.id.is_empty() && seen_models.insert((value.key(), value.variant.clone())) {
            models.push(value.clone());
        }
    };
    if let Some(info) = s.session(id) {
        if info.parent.is_some() {
            if let Some(value) = info.model.as_deref() { model(value); }
        } else {
            model(&s.selection().model);
        }
    }
    if let Some(transcript) = s.transcripts.get(id) {
        for message in transcript.messages.iter().rev() {
            let assistant = match message {
                Message::Assistant(a) => a,
                Message::Note { step, .. } => step,
                Message::User { id, .. } => {
                    for file in user_files(id).iter() {
                        sources.push(Source::new(SourceKind::File, &file.name, ""));
                    }
                    continue;
                }
                Message::Notice(notice) => {
                    match &notice.kind {
                        NoticeKind::Model { model: value, .. } => model(value),
                        NoticeKind::Instructions { sources: files } => {
                            for file in files {
                                sources.push(Source::new(SourceKind::File, file, ""));
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                _ => continue,
            };
            if let Some(value) = &assistant.model {
                model(value);
            }
            for part in assistant.parts.iter().rev() {
                let Part::Tool(tool) = part else { continue };
                let status = &tool.status;
                let name = tool.name.as_str();
                if *status == ToolStatus::Pending { continue; }
                sources.push(tool_source(name, &tool.payload.input()));
                if name == "execute" {
                    if let Some(calls) = session_view::turns::codemode::flatten_execute_parts(&tool.id, status, &tool.payload, tool.files(), false, false) {
                        for call in calls { sources.push(tool_source(&call.name, &call.payload.input())); }
                    }
                }
                if name == "websearch" && *status == ToolStatus::Completed {
                    if let Some(output) = tool.payload.output(status) {
                        for url in session_view::sources_chip::results(&output) {
                            if url.starts_with("https://") || url.starts_with("http://") { sources.push(Source::new(SourceKind::Website, url, url)); }
                        }
                    }
                }
                for file in tool.files() { sources.push(Source::new(SourceKind::File, &file.name, "")); }
            }
            for file in assistant.changed() {
                sources.push(Source::new(SourceKind::File, file, ""));
            }
        }
    }
    let mut seen = HashSet::new();
    sources.retain(|source| seen.insert((source.kind, source.label.clone(), source.detail.clone())));
    let children: Vec<_> = s.sessions.iter().filter(|child| {
        child.id != id && child.parent.is_some() && (child.parent.as_deref() == Some(id) || s.root_of(&child.id) == id)
    }).collect();

    for child in &children {
        if let Some(value) = child.model.as_deref() { model(value); }
    }
    let model_rows = models.iter().map(|model| {
        let detail = if model.variant.is_empty() { model.provider.clone() } else { format!("{} · {}", model.provider, model.variant) };
        entry(p, &ic::SERVER, &model.display(), &detail)
    });
    let child_rows = children.iter().map(|child| {
        let running = s.session_busy(&child.id);
        let (glyph, color, status) = if running {
            (&ic::CODE_SLASH, p.info, t!("session.child.status.running"))
        } else {
            match child.outcome_str() {
                Some("succeeded") => (&ic::CHECK, p.success, t!("session.child.status.succeeded")),
                Some("failed") => (&ic::XMARK_SMALL, p.danger, t!("session.child.status.failed")),
                Some("interrupted") => (&ic::XMARK_SMALL, p.muted, t!("session.child.status.interrupted")),
                _ => (&ic::CODE_SLASH, p.muted, ""),
            }
        };
        let label = if child.title.is_empty() { child.agent.as_str() } else { child.title.as_ref() };
        let detail = [child.agent.as_str(), status].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
        let id = child.id.clone();
        let mark = if running {
            rune_kit::Spinner::new().size(14.0).color(color).build(&crate::palette::kit(p))
        } else {
            icon(glyph, 14.0).color(color)
        };
        row().key(format!("child-{id}")).w_full().gap(8.0).py(3.0).radius(4.0).hover(p.hover)
            .child(mark)
            .child(labels(p, label, &detail))
            .on_press(move |s: &mut App, tx: &mut Tx| s.open(&id, tx))
    });
    let source_rows = sources.iter().map(|source| {
        let glyph = match source.kind {
            SourceKind::Shell => &ic::TERMINAL,
            SourceKind::Tool => &ic::CODE_SLASH,
            SourceKind::File => &ic::FOLDER,
            SourceKind::Website => &ic::GLOBE,
        };
        let item = entry(p, glyph, &source.label, &source.detail);
        if matches!(source.kind, SourceKind::Website) && (source.detail.starts_with("https://") || source.detail.starts_with("http://")) {
            let href = source.detail.clone();
            let id = id.to_owned();
            item.radius(4.0).hover(p.hover).on_press(move |s: &mut App, tx: &mut Tx| s.open_link(&id, None, &href, tx))
        } else { item }
    });

    let list = col().key(format!("session-activity-{id}")).w_full().grow(1.0).min_h(0.0).px(12.0).pt(12.0).pb(12.0).gap(14.0)
        .child(progress(s, p, id))
        .child(el().w_full().h(1.0).fill(p.border_muted))
        .child(section(p, t!("settings.models.title"), models.len(), model_rows, "—"))
        .child(el().w_full().h(1.0).fill(p.border_muted))
        .child(section(p, t!("session.activity.section.subagents"), children.len(), child_rows, "—"))
        .child(el().w_full().h(1.0).fill(p.border_muted))
        .child(section(p, t!("ui.sources.title"), sources.len(), source_rows, t!("ui.sources.none")))
        .scroll(rune::ScrollSpec::default());
    row().key("activity-sidebar").w(WIDTH).min_h(0.0).h_full().pr(8.0).py(8.0)
        .child(col().grow(1.0).min_w(0.0).min_h(0.0).pt(34.0)
            .radius(10.0).fill(p.bg_deep).clip_soft(0.0).child(list))
}

fn progress(s: &App, p: &Pal, id: &str) -> El {
    let running = s.session_busy(id);
    let info = s.session(id);
    let started = info.and_then(|session| session.busy.get());
    let ended = if running { Some(s.now_second_ms()) } else { info.and_then(|session| session.idle.get()) };
    let elapsed = started.zip(ended).map(|(start, end)| (end - start).max(0) / 1000);
    let elapsed = elapsed.map_or_else(|| "—".to_owned(), |seconds| format!("{}m {}s", seconds / 60, seconds % 60));
    let mut completed = 0;
    let mut failed = 0;
    let mut activity = Vec::new();
    if let Some(transcript) = s.transcripts.get(id) {
        for message in &transcript.messages {
            let assistant = match message {
                Message::Assistant(assistant) => assistant,
                Message::Note { step, .. } => step,
                _ => continue,
            };
            if started.is_some_and(|start| assistant.created < start) { continue; }
            for part in assistant.parts.iter() {
                if let Part::Tool(tool) = part {
                    match tool.status {
                        ToolStatus::Completed => completed += 1,
                        ToolStatus::Error => failed += 1,
                        ToolStatus::Running | ToolStatus::Pending if running => activity.push(tool.name.as_str().to_owned()),
                        _ => {},
                    }
                }
            }
        }
    }
    let remaining = s.shown_todos(id).into_iter().filter(|todo| !todo.finished()).count();
    let status = if running { if activity.is_empty() { "Working".to_owned() } else { activity.join(", ") } } else { info.and_then(|session| session.outcome_str()).unwrap_or("Idle").to_owned() };
    col().key("progress-card").w_full().gap(5.0)
        .child(text("Progress").font(UI_MED).color(p.text))
        .child(text(status).font(UI).color(if running { p.info } else { p.muted }).wrap())
        .child(text(format!("Elapsed: {elapsed}")).font(UI_SMALL).color(p.muted))
        .child(text(format!("{completed} tools completed · {failed} failed")).font(UI_SMALL).color(p.muted).wrap())
        .child(text(format!("{remaining} to-dos remaining")).font(UI_SMALL).color(p.muted))
}

fn section(p: &Pal, title: &str, count: usize, rows: impl Iterator<Item = El>, empty: &str) -> El {
    col().w_full().gap(8.0)
        .child(row().w_full().center_y()
            .child(text(title).font(UI_MED).color(p.text).grow(1.0))
            .child(text(count.to_string()).font(UI_SMALL).color(p.faint)))
        .children((count == 0).then(|| text(empty).font(UI).color(p.faint)))
        .children(rows)
}

fn labels(p: &Pal, label: &str, detail: &str) -> El {
    col().grow(1.0).min_w(0.0)
        .child(text(label).font(UI).color(p.text).truncate().help_when_truncated(label))
        .children((!detail.is_empty()).then(|| text(detail).font(UI_SMALL).color(p.faint).truncate_middle().help_when_truncated(detail)))
}

fn entry(p: &Pal, glyph: &'static Icon, label: &str, detail: &str) -> El {
    row().w_full().gap(8.0).child(icon(glyph, 14.0).color(p.icon_muted))
        .child(labels(p, label, detail))
}

fn tool_source(name: &str, input: &serde_json::Value) -> Source {
    let command = input["command"].as_str();
    let url = input["url"].as_str();
    let file = ["filePath", "file_path", "path", "filename"].iter().find_map(|key| input[*key].as_str());
    let query = input["query"].as_str().or_else(|| input["pattern"].as_str()).unwrap_or_default();
    if let Some(command) = command {
        return Source::new(SourceKind::Shell, name, command);
    }
    if url.is_some() || name == "websearch" || name == "webfetch" {
        return Source::new(SourceKind::Website, name, url.unwrap_or(query));
    }
    if let Some(file) = file {
        let label = file.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(file);
        return Source::new(SourceKind::File, label, format!("{name} · {file}"));
    }
    Source::new(SourceKind::Tool, name, query)
}
