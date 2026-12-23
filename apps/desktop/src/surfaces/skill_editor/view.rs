use super::*;

fn control(
    p: &Pal,
    key: &'static str,
    label: impl Into<String>,
    variant: ButtonVariant,
    action: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    button(label.into(), variant)
        .on_press(action)
        .build(&kit(p))
        .key(key)
}

fn field(p: &Pal, key: &'static str, label: &'static str, edit: &TextEdit) -> El {
    text_input(edit, BODY)
        .key(key)
        .label_static(label)
        .w_full()
        .padding(8.0)
        .fill(p.bg_base)
        .border(1.0, p.ring)
        .radius(5.0)
        .color(p.text)
        .caret(p.text, p.selection)
}

fn form_view(p: &Pal, form: &Form) -> El {
    let body = match &form.target {
        Target::New {
            scope,
            name,
            description,
        } => col()
            .gap(6.0)
            .child(
                text(format!("New {} skill", scope.label().to_lowercase()))
                    .font(BODY_MED)
                    .color(p.text),
            )
            .child(text("Name").font(BODY).color(p.muted))
            .child(
                field(p, "skill-name", "Name", name)
                    .single_line()
                    .autofocus()
                    .on_edit(|s: &mut App| {
                        let Target::New { name, .. } = &mut form_mut(s).target else {
                            unreachable!()
                        };
                        name
                    }),
            )
            .child(text("Description").font(BODY).color(p.muted))
            .child(
                field(p, "skill-description", "Description", description)
                    .single_line()
                    .on_edit(|s: &mut App| {
                        let Target::New { description, .. } = &mut form_mut(s).target else {
                            unreachable!()
                        };
                        description
                    }),
            ),
        Target::Existing { skill, .. } => {
            col().child(text(skill.name.clone()).font(BODY_MED).color(p.text))
        }
    };
    let label = if matches!(form.target, Target::New { .. }) {
        "Instructions (Markdown)"
    } else {
        "SKILL.md"
    };
    col()
        .key("skill-form")
        .gap(8.0)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(body)
        .child(text(label).font(BODY).color(p.muted))
        .child(
            field(p, "skill-markdown", label, &form.markdown)
                .grow(1.0)
                .min_h(65.0)
                .on_edit(|s: &mut App| &mut form_mut(s).markdown),
        )
        .children(
            form.error
                .as_ref()
                .map(|error| text(error.clone()).font(BODY).color(p.danger).wrap()),
        )
        .child(
            row()
                .gap(8.0)
                .child(control(
                    p,
                    "skill-back",
                    "Back",
                    ButtonVariant::Ghost,
                    |s, tx| dispatch(s, Event::Leave(Destination::List), tx),
                ))
                .child(control(
                    p,
                    "skill-save",
                    "Save skill",
                    ButtonVariant::Submit,
                    |s, tx| dispatch(s, Event::Save, tx),
                )),
        )
}

fn list_view(p: &Pal, skills: &[Skill], open: &Open) -> El {
    let needle = open.query.text.trim().to_lowercase();
    let shown: Vec<_> = skills.iter().filter(|skill| {
        open.filter.is_none_or(|scope| scope == skill.scope)
            && (needle.is_empty() || skill.id.to_lowercase().contains(&needle)
                || skill.name.to_lowercase().contains(&needle)
                || skill.description.as_deref().unwrap_or("").to_lowercase().contains(&needle))
    }).collect();
    let list = col()
        .gap(5.0)
        .w_full()
        .children(
            shown.is_empty().then(|| text(if skills.is_empty() { "No editable skills yet." } else { "No matching skills." }).font(BODY).color(p.muted)),
        )
        .children(shown.into_iter().map(|skill| {
            let selected = skill.clone();
            let subtitle = match &skill.description {
                Some(description) if !description.is_empty() => {
                    format!("{} · {} · {description}", skill.scope.label(), skill.id)
                }
                _ => format!("{} · {}", skill.scope.label(), skill.id),
            };
            col()
                .key(format!("skill-item-{}", skill.id))
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(5.0)
                .role("button")
                .focusable(true)
                .label(skill.name.clone())
                .hover(p.hover)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    dispatch(s, Event::Select(selected.clone()), tx)
                })
                .child(
                    text(skill.name.clone())
                        .font(BODY_MED)
                        .color(p.text)
                        .truncate(),
                )
                .child(text(subtitle).font(BODY).color(p.muted).truncate())
        }));
    let scroll = session_view::scroller::scroller("skill-list").build::<App>(
        p,
        col().w_full().grow(1.0).min_h(0.0).clip_soft(0.0),
        list,
    );
    col()
        .key("skill-catalog")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(
            row()
                .gap(8.0)
                .wrap()
                .children((!open.connection.directory.is_empty()).then(|| {
                    control(
                        p,
                        "skill-new-project",
                        "New project skill",
                        ButtonVariant::Neutral,
                        |s, tx| dispatch(s, Event::New(Scope::Project), tx),
                    )
                }))
                .child(control(
                    p,
                    "skill-new-user",
                    "New personal skill",
                    ButtonVariant::Neutral,
                    |s, tx| dispatch(s, Event::New(Scope::User), tx),
                )),
        )
        .child(field(p, "skill-search", "Search skills", &open.query).single_line().on_edit(|s: &mut App| {
            &mut s.kernel.slots.get_mut(&EDITOR).open.as_mut().expect("open editor").query
        }))
        .child({
            let mut filters = row().gap(5.0).wrap();
            for (key, title, filter, count) in [
                ("skill-scope-all", "All", None, skills.len()),
                ("skill-scope-project", "Project", Some(Scope::Project), skills.iter().filter(|s| s.scope == Scope::Project).count()),
                ("skill-scope-user", "Personal", Some(Scope::User), skills.iter().filter(|s| s.scope == Scope::User).count()),
            ] {
                let label = format!("{}{} ({count})", if open.filter == filter { "✓ " } else { "" }, title);
                filters = filters.child(control(p, key, label, ButtonVariant::Neutral, move |s, tx| {
                    if let Some(open) = s.kernel.slots.get_mut(&EDITOR).open.as_mut() { open.filter = filter; }
                    tx.instant();
                }));
            }
            filters.child(control(p, "skill-refresh", "Refresh", ButtonVariant::Neutral, |s, tx| dispatch(s, Event::Reload, tx)))
        })
        .child(scroll)
}

