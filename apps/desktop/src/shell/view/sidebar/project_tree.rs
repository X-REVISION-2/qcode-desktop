//! qcode's Projects layout. Folder membership uses the session project resolver
//! (packages/app/src/session/model.ts); the sidebar shares the open tab store with top tabs.

use std::collections::{HashMap, HashSet};

use opencode_i18n::t;
use opencode_kit::servers::ServerKey;

use super::rows::{HEADER, SessionRow, ghost_button, section_title, session_row};
use super::*;

pub(super) const SCROLL_KEY: &str = "project-tree-scroll";
const HISTORY_STEP: usize = 5;

struct Branch<'a> {
    server: &'a ServerKey,
    project: Option<&'a model::Project>,
    tabs: Vec<&'a crate::tabs::Tab>,
    history: Vec<&'a SessionInfo>,
}

impl Branch<'_> {
    fn key(&self) -> String {
        // Scope by server and folder, since the same repository ID can describe multiple checkouts.
        let Some(project) = self.project else {
            return "project-tree-unassigned".into();
        };
        let dir = folder_key(project);
        let server = self.server.as_str();
        format!("project-tree:{}:{server}:{dir}", server.len())
    }

    fn collapsed(&self, s: &App, key: &str) -> bool {
        self.project.is_some() && s.project_state.customize.collapsed(key)
    }

    fn limit(s: &App, key: &str) -> usize {
        s.project_state
            .customize
            .limits
            .get(key)
            .copied()
            .unwrap_or(HISTORY_STEP)
    }
}

// The server's global record represents sessions outside a registered project.
fn registered(project: &&model::Project) -> bool {
    !project.id.is_empty() && project.id != "global"
}

fn folder_key(p: &model::Project) -> String {
    opencode_servers::home::same_directory_key(&p.directory)
}

type BranchKey<'a> = (&'a ServerKey, Option<String>);

#[derive(Default)]
struct Tree<'a> {
    branches: Vec<Branch<'a>>,
    indices: HashMap<BranchKey<'a>, usize>,
}

impl<'a> Tree<'a> {
    fn branch(
        &mut self,
        server: &'a ServerKey,
        project: Option<&'a model::Project>,
    ) -> &mut Branch<'a> {
        let i = *self
            .indices
            .entry((server, project.map(folder_key)))
            .or_insert_with(|| {
                self.branches.push(Branch {
                    server,
                    project,
                    tabs: Vec::new(),
                    history: Vec::new(),
                });
                self.branches.len() - 1
            });
        &mut self.branches[i]
    }

    fn collect(s: &'a App) -> Vec<Branch<'a>> {
        let here = crate::servers::runtime::active(s);
        let mut tree = Self::default();
        let known = &s.kernel.slots.get(&crate::projects::HOME_STATE).servers;
        let visible_here = !crate::servers::registry::is_hidden(s, here);
        // Include projects the user opened even if they have no conversation yet.
        if visible_here {
            for project in s.used_projects()
                .into_iter()
                .filter(registered)
            {
                tree.branch(here, Some(project));
            }
        }

        let mut open_here = HashSet::new();
        for tab in s.tabs.iter().filter(|tab| s.tab_in_strip(tab)) {
            let face = crate::view::tab_strip::face(s, tab);
            let project = face.project.or_else(|| {
                if tab.server == *here {
                    return s.project_at(face.dir);
                }
                if let Some(project) = s.checkout.project(&tab.server, &tab.id) {
                    return Some(project);
                }
                let dir = opencode_servers::home::same_directory_key(face.dir);
                known
                    .iter()
                    .find(|v| v.key == tab.server)?
                    .projects
                    .iter()
                    .find(|p| folder_key(p) == dir)
            });
            let project = project.filter(registered);
            // Unassigned tabs share a section. Each still opens on its own server by UID.
            let server = if project.is_some() { &tab.server } else { here };
            tree.branch(server, project).tabs.push(tab);
            if tab.server == *here && !tab.is_draft() {
                open_here.insert(tab.id.as_str());
            }
        }

        // History is the active server's loaded root sessions, with any open tabs shown once.
        if visible_here {
            let mut history: Vec<_> = s
                .sessions
                .iter()
                .filter(|info| {
                    info.parent.is_none()
                        && info.archived().is_none()
                        && !open_here.contains(info.id.as_str())
                        && !crate::view::is_automation(&info.title)
                })
                .collect();
            history.sort_by_key(|info| std::cmp::Reverse(s.recent_page.active_ms(info)));
            for info in history {
                let project = s.project_for_session(info).filter(registered);
                tree.branch(here, project).history.push(info);
            }
        }

        // Keep folders in place when opening a conversation changes project activity.
        tree.branches.sort_by_cached_key(|branch| {
            let name = branch.project.map(|p| p.name.to_lowercase());
            (name.is_none(), name, branch.key())
        });
        tree.branches
    }
}

