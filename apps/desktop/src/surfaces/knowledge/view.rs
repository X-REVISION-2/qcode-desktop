use std::collections::{HashMap, HashSet, VecDeque};

use opencode_kit::client::knowledge::{Document, Graph, Kind, Node};
use opencode_ui::palette::Pal;
use opencode_ui::widgets::BODY;
use rune::{
    El, LineCap, Phase, Shape, TextEdit, TextStyle, Tx, canvas, col, el, row, text, text_input,
};

use crate::App;

use super::{
    Screen, attach_from_graph, cancel_edit, cycle_filter, discard_edit, edit, edit_linked,
    keep_editing, read, refresh, remove, save, state, state_mut,
};

const LABEL: TextStyle = TextStyle::new(12.0, 540.0).lh(18.0);
const TITLE: TextStyle = TextStyle::new(16.0, 550.0).lh(22.0);
const META: TextStyle = TextStyle::new(11.0, 450.0).lh(16.0);
const STAGE: &str = "knowledge-graph-stage";

pub fn page(s: &App, p: &Pal) -> El {
    let knowledge = state(s);
    let screen = if knowledge.scope.as_ref() == Some(&s.route) {
        &knowledge.screen
    } else {
        &Screen::Loading
    };
    let content = match screen {
        Screen::Closed | Screen::Loading => col()
            .key("knowledge-loading")
            .padding(16.0)
            .child(text("Loading project knowledge…").font(BODY).color(p.muted)),
        Screen::Graph => graph(s, p).key("knowledge-graph"),
        Screen::Preview(document) => preview(s, p, document).key("knowledge-document-preview"),
        Screen::Edit(form) => form_view(p, form).key("knowledge-edit-form"),
        Screen::Discard(_, _) => col()
            .key("knowledge-discard")
            .padding(16.0)
            .gap(12.0)
            .child(text("Discard changes?").font(TITLE).color(p.text))
            .child(
                row()
                    .gap(8.0)
                    .child(button(
                        p,
                        "knowledge-keep-editing",
                        "Keep editing",
                        keep_editing,
                    ))
                    .child(button(
                        p,
                        "knowledge-discard-confirm",
                        "Discard changes",
                        discard_edit,
                    )),
            ),
        Screen::Saving(_) => col()
            .key("knowledge-saving")
            .padding(16.0)
            .child(text("Saving Markdown…").font(BODY).color(p.muted)),
        Screen::Delete(document) => col()
            .key("knowledge-delete-confirmation")
            .gap(12.0)
            .padding(16.0)
            .child(
                text(format!("Delete “{}”?", document.node.title))
                    .font(BODY)
                    .color(p.text)
                    .wrap(),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(button(p, "delete-cancel", "Keep memory", |s, tx| {
                        if let Screen::Delete(document) = &state(s).screen {
                            state_mut(s).screen = Screen::Preview(document.clone());
                            tx.instant();
                        }
                    }))
                    .child(button(p, "delete-confirm", "Delete memory", remove)),
            ),
        Screen::Failed(error) => col()
            .key("knowledge-load-error")
            .padding(16.0)
            .gap(12.0)
            .child(text(error.clone()).font(BODY).color(p.text).wrap())
            .child(button(p, "load-retry", "Reload graph", refresh)),
    };
    col()
        .key("knowledge-workspace")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            text("Knowledge Graph")
                .font(TITLE)
                .color(p.text)
                .px(12.0)
                .pt(10.0),
        )
        .child(content)
}

fn button(p: &Pal, key: &str, title: &str, action: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .focus_ring(1.0, 1.0, p.accent)
        .px(8.0)
        .h(28.0)
        .center_y()
        .radius(5.0)
        .fill(p.layer2)
        .hover(p.hover)
        .on_press(action)
        .child(text(title.to_owned()).font(LABEL).color(p.text).truncate())
}

fn field(
    p: &Pal,
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    access: fn(&mut App) -> &mut TextEdit,
) -> El {
    text_input(edit, BODY)
        .key(key)
        .label(placeholder.to_owned())
        .placeholder(placeholder, p.muted)
        .color(p.text)
        .caret(p.text, p.pressed)
        .single_line()
        .h(30.0)
        .min_w(0.0)
        .grow(1.0)
        .px(8.0)
        .border(1.0, p.ring)
        .fill(p.bg_base)
        .radius(5.0)
        .on_edit(access)
}