fn preview(p: &Pal, skill: &Skill, document: &Document) -> El {
    let body = col().w_full().padding(8.0).child(text(document.content.clone()).font(BODY).color(p.text).wrap());
    let scroll = session_view::scroller::scroller("skill-preview-markdown").build::<App>(
        p, col().w_full().grow(1.0).min_h(0.0).clip_soft(0.0), body,
    );
    col().key("skill-preview").w_full().grow(1.0).min_h(0.0).gap(8.0)
        .child(text(format!("{} · {} · {}", skill.name, skill.id, skill.scope.label())).font(BODY_MED).color(p.text))
        .child(text("SKILL.md · Read-only preview").font(BODY).color(p.muted))
        .child(scroll)
        .child(row().gap(8.0)
            .child(control(p, "skill-preview-back", "Back", ButtonVariant::Ghost, |s, tx| dispatch(s, Event::Leave(Destination::List), tx)))
            .child(control(p, "skill-preview-edit", "Edit SKILL.md", ButtonVariant::Neutral, |s, tx| dispatch(s, Event::Edit, tx))))
}

pub(super) fn view(s: &App, p: &Pal, cx: &Cx<App>) -> Vec<El> {
    let Some(open) = &s.kernel.slots.get(&EDITOR).open else {
        return vec![];
    };
    let content = match &open.screen {
        Screen::Loading(_) => text("Loading skills…")
            .key("skill-loading")
            .font(BODY)
            .color(p.muted),
        Screen::List(skills) => list_view(p, skills, open),
        Screen::Preview(skill, document) => preview(p, skill, document),
        Screen::Editing(form) => form_view(p, form),
        Screen::Saving(_, _) => text("Saving skill…")
            .key("skill-saving")
            .font(BODY)
            .color(p.muted),
        Screen::Discard(_, _) => col()
            .key("skill-discard-confirmation")
            .gap(10.0)
            .child(
                text("Discard unsaved changes?")
                    .font(BODY_MED)
                    .color(p.text),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(control(
                        p,
                        "skill-keep",
                        "Keep editing",
                        ButtonVariant::Neutral,
                        |s, tx| dispatch(s, Event::ContinueEditing, tx),
                    ))
                    .child(control(
                        p,
                        "skill-discard",
                        "Discard",
                        ButtonVariant::Danger,
                        |s, tx| dispatch(s, Event::ConfirmDiscard, tx),
                    )),
            ),
        Screen::Error(error) => col()
            .key("skill-error")
            .gap(8.0)
            .child(text(error.clone()).font(BODY).color(p.danger).wrap())
            .child(control(
                p,
                "skill-retry",
                "Reload skills",
                ButtonVariant::Neutral,
                |s, tx| dispatch(s, Event::Reload, tx),
            )),
    };
    let card = col()
        .key("skill-editor-card")
        .role("dialog")
        .label_static("Skill editor")
        .padding(16.0)
        .gap(12.0)
        .radius(8.0)
        .fill(p.layer1)
        .elevate(p.overlay)
        .clip_soft(0.0)
        .modal_tx(false, close)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(text("Skill editor").font(BODY_MED).color(p.text).grow(1.0))
                .children(
                    (!matches!(open.screen, Screen::Saving(_, _)))
                        .then(|| control(p, "skill-close", "Close", ButtonVariant::Ghost, close)),
                ),
        )
        .child(content);
    sized_modal(
        "skill-editor-dialog",
        p,
        if matches!(open.screen, Screen::Preview(_, _) | Screen::Editing(_) | Screen::Saving(_, _)) {
            DialogSize::XLarge
        } else {
            DialogSize::Large
        },
        Fit::Fixed,
        dialog_window(cx, *s.zoom),
        card,
    )
}