pub(crate) fn visible_uids(s: &App) -> Vec<String> {
    let mut order = Vec::new();
    for branch in Tree::collect(s) {
        let key = branch.key();
        if branch.collapsed(s, &key) {
            continue;
        }
        order.extend(branch.tabs.iter().map(|tab| tab.uid()));
        order.extend(
            branch
                .history
                .iter()
                .take(Branch::limit(s, &key))
                .map(|info| crate::tabs::session_uid(branch.server, &info.id)),
        );
    }
    order
}

pub(super) fn view(s: &App, p: &Pal) -> El {
    let current = if s.settings_open() {
        None
    } else {
        s.current_tab()
    };
    let branches = Tree::collect(s);
    let label = t!("home.projects");
    let add = crate::view::home::projects::icon_button(
        p,
        "project-tree-add",
        t!("home.project.add"),
        &ic::FOLDER_ADD_LEFT,
        false,
    )
    .help(t!("home.project.add"))
    .focus_inset(p)
    .on_press(|s: &mut App, tx: &mut Tx| s.open_project_dialog(tx));
    let header = row()
        .key("project-tree-header")
        .w_full()
        .h(28.0)
        .pl(8.0)
        .pr(4.0)
        .center_y()
        .child(text(label).font(HEADER).color(p.muted))
        .child(spacer())
        .child(add);

    let mut body = col()
        .key("project-tree-branches")
        .w_full()
        .px(4.0)
        .gap(5.0)
        .pb(8.0);
    if branches.is_empty() {
        body = body.child(
            text(t!("settings.projects.empty.description"))
                .font(UI_SMALL)
                .color(p.muted)
                .wrap()
                .mx(8.0)
                .my(8.0),
        );
    }
    body = body.children(
        branches
            .iter()
            .map(|branch| branch_view(s, p, branch, current.as_deref())),
    );
    let viewport = col().grow(1.0).shrink().min_h(0.0);
    let scroll = session_view::scroller::scroller(SCROLL_KEY).build::<App>(p, viewport, body);
    col()
        .key("project-tree")
        .role("group")
        .label_static(label)
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .gap(4.0)
        .child(crate::stories::editor::part(s, "sidebar.project_header", header))
        .child(crate::stories::editor::part(s, "sidebar.project_list", scroll))
}

fn branch_view(s: &App, p: &Pal, branch: &Branch<'_>, current: Option<&str>) -> El {
    let key = branch.key();
    let collapsed = branch.collapsed(s, &key);
    let limit = Branch::limit(s, &key);
    let group = col().key(key.clone()).w_full().gap(2.0);
    let group = match branch.project {
        Some(project) => group.child(branch_header(s, p, branch.server, project, &key, collapsed)),
        None => group.mt(10.0).child(section_title(
            p,
            "project-tree-unassigned-title",
            t!("sidebar.view.project.none"),
        )),
    };
    if collapsed {
        return group;
    }

    let mut children = col().key("children").w_full().gap(2.0);
    for tab in &branch.tabs {
        children = children.child(tab_row(s, p, tab, current));
    }
    for info in branch.history.iter().take(limit) {
        children = children.child(session_row(
            s,
            p,
            format!("history-{}", info.id),
            SessionRow {
                server: branch.server,
                session: info,
                active: !s.settings_open()
                    && *s.route == Route::session(branch.server.clone(), info.id.as_str()),
                open_tab: false,
                label: None,
                depth: 0,
                project: None,
                selection_key: None,
            },
        ));
    }
    if branch.history.len() > limit {
        children = children.child(
            ghost_button(
                p,
                &format!("{key}-more"),
                t!("sidebar.organize.showMore"),
                true,
            )
            .on_press(move |s: &mut App, tx: &mut Tx| {
                tx.instant();
                s.project_state
                    .customize
                    .limits
                    .insert(key.clone(), limit + HISTORY_STEP);
            }),
        );
    } else if branch.tabs.is_empty() && branch.history.is_empty() {
        children = children.child(
            text(t!("navigation.empty.title"))
                .font(UI_SMALL)
                .color(p.muted)
                .ml(32.0)
                .my(4.0),
        );
    }
    group.child(children)
}