fn graph(s: &App, p: &Pal) -> El {
    let knowledge = state(s);
    let Some(graph) = &knowledge.graph else {
        return el();
    };
    let query = knowledge.query.text.trim().to_lowercase();
    let shown: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| knowledge.filter.is_none_or(|filter| node.kind == filter))
        .filter(|node| {
            query.is_empty()
                || node.title.to_lowercase().contains(&query)
                || node.project.to_lowercase().contains(&query)
        })
        .collect();
    let selected = knowledge
        .selected
        .as_deref()
        .and_then(|id| shown.iter().find(|node| node.id == id).copied());
    let mut controls = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            field(
                p,
                "knowledge-search",
                &knowledge.query,
                "Search project knowledge",
                |s| &mut state_mut(s).query,
            )
            .max_w(420.0),
        )
        .child(button(p, "knowledge-refresh", "Refresh", refresh));
    let mut filters = row().w_full().center_y().gap(6.0);
    for (filter, label) in [
        (None, "All"),
        (Some(Kind::Session), "Sessions"),
        (Some(Kind::Memory), "Memories"),
        (Some(Kind::Instructions), "Instructions"),
    ] {
        let count = graph
            .nodes
            .iter()
            .filter(|node| filter.is_none_or(|kind| node.kind == kind))
            .filter(|node| {
                query.is_empty()
                    || node.title.to_lowercase().contains(&query)
                    || node.project.to_lowercase().contains(&query)
            })
            .count();
        let caption = format!("{label} ({count})");
        let item = button(p, label, &caption, move |s, tx| {
            state_mut(s).filter = filter;
            tx.instant();
        });
        filters = filters.child(if knowledge.filter == filter {
            item.label(format!("{caption}, selected")).border(1.0, p.accent).fill(p.hover)
        } else {
            item
        });
    }
    controls = controls.child(button(p, "knowledge-memory", "New memory", |s, tx| {
        edit(s, None, false, tx)
    }));
    if knowledge.return_session.is_some() {
        controls = controls.child(button(
            p,
            "knowledge-memory-linked",
            "New memory for this session",
            edit_linked,
        ));
    }
    if !graph
        .nodes
        .iter()
        .any(|node| node.kind == Kind::Instructions)
    {
        filters = filters.child(button(
            p,
            "knowledge-instructions",
            "Create AGENTS.md",
            |s, tx| edit(s, None, true, tx),
        ));
    }
    filters = filters
        .child(button(
            p,
            "knowledge-cycle-filter",
            "Next filter",
            cycle_filter,
        ))
        .child(el().grow(1.0))
        .child(
            text(format!("{} of {} items", shown.len(), graph.nodes.len()))
                .font(META)
                .color(p.muted),
        );
    let zoom = row()
        .gap(5.0)
        .child(button(p, "zoom-out", "−", |s, tx| zoom_by(s, 0.8, tx)))
        .child(button(p, "zoom-in", "+", |s, tx| zoom_by(s, 1.25, tx)))
        .child(button(p, "zoom-reset", "Reset view", |s, tx| {
            let knowledge = state_mut(s);
            knowledge.zoom = 1.0;
            knowledge.pan = [0.0, 0.0];
            tx.instant();
        }));
    let stage = if shown.is_empty() {
        col()
            .grow(1.0)
            .center()
            .radius(6.0)
            .border(1.0, p.border)
            .fill(p.bg_deep)
            .child(text("No matching documents").font(BODY).color(p.muted))
    } else {
        network(s, p, graph, &shown, selected)
    };
    let detail = selected.map(|node| {
        let mut links = row().w_full().gap(5.0).center_y();
        let id = node.id.clone();
        links = links.child(button(
            p,
            "knowledge-preview",
            "Preview Markdown",
            move |s, tx| read(s, id.clone(), tx),
        ));
        if let Some(session) = node.session_id.clone() {
            links = links.child(button(
                p,
                "knowledge-session",
                "Open session",
                move |s, tx| {
                    s.open(&session, tx);
                },
            ));
        }
        let linked = neighbours(graph, &node.id);
        col()
            .key("knowledge-selected-details")
            .w_full()
            .gap(6.0)
            .child(
                text(format!(
                    "{} · {} · {}",
                    node.title,
                    node.kind.label(),
                    node.project
                ))
                .font(LABEL)
                .color(p.text)
                .truncate(),
            )
            .child(links)
            .child(linked_documents(p, &linked))
    });
    col()
        .grow(1.0)
        .min_h(0.0)
        .padding(12.0)
        .gap(10.0)
        .child(controls)
        .child(filters)
        .child(stage)
        .child(zoom)
        .children(detail)
}

