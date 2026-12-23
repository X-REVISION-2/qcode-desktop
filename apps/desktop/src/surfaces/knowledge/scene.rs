use super::*;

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