fn branch_header(
    s: &App,
    p: &Pal,
    server: &ServerKey,
    project: &model::Project,
    key: &str,
    collapsed: bool,
) -> El {
    let label = if server == crate::servers::runtime::active(s) {
        project.name.clone()
    } else {
        format!(
            "{} · {}",
            project.name,
            crate::servers::registry::label_of(s, server)
        )
    };
    let toggle_key = key.to_owned();
    let toggle = row()
        .key(format!("{key}-disclosure"))
        .role("button")
        .label(label.clone())
        .help(&project.directory)
        .expanded(!collapsed)
        .h(28.0)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .px(4.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            tx.instant();
            let state = &mut s.project_state.customize;
            if state.collapsed(&toggle_key) {
                state.collapsed.remove(&toggle_key);
            } else {
                state.collapsed.insert(toggle_key.clone(), true);
            }
        })
        .child(
            icon(&ic::CHEVRON_DOWN, 12.0)
                .color(p.icon_muted)
                .rotate(if collapsed {
                    -std::f32::consts::FRAC_PI_2
                } else {
                    0.0
                })
                .mirror_in_rtl(),
        )
        .child(icon(&ic::FOLDER, 16.0).color(p.icon_muted))
        .child(
            text(label)
                .font(UI_MED)
                .color(p.text)
                .truncate()
                .dir(rune::Direction::Auto),
        );
    let dir = project.directory.clone();
    let server = server.clone();
    let branch_key = key.to_owned();
    let new = crate::view::home::projects::icon_button(
        p,
        &format!("{key}-new"),
        t!("command.session.new"),
        &ic::PLUS,
        false,
    )
    .help(t!("command.session.new"))
    .focus_inset(p)
    .on_press(move |s: &mut App, tx: &mut Tx| {
        crate::servers::runtime::switch(s, &server);
        s.project_state.customize.collapsed.remove(&branch_key);
        s.new_session_in(&dir, tx);
    });
    row()
        .key("project-header")
        .w_full()
        .h(28.0)
        .pr(4.0)
        .center_y()
        .radius(6.0)
        .hover(p.hover)
        .child(toggle)
        .child(new)
}

fn tab_row(s: &App, p: &Pal, tab: &crate::tabs::Tab, current: Option<&str>) -> El {
    let uid = tab.uid();
    let active = current == Some(uid.as_str());
    let face = crate::view::tab_strip::face(s, tab);
    let status = match s.tab_status_of(tab) {
        Some(TabStatus::Busy) => Some(activity_ring(p).key("busy")),
        Some(TabStatus::Attention) => Some(
            el().key("attention")
                .size(6.0, 6.0)
                .radius(3.0)
                .fill(p.v1_icon_warning),
        ),
        Some(TabStatus::Unread | TabStatus::Failed) if !active => {
            Some(el().key("unread").size(6.0, 6.0).radius(3.0).fill(p.text))
        }
        _ => None,
    };
    let button = row()
        .key(format!("project-tab-{uid}"))
        .role("button")
        .label(face.title.clone())
        .help(&face.title)
        .w_full()
        .h(28.0)
        .pl(32.0)
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .fill(if active {
            p.pressed
        } else {
            Color::TRANSPARENT
        })
        .hover(if active { p.pressed } else { p.hover })
        .matched(format!("{}-{uid}", crate::view::tab_strip::MATCHED))
        .matched_crop()
        .motion(GLIDE)
        .child(
            text(face.title)
                .font(UI_MED)
                .color(if active { p.text } else { p.muted })
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate()
                .dir(rune::Direction::Auto),
        )
        .child(
            el().key("status")
                .size(20.0, 20.0)
                .center()
                .children(status),
        )
        .on_press(move |s: &mut App, tx: &mut Tx| s.select_tab(&uid, tx));
    let button = if tab.is_draft() {
        button
    } else {
        crate::surfaces::knowledge::session_drag_source(button, tab.server.clone(), tab.id.clone())
    };
    crate::session_menu::on_dialog::<App>(button, crate::view::tab_strip::target(s, tab))
}