fn neighbours<'a>(graph: &'a Graph, id: &str) -> Vec<&'a Node> {
    graph
        .nodes
        .iter()
        .filter(|node| {
            node.id != id
                && graph.edges.iter().any(|edge| {
                    (edge.from == id && edge.to == node.id)
                        || (edge.to == id && edge.from == node.id)
                })
        })
        .collect()
}

fn linked_documents(p: &Pal, nodes: &[&Node]) -> El {
    let mut body = col().w_full().gap(4.0).child(
        text(format!("Linked documents ({})", nodes.len()))
            .font(LABEL)
            .color(p.muted),
    );
    if nodes.is_empty() {
        return body.child(text("No linked documents").font(META).color(p.muted));
    }
    for node in nodes {
        let id = node.id.clone();
        let title = format!("{} · {}", node.title, node.kind.label());
        body = body.child(button(p, &format!("linked-{id}"), &title, move |s, tx| {
            read(s, id.clone(), tx)
        }));
    }
    let viewport = col().max_h(96.0).shrink().min_h(0.0);
    session_view::scroller::scroller("knowledge-linked").build::<App>(p, viewport, body)
}

fn zoom_by(s: &mut App, scale: f32, tx: &mut Tx) {
    let knowledge = state_mut(s);
    knowledge.zoom = (knowledge.zoom * scale).clamp(0.35, 4.0);
    tx.instant();
}

fn network(s: &App, p: &Pal, graph: &Graph, nodes: &[&Node], selected: Option<&Node>) -> El {
    let knowledge = state(s);
    let [_, _, width, height] =
        rune::memo::layout_with(STAGE, |rect| rect).unwrap_or([0.0, 0.0, 600.0, 320.0]);
    let visible: HashMap<&str, &Node> =
        nodes.iter().map(|node| (node.id.as_str(), *node)).collect();
    let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();
    for edge in &graph.edges {
        if visible.contains_key(edge.from.as_str()) && visible.contains_key(edge.to.as_str()) {
            adjacency
                .entry(edge.from.as_str())
                .or_default()
                .push(&edge.to);
            adjacency
                .entry(edge.to.as_str())
                .or_default()
                .push(&edge.from);
        }
    }
    let mut roots = nodes.to_vec();
    roots.sort_by(|a, b| {
        adjacency
            .get(b.id.as_str())
            .map_or(0, Vec::len)
            .cmp(&adjacency.get(a.id.as_str()).map_or(0, Vec::len))
            .then_with(|| a.title.cmp(&b.title))
    });
    let mut points = HashMap::with_capacity(nodes.len());
    let mut queued = HashSet::new();
    let mut queue = VecDeque::new();
    let mut outer = 0;
    for root in roots {
        if !queued.insert(root.id.as_str()) {
            continue;
        }
        queue.push_back(root.id.as_str());
        while let Some(id) = queue.pop_front() {
            let index = points.len() + outer;
            let angle = index as f32 * 2.399_963_1;
            let radius = (index as f32).sqrt();
            points.insert(id, [angle.cos() * radius, angle.sin() * radius]);
            if let Some(neighbors) = adjacency.get(id) {
                for &neighbor in neighbors {
                    if queued.insert(neighbor) {
                        queue.push_back(neighbor);
                    }
                }
            }
        }
        outer += 1;
    }
    let (lower, upper) = points.values().fold(
        ([0.0_f32; 2], [0.0_f32; 2]),
        |(mut lower, mut upper), point| {
            for axis in 0..2 {
                lower[axis] = lower[axis].min(point[axis]);
                upper[axis] = upper[axis].max(point[axis]);
            }
            (lower, upper)
        },
    );
    let viewport = [width, height];
    let margins = [176.0, 80.0];
    for point in points.values_mut() {
        for axis in 0..2 {
            let span = (upper[axis] - lower[axis]).max(1.0);
            let spacing = ((viewport[axis] - margins[axis]) / span)
                .clamp(16.0, if axis == 0 { 130.0 } else { 100.0 });
            let center = (lower[axis] + upper[axis]) / 2.0;
            point[axis] = viewport[axis] / 2.0
                + knowledge.pan[axis]
                + (point[axis] - center) * spacing * knowledge.zoom;
        }
    }
    let mut lines = Shape::new();
    for edge in &graph.edges {
        let (Some(from), Some(to)) = (points.get(edge.from.as_str()), points.get(edge.to.as_str()))
        else {
            continue;
        };
        let highlighted = selected.is_some_and(|node| node.id == edge.from || node.id == edge.to);
        lines = lines.line(
            *from,
            *to,
            if highlighted { 2.0 } else { 1.0 },
            LineCap::Round,
            if highlighted {
                p.accent
            } else {
                p.muted.alpha(0.4)
            },
        );
    }
    let mut stage = el()
        .key(STAGE)
        .w_full()
        .grow(1.0)
        .min_h(100.0)
        .radius(6.0)
        .border(1.0, p.border)
        .fill(p.bg_deep)
        .clip_soft(0.0)
        .child(
            el().key("pan-graph")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .on_drag(|s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
                    let knowledge = state_mut(s);
                    match drag.phase {
                        Phase::Down => knowledge.pan_start = Some(knowledge.pan),
                        Phase::Move => {
                            if let Some(start) = knowledge.pan_start {
                                knowledge.pan = [start[0] + drag.dx, start[1] + drag.dy];
                                tx.instant();
                            }
                        }
                        Phase::Up => {
                            if let Some(start) = knowledge.pan_start.take()
                                && drag.cancelled()
                            {
                                knowledge.pan = start;
                                tx.instant();
                            }
                        }
                    }
                }),
        )
        .child(
            canvas(lines)
                .absolute(0.0, 0.0)
                .size(width, height)
                .inert()
                .a11y_hidden(),
        );
    for node in nodes {
        let [x, y] = points[node.id.as_str()];
        let id = node.id.clone();
        if x < -76.0 || x > width + 76.0 || y < -30.0 || y > height + 10.0 {
            continue;
        }
        let title = if node.external {
            format!("{} · {}", node.project, node.title)
        } else {
            node.title.clone()
        };
        let label = format!("{} · {}", node.kind.label(), title);
        let active = selected.is_some_and(|selected| selected.id == node.id);
        let radius = match node.kind {
            Kind::Session => 6.0,
            Kind::Memory => 1.0,
            Kind::Instructions => 3.0,
        };
        let color = match node.kind {
            Kind::Session => p.accent,
            Kind::Memory => p.text,
            Kind::Instructions => p.muted,
        };
        stage = stage.child(
            col()
                .key(format!("knowledge-node-{id}"))
                .absolute(x - 72.0, y - 7.0)
                .w(144.0)
                .items_center()
                .gap(3.0)
                .role("button")
                .label(label)
                .focusable(true)
                .focus_ring(1.0, 1.0, p.accent)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    state_mut(s).selected = Some(id.clone());
                    tx.instant();
                })
                .child(
                    el().size(14.0, 14.0)
                        .radius(radius)
                        .fill(color)
                        .border(if active { 2.0 } else { 0.0 }, p.text),
                )
                .child(
                    text(title)
                        .font(LABEL)
                        .color(if active { p.text } else { p.muted })
                        .fill(p.bg_deep)
                        .px(3.0)
                        .truncate(),
                ),
        );
    }
    stage
}

fn preview(s: &App, p: &Pal, document: &Document) -> El {
    let node = &document.node;
    let mut actions =
        row()
            .w_full()
            .gap(6.0)
            .child(button(p, "knowledge-back", "Back to graph", |s, tx| {
                state_mut(s).screen = Screen::Graph;
                tx.instant();
            }));
    let markdown = document.markdown.clone();
    actions = actions.child(button(
        p,
        "knowledge-copy-markdown",
        "Copy Markdown",
        move |s, tx| {
            tx.copy(markdown.clone());
            crate::status_toast::say(s, "Markdown copied", "");
        },
    ));
    if node.kind != Kind::Instructions {
        let id = node.id.clone();
        actions = actions.child(button(
            p,
            "knowledge-attach",
            "Attach Markdown",
            move |s, tx| {
                attach_from_graph(s, id.clone(), tx);
            },
        ));
    }
    if node.kind == Kind::Instructions {
        let for_edit = document.clone();
        actions = actions.child(button(
            p,
            "knowledge-edit-instructions",
            "Edit AGENTS.md",
            move |s, tx| {
                edit(s, Some(for_edit.clone()), true, tx);
            },
        ));
    }
    if node.kind == Kind::Memory {
        let for_edit = document.clone();
        let for_delete = document.clone();
        actions = actions
            .child(button(p, "knowledge-edit", "Edit", move |s, tx| {
                edit(s, Some(for_edit.clone()), false, tx)
            }))
            .child(button(p, "knowledge-delete", "Delete", move |s, tx| {
                state_mut(s).screen = Screen::Delete(for_delete.clone());
                tx.instant();
            }));
    }
    let mut body = col().w_full().padding(10.0).gap(4.0).child(
        text(document.markdown.clone())
            .font(BODY)
            .color(p.text)
            .wrap()
            .selectable(true),
    );
    if let Some(graph) = &state(s).graph {
        body = body.child(linked_documents(p, &neighbours(graph, &node.id)));
    }
    let viewport = col().grow(1.0).shrink().min_h(0.0).fill(p.bg_base);
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .child(
            text(format!("{} · {}", node.title, node.project))
                .font(TITLE)
                .color(p.text)
                .truncate(),
        )
        .child(actions)
        .child(
            session_view::scroller::scroller("knowledge-document").build::<App>(p, viewport, body),
        )
}

fn form_view(p: &Pal, form: &super::Form) -> El {
    let title = (!form.instructions).then(|| {
        row()
            .w_full()
            .child(field(p, "memory-title", &form.title, "Memory title", |s| {
                let knowledge = state_mut(s);
                match &mut knowledge.screen {
                    Screen::Edit(form) => &mut form.title,
                    _ => &mut knowledge.unused_edit,
                }
            }))
    });
    let markdown = text_input(&form.markdown, BODY)
        .key("knowledge-markdown")
        .label("Markdown")
        .placeholder(
            if form.instructions {
                "Write project instructions"
            } else {
                "Write Markdown. Link notes with [[Title]]."
            },
            p.muted,
        )
        .color(p.text)
        .caret(p.text, p.pressed)
        .padding(8.0)
        .w_full()
        .grow(1.0)
        .min_h(80.0)
        .border(1.0, p.ring)
        .fill(p.bg_base)
        .radius(5.0)
        .on_edit(|s: &mut App| {
            let knowledge = state_mut(s);
            match &mut knowledge.screen {
                Screen::Edit(form) => &mut form.markdown,
                _ => &mut knowledge.unused_edit,
            }
        });
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .child(
            text(if form.instructions {
                "Project instructions"
            } else {
                "Save memory"
            })
            .font(TITLE)
            .color(p.text),
        )
        .children(title)
        .child(markdown)
        .children(
            form.error
                .as_ref()
                .map(|error| text(error.clone()).font(BODY).color(p.danger).wrap()),
        )
        .child(
            row()
                .gap(8.0)
                .child(button(p, "knowledge-cancel", "Cancel", |s, tx| {
                    cancel_edit(s, None, tx)
                }))
                .child(button(p, "knowledge-save", "Save", save)),
        )
}
